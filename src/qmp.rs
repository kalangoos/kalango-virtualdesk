//! A small QMP client (QEMU's JSON control protocol) over the machine's Unix socket, and the same line protocol for
//! the guest agent (qemu-guest-agent) socket.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

pub struct Qmp {
    w: UnixStream,
    r: BufReader<UnixStream>,
    /// Events seen while waiting for answers (SHUTDOWN, STOP, RESUME, JOB_STATUS_CHANGE…).
    pub events: Vec<Value>,
    /// What came of a line before a wait ran out (kept for the next read).
    pending: String,
    /// Waiting on a QEMU that is still working: its process, since when, for how long at most, and its processor time
    /// at the last look.
    patience: Option<(i32, std::time::Instant, Duration, u64)>,
}

/// A process's processor time so far (its threads together, clock ticks), from /proc.
pub fn cpu_ticks(pid: i32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let f: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    Some(f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?)
}

impl Qmp {
    /// Connects, reads the greeting and enters command mode.
    pub fn connect(path: &Path) -> Result<Qmp, String> {
        Qmp::connect_within(path, Duration::from_secs(10))
    }

    /// As `connect`, waiting at most `wait` for each answer (a QEMU that hangs does not hang the caller).
    pub fn connect_within(path: &Path, wait: Duration) -> Result<Qmp, String> {
        let s = UnixStream::connect(path).map_err(|e| format!("{}: {e}", path.display()))?;
        s.set_read_timeout(Some(wait)).ok();
        let w = s.try_clone().map_err(|e| e.to_string())?;
        let mut q = Qmp { w, r: BufReader::new(s), events: vec![], pending: String::new(), patience: None };
        let greet = q.read()?;
        if greet.get("QMP").is_none() {
            return Err(format!("unexpected QMP greeting: {greet}"));
        }
        q.execute("qmp_capabilities", None)?;
        Ok(q)
    }

    /// From now on, a wait that runs out is not the end while QEMU (`pid`) keeps working — its processor time moves —
    /// and `overall` has not passed: a loaded computer, or a big machine's memory going to the disk, makes it slow, not
    /// stuck. A QEMU that stopped moving (stuck in its main loop) ends the wait after one silent period.
    pub fn patient(&mut self, pid: i32, overall: Duration) {
        self.patience = Some((pid, std::time::Instant::now(), overall, cpu_ticks(pid).unwrap_or(0)));
    }

    fn keep_waiting(&mut self) -> bool {
        let Some((pid, since, overall, last)) = self.patience else { return false };
        let Some(now) = cpu_ticks(pid) else { return false };
        if now > last && since.elapsed() < overall {
            self.patience = Some((pid, since, overall, now));
            true
        } else {
            false
        }
    }

    fn read(&mut self) -> Result<Value, String> {
        loop {
            match self.r.read_line(&mut self.pending) {
                Ok(0) => return Err("QMP closed".into()),
                Ok(_) if self.pending.ends_with('\n') => break,
                Ok(_) => continue,
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) && self.keep_waiting() => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        let line = std::mem::take(&mut self.pending);
        serde_json::from_str(&line).map_err(|e| format!("{e}: {line}"))
    }

    /// Runs a command; its `return` value, or the error QEMU gave (its own words).
    pub fn execute(&mut self, cmd: &str, args: Option<Value>) -> Result<Value, String> {
        let mut msg = json!({ "execute": cmd });
        if let Some(a) = args {
            msg["arguments"] = a;
        }
        let mut b = serde_json::to_vec(&msg).map_err(|e| e.to_string())?;
        b.push(b'\n');
        self.w.write_all(&b).map_err(|e| e.to_string())?;
        loop {
            // a QEMU that does not answer says which command it did not answer
            let v = self.read().map_err(|e| format!("QEMU did not answer {cmd}: {e}"))?;
            if v.get("event").is_some() {
                self.events.push(v);
                continue;
            }
            if let Some(r) = v.get("return") {
                return Ok(r.clone());
            }
            if let Some(e) = v.get("error") {
                return Err(e["desc"].as_str().unwrap_or("QMP error").to_string());
            }
        }
    }

    pub fn set_timeout(&self, d: Duration) {
        let _ = self.r.get_ref().set_read_timeout(Some(d));
    }

    /// "running", "paused", "shutdown", "inmigrate", "restore-vm"…
    pub fn status(&mut self) -> Result<String, String> {
        Ok(self.execute("query-status", None)?["status"].as_str().unwrap_or("").to_string())
    }

    /// Waits for a background job (snapshot-save/load/delete) to finish; its error if it failed.
    pub fn wait_job(&mut self, id: &str, timeout: Duration) -> Result<(), String> {
        let start = std::time::Instant::now();
        loop {
            let jobs = self.execute("query-jobs", None)?;
            let job = jobs.as_array().and_then(|a| a.iter().find(|j| j["id"] == id)).cloned();
            match job {
                None => return Ok(()),
                Some(j) => {
                    let st = j["status"].as_str().unwrap_or("");
                    if st == "concluded" || st == "null" {
                        let err = j.get("error").and_then(|e| e.as_str()).map(String::from);
                        let _ = self.execute("job-dismiss", Some(json!({ "id": id })));
                        return match err {
                            Some(e) => Err(e),
                            None => Ok(()),
                        };
                    }
                }
            }
            if start.elapsed() > timeout {
                return Err("the job did not finish in time".into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// The guest agent (qemu-guest-agent inside the machine). It answers only when the agent is installed and running.
pub struct GuestAgent {
    w: UnixStream,
    r: BufReader<UnixStream>,
}

impl GuestAgent {
    pub fn connect(path: &Path, timeout: Duration) -> Result<GuestAgent, String> {
        let s = UnixStream::connect(path).map_err(|e| e.to_string())?;
        s.set_read_timeout(Some(timeout)).ok();
        let w = s.try_clone().map_err(|e| e.to_string())?;
        let mut g = GuestAgent { w, r: BufReader::new(s) };
        // guest-sync drops whatever an earlier client left half-read
        let id = (crate::model::now() % 1_000_000) as i64 + 7;
        let v = g.execute("guest-sync", Some(json!({ "id": id })))?;
        if v.as_i64() != Some(id) {
            return Err("the guest agent did not answer".into());
        }
        Ok(g)
    }

    pub fn execute(&mut self, cmd: &str, args: Option<Value>) -> Result<Value, String> {
        let mut msg = json!({ "execute": cmd });
        if let Some(a) = args {
            msg["arguments"] = a;
        }
        let mut b = serde_json::to_vec(&msg).map_err(|e| e.to_string())?;
        b.push(b'\n');
        self.w.write_all(&b).map_err(|e| e.to_string())?;
        loop {
            let mut line = String::new();
            let n = self.r.read_line(&mut line).map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("the guest agent closed".into());
            }
            let Ok(v) = serde_json::from_str::<Value>(line.trim_start_matches('\u{ff}')) else { continue };
            if let Some(r) = v.get("return") {
                return Ok(r.clone());
            }
            if let Some(e) = v.get("error") {
                return Err(e["desc"].as_str().unwrap_or("guest agent error").to_string());
            }
        }
    }

    /// Runs a program in the guest and waits for it (up to `timeout`): (exit code, stdout, stderr).
    pub fn run(&mut self, path: &str, args: &[&str], timeout: Duration) -> Result<(i64, String, String), String> {
        let r = self.execute("guest-exec", Some(json!({ "path": path, "arg": args, "capture-output": true })))?;
        let pid = r["pid"].as_i64().ok_or("no pid")?;
        let start = std::time::Instant::now();
        loop {
            let s = self.execute("guest-exec-status", Some(json!({ "pid": pid })))?;
            if s["exited"].as_bool() == Some(true) {
                let dec = |k: &str| s[k].as_str().map(b64_decode).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
                return Ok((s["exitcode"].as_i64().unwrap_or(-1), dec("out-data"), dec("err-data")));
            }
            if start.elapsed() > timeout {
                return Err("the program in the machine did not finish in time".into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Starts a program in the guest without waiting.
    pub fn spawn(&mut self, path: &str, args: &[&str]) -> Result<(), String> {
        self.execute("guest-exec", Some(json!({ "path": path, "arg": args, "capture-output": false }))).map(|_| ())
    }
}

pub fn b64_decode(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a') as u32 + 26,
            b'0'..=b'9' => (c - b'0') as u32 + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        })
    };
    let mut out = vec![];
    let mut acc = 0u32;
    let mut bits = 0;
    for &c in s.as_bytes() {
        let Some(v) = val(c) else { continue };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

#[cfg(test)]
mod patience_tests {
    use super::*;

    #[test]
    fn a_silent_monitor_is_waited_on_while_its_process_works() {
        // a "QEMU" that answers after 3 s of work (its processor time moves), and one that answers after 3 s asleep
        for (work, waits) in [(true, true), (false, false)] {
            let d = std::env::temp_dir().join(format!("kvd-qmp-{}-{work}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            let sock = d.join("q.sock");
            let l = std::os::unix::net::UnixListener::bind(&sock).unwrap();
            let busy = if work { "import time\nt=time.time()\nwhile time.time()-t<6: pass" } else { "import time\ntime.sleep(6)" };
            let py = format!("import socket\n{busy}\n");
            let mut child = std::process::Command::new("python3").args(["-I", "-c", &py]).spawn().unwrap();
            let server = std::thread::spawn(move || {
                let (mut c, _) = l.accept().unwrap();
                c.write_all(b"{\"QMP\": {}}\n").unwrap();
                let mut r = BufReader::new(c.try_clone().unwrap());
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                c.write_all(b"{\"return\": {}}\n").unwrap();
                line.clear();
                r.read_line(&mut line).unwrap();
                std::thread::sleep(Duration::from_millis(3200));
                let _ = c.write_all(b"{\"return\": {\"ok\": 1}}\n");
            });
            let mut q = Qmp::connect_within(&sock, Duration::from_millis(1000)).unwrap();
            q.patient(child.id() as i32, Duration::from_secs(30));
            let r = q.execute("query-status", None);
            assert_eq!(r.is_ok(), waits, "work {work}: {r:?}");
            let _ = child.kill();
            let _ = child.wait();
            let _ = server.join();
            let _ = std::fs::remove_dir_all(&d);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64() {
        assert_eq!(super::b64_decode("aGVsbG8gbXVuZG8="), b"hello mundo");
        assert_eq!(super::b64_decode("YQ=="), b"a");
    }
}
