// VPN popup: NetworkManager VPN and WireGuard profiles through nmcli.
use crate::app::Msg;
use calloop::channel::Sender;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static LIST: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());
static BUSY: AtomicBool = AtomicBool::new(false);

pub fn list() -> Vec<(String, bool)> {
    LIST.lock().map(|l| l.clone()).unwrap_or_default()
}

pub fn busy() -> bool {
    BUSY.load(Ordering::Relaxed)
}

fn nmcli(args: &[&str]) -> Option<String> {
    let o = Command::new("nmcli").args(args).env("LC_ALL", "C.UTF-8").output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// lines of `nmcli -t -f NAME,TYPE,ACTIVE`: the name has `:` and `\\` escaped
fn parse(out: &str) -> Vec<(String, bool)> {
    out.lines()
        .filter_map(|l| {
            let (rest, active) = l.rsplit_once(':')?;
            let (name, kind) = rest.rsplit_once(':')?;
            matches!(kind, "vpn" | "wireguard").then(|| (name.replace("\\:", ":").replace("\\\\", "\\"), active == "yes"))
        })
        .collect()
}

fn read() -> Vec<(String, bool)> {
    nmcli(&["-t", "-f", "NAME,TYPE,ACTIVE", "connection", "show"]).map(|o| parse(&o)).unwrap_or_default()
}

/// refreshes the list; with a name, first toggles that VPN (only one stays up)
pub fn run(toggle: Option<String>, tx: Sender<Msg>) {
    if BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        if let Some(name) = toggle {
            let now = read();
            let was_on = now.iter().any(|(n, on)| *on && *n == name);
            for (n, _) in now.iter().filter(|v| v.1) {
                nmcli(&["connection", "down", "id", n]);
            }
            if !was_on && nmcli(&["--wait", "30", "connection", "up", "id", &name]).is_none() {
                let _ = Command::new("notify-send").args(["-a", "VPN", "--", "VPN", &name]).status();
            }
        }
        if let Ok(mut l) = LIST.lock() {
            *l = read();
        }
        BUSY.store(false, Ordering::Relaxed);
        crate::net::refresh_wifi(tx);
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_only_vpn_profiles() {
        let out = "home:802-11-wireless:yes\nwork\\:eu:vpn:no\nwg0:wireguard:yes\n";
        assert_eq!(super::parse(out), [("work:eu".to_string(), false), ("wg0".to_string(), true)]);
    }
}
