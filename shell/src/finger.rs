// Fingerprint on the lock screen: fprintd-verify runs next to the password field.
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

const BIN: &str = "/usr/bin/fprintd-verify";
// every lock has its number; when it changes, the old thread ends and frees the sensor
static GEN: AtomicU64 = AtomicU64::new(0);

/// a finger is enrolled and the sensor is being listened to: show the hint
static ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

fn enrolled() -> bool {
    let Some(user) = yami_px::paths::passwd_name(unsafe { libc::getuid() }) else { return false };
    Command::new("/usr/bin/fprintd-list").arg(user).env("LC_ALL", "C").output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(" - #"))
}

pub fn stop() {
    ACTIVE.store(false, Ordering::SeqCst);
    GEN.fetch_add(1, Ordering::SeqCst);
}

pub fn current(g: u64) -> bool {
    GEN.load(Ordering::SeqCst) == g
}

/// `notify(lock, matched)`: matched unlocks, otherwise only the hint changed
pub fn start<F: Fn(u64, bool) + Send + 'static>(notify: F) {
    let g = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    ACTIVE.store(false, Ordering::SeqCst);
    std::thread::spawn(move || {
        if !enrolled() || !current(g) {
            return;
        }
        ACTIVE.store(true, Ordering::SeqCst);
        notify(g, false);
        let (mut fails, mut errors) = (0, 0);
        while fails < 3 && errors < 30 && current(g) {
            let child = Command::new(BIN).env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
            let Ok(mut child) = child else { return };
            loop {
                if !current(g) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) => std::thread::sleep(Duration::from_millis(150)),
                    Err(_) => return,
                }
            }
            let mut out = String::new();
            if let Some(mut s) = child.stdout.take() {
                let _ = s.read_to_string(&mut out);
            }
            if out.contains("verify-match") {
                if current(g) {
                    notify(g, true);
                }
                return;
            }
            if out.contains("verify-no-match") {
                fails += 1;
                errors = 0;
            } else {
                // sensor busy or an error (e.g. after resume): try again
                errors += 1;
                // some sensors fail the first capture: be ready again at once, back off if it goes on
                std::thread::sleep(Duration::from_millis(if errors <= 5 { 300 } else { 2000 }));
            }
        }
        if current(g) {
            ACTIVE.store(false, Ordering::SeqCst);
            notify(g, false);
        }
    });
}
