//! Measuring a running machine from outside: processor time, memory and disk traffic of its QEMU process (read from
//! /proc, so it costs nothing and needs nothing in the guest). Network traffic comes from the guest agent when it is
//! installed.

use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    /// seconds since some fixed moment
    pub at: f64,
    /// processor time used by the process, in clock ticks
    pub cpu_ticks: u64,
    /// resident memory, bytes
    pub rss: u64,
    pub read_bytes: u64,
    pub write_bytes: u64,
    /// from the guest agent, when there is one
    pub net_rx: Option<u64>,
    pub net_tx: Option<u64>,
}

pub fn ticks_per_second() -> f64 {
    let t = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if t > 0 {
        t as f64
    } else {
        100.0
    }
}

fn monotonic() -> f64 {
    let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as f64 + ts.tv_nsec as f64 / 1e9
}

/// Utime + stime from /proc/<pid>/stat (the fields after the command name, which may hold spaces).
pub fn parse_stat(stat: &str) -> Option<u64> {
    let rest = &stat[stat.rfind(')')? + 2..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    // after ")": state is field 3 of the full line; utime is 14 and stime 15 → indexes 11 and 12 here
    Some(f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?)
}

pub fn parse_kv(text: &str, key: &str) -> Option<u64> {
    text.lines()
        .find(|l| l.starts_with(key))
        .and_then(|l| l[key.len()..].trim_start_matches(':').split_whitespace().next())
        .and_then(|v| v.parse().ok())
}

pub fn sample(pid: i32) -> Option<Sample> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let io = std::fs::read_to_string(format!("/proc/{pid}/io")).unwrap_or_default();
    Some(Sample {
        at: monotonic(),
        cpu_ticks: parse_stat(&stat)?,
        rss: parse_kv(&status, "VmRSS").unwrap_or(0) * 1024,
        read_bytes: parse_kv(&io, "read_bytes").unwrap_or(0),
        write_bytes: parse_kv(&io, "write_bytes").unwrap_or(0),
        net_rx: None,
        net_tx: None,
    })
}

/// Rates between two samples.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rates {
    /// share of the whole computer (all its processors), 0..1
    pub cpu: f64,
    pub rss: u64,
    pub read_per_s: f64,
    pub write_per_s: f64,
    pub net_rx_per_s: Option<f64>,
    pub net_tx_per_s: Option<f64>,
}

pub fn rates(a: &Sample, b: &Sample, host_cpus: u32) -> Rates {
    let dt = (b.at - a.at).max(1e-3);
    let per = |x: u64, y: u64| y.saturating_sub(x) as f64 / dt;
    Rates {
        cpu: (b.cpu_ticks.saturating_sub(a.cpu_ticks) as f64 / ticks_per_second() / dt / host_cpus.max(1) as f64).clamp(0.0, 1.0),
        rss: b.rss,
        read_per_s: per(a.read_bytes, b.read_bytes),
        write_per_s: per(a.write_bytes, b.write_bytes),
        net_rx_per_s: match (a.net_rx, b.net_rx) {
            (Some(x), Some(y)) => Some(per(x, y)),
            _ => None,
        },
        net_tx_per_s: match (a.net_tx, b.net_tx) {
            (Some(x), Some(y)) => Some(per(x, y)),
            _ => None,
        },
    }
}

/// The last minutes of rates of one machine (one per second), for the charts.
#[derive(Clone, Debug, Default)]
pub struct History {
    pub last: Option<Sample>,
    pub points: VecDeque<Rates>,
}

pub const KEEP: usize = 3600;

impl History {
    pub fn push(&mut self, s: Sample, host_cpus: u32) {
        if let Some(prev) = self.last {
            self.points.push_back(rates(&prev, &s, host_cpus));
            while self.points.len() > KEEP {
                self.points.pop_front();
            }
        }
        self.last = Some(s);
    }

    pub fn now(&self) -> Rates {
        self.points.back().copied().unwrap_or_default()
    }

    /// The last `n` points of one series, oldest first (padded with zeros at the start).
    pub fn series(&self, n: usize, f: impl Fn(&Rates) -> f64) -> Vec<f64> {
        let mut v: Vec<f64> = self.points.iter().rev().take(n).map(&f).collect();
        v.reverse();
        while v.len() < n {
            v.insert(0, 0.0);
        }
        v
    }
}

/// "12 MB/s", "340 KB/s".
pub fn rate_label(bps: f64) -> String {
    if bps >= 1024.0 * 1024.0 {
        format!("{:.1} MB/s", bps / 1024.0 / 1024.0).replace('.', ",")
    } else if bps >= 1024.0 {
        format!("{:.0} KB/s", bps / 1024.0)
    } else {
        format!("{bps:.0} B/s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_with_spaces_in_the_name() {
        let s = "1234 (qemu kvd lab) S 1 2 3 4 5 6 7 8 9 10 250 50 0 0 20 0 6 0 100 0 0";
        assert_eq!(parse_stat(s), Some(300));
    }

    #[test]
    fn rates_between_samples() {
        let a = Sample { at: 0.0, cpu_ticks: 0, rss: 0, read_bytes: 0, write_bytes: 0, net_rx: Some(0), net_tx: None };
        let b = Sample {
            at: 2.0,
            cpu_ticks: (ticks_per_second() * 4.0) as u64,
            rss: 5,
            read_bytes: 2048,
            write_bytes: 0,
            net_rx: Some(4096),
            net_tx: None,
        };
        let r = rates(&a, &b, 4);
        assert!((r.cpu - 0.5).abs() < 1e-6);
        assert_eq!(r.read_per_s, 1024.0);
        assert_eq!(r.net_rx_per_s, Some(2048.0));
        assert_eq!(r.net_tx_per_s, None);
        assert_eq!(rate_label(12.0 * 1024.0 * 1024.0), "12,0 MB/s");
    }

    #[test]
    fn this_process_can_be_sampled() {
        let s = sample(std::process::id() as i32).unwrap();
        assert!(s.rss > 0);
        let mut h = History::default();
        h.push(s, 1);
        h.push(sample(std::process::id() as i32).unwrap(), 1);
        assert_eq!(h.points.len(), 1);
        assert_eq!(h.series(5, |r| r.cpu).len(), 5);
    }
}
