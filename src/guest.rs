//! Talking to the system inside a machine through its guest agent (qemu-guest-agent): is it there, which programs
//! the guest has (its .desktop files), opening one in the guest's graphical session, network counters.

use crate::library::Library;
use crate::model::GuestApp;
use crate::qmp::GuestAgent;
use std::time::Duration;

fn agent(lib: &Library, id: &str, timeout: Duration) -> Result<GuestAgent, String> {
    GuestAgent::connect(&crate::qemu::run_paths(lib, id).qga, timeout)
}

/// The agent answers (installed and running in the guest).
pub fn available(lib: &Library, id: &str) -> bool {
    agent(lib, id, Duration::from_millis(1500)).and_then(|mut g| g.execute("guest-ping", None)).is_ok()
}

/// A script that prints "id<TAB>name" for each program the guest shows in its menus.
const LIST_APPS: &str = r#"for d in /usr/share/applications /usr/local/share/applications /var/lib/flatpak/exports/share/applications /home/*/.local/share/applications; do
  for f in "$d"/*.desktop; do
    [ -f "$f" ] || continue
    grep -qiE '^(NoDisplay|Hidden)=true' "$f" && continue
    grep -q '^Type=Application' "$f" || continue
    n=$(grep -m1 '^Name=' "$f" | cut -d= -f2-)
    p=$(grep -m1 '^Name\[pt_BR\]=' "$f" | cut -d= -f2-)
    [ -n "$p" ] && n="$p"
    b=$(basename "$f" .desktop)
    printf '%s\t%s\n' "$b" "$n"
  done
done"#;

pub fn parse_apps(out: &str) -> Vec<GuestApp> {
    let mut v: Vec<GuestApp> = out
        .lines()
        .filter_map(|l| {
            let (id, name) = l.split_once('\t')?;
            let (id, name) = (id.trim(), name.trim());
            (!id.is_empty() && !name.is_empty()).then(|| GuestApp { id: id.into(), name: name.into(), pinned: false })
        })
        .collect();
    v.sort_by_key(|a| a.name.to_lowercase());
    v.dedup_by(|a, b| a.id == b.id);
    v
}

/// The programs of the guest (needs the agent).
pub fn list_apps(lib: &Library, id: &str) -> Result<Vec<GuestApp>, String> {
    let mut g = agent(lib, id, Duration::from_secs(10))?;
    let (code, out, err) = g.run("/bin/sh", &["-c", LIST_APPS], Duration::from_secs(15))?;
    if code != 0 && out.is_empty() {
        return Err(err);
    }
    Ok(parse_apps(&out))
}

/// The shell line that opens a program in the session of whoever is logged in on the guest's screen (the agent runs
/// as root, outside that session).
pub fn launch_script(app_id: &str) -> String {
    let safe: String = app_id.chars().filter(|c| c.is_ascii_alphanumeric() || "._-".contains(*c)).collect();
    format!(
        r#"u=$(loginctl list-sessions --no-legend 2>/dev/null | awk '$3!="" && $3!="gdm" && $3!="sddm" {{print $3; exit}}')
[ -z "$u" ] && u=$(who | awk '{{print $1; exit}}')
[ -z "$u" ] && exit 3
uid=$(id -u "$u")
export XDG_RUNTIME_DIR=/run/user/$uid DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$uid/bus
w=$(ls /run/user/$uid 2>/dev/null | grep -m1 '^wayland-[0-9]*$')
[ -n "$w" ] && export WAYLAND_DISPLAY=$w
export DISPLAY=:0
if command -v gtk-launch >/dev/null; then exec su "$u" -p -c "gtk-launch {safe}"; fi
f=$(ls /usr/share/applications/{safe}.desktop /home/$u/.local/share/applications/{safe}.desktop 2>/dev/null | head -1)
e=$(grep -m1 '^Exec=' "$f" | cut -d= -f2- | sed 's/ %[a-zA-Z]//g')
exec su "$u" -p -c "setsid $e"
"#
    )
}

/// Opens a program in the guest's graphical session.
pub fn launch_app(lib: &Library, id: &str, app_id: &str) -> Result<(), String> {
    let mut g = agent(lib, id, Duration::from_secs(10))?;
    g.spawn("/bin/sh", &["-c", &launch_script(app_id)])
}

/// Bytes received and sent by the guest's network cards (not counting the loopback).
pub fn net_counters(lib: &Library, id: &str) -> Option<(u64, u64)> {
    let mut g = agent(lib, id, Duration::from_millis(800)).ok()?;
    let v = g.execute("guest-network-get-interfaces", None).ok()?;
    let mut rx = 0;
    let mut tx = 0;
    for i in v.as_array()? {
        if i["name"].as_str() == Some("lo") {
            continue;
        }
        rx += i["statistics"]["rx-bytes"].as_u64().unwrap_or(0);
        tx += i["statistics"]["tx-bytes"].as_u64().unwrap_or(0);
    }
    Some((rx, tx))
}

/// The guest's first IPv4 address (not loopback).
pub fn ipv4(lib: &Library, id: &str) -> Option<String> {
    let mut g = agent(lib, id, Duration::from_millis(800)).ok()?;
    let v = g.execute("guest-network-get-interfaces", None).ok()?;
    for i in v.as_array()? {
        if i["name"].as_str() == Some("lo") {
            continue;
        }
        for a in i["ip-addresses"].as_array().into_iter().flatten() {
            if a["ip-address-type"] == "ipv4" {
                return a["ip-address"].as_str().map(String::from);
            }
        }
    }
    None
}

/// The guest has spice-vdagent running (the clipboard needs it).
pub fn has_vdagent(lib: &Library, id: &str) -> Option<bool> {
    let mut g = agent(lib, id, Duration::from_secs(2)).ok()?;
    let (code, _, _) =
        g.run("/bin/sh", &["-c", "pgrep -x spice-vdagent >/dev/null || pgrep -x spice-vdagentd >/dev/null"], Duration::from_secs(5)).ok()?;
    Some(code == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_are_parsed_sorted_and_unique() {
        let v = parse_apps("org.gnome.TextEditor\tEditor de Texto\nfirefox\tFirefox\nbad line\nfirefox\tFirefox\n");
        assert_eq!(v.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), vec!["org.gnome.TextEditor", "firefox"]);
    }

    #[test]
    fn the_launch_script_never_takes_shell_text_from_the_id() {
        let s = launch_script("evil; rm -rf /");
        assert!(s.contains("gtk-launch evilrm-rf"));
        assert!(!s.contains("rm -rf /"));
    }
}
