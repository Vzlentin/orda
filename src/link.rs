//! The open of a link in the default browser of the machine, on a thread of its own.

use std::process::Stdio;
use std::thread;

use crate::env::{self, Env};

/// The command that opens a link in the default browser: `open` on macOS, `xdg-open` elsewhere.
const OPEN: &str = if cfg!(target_os = "macos") {
    "open"
} else {
    "xdg-open"
};

/// Opens `url` with the command of the machine, found on the `PATH` of `env`, on a thread of its own. A machine with no
/// such command opens nothing: the link shows in full in the view.
pub fn open(env: &Env, url: String) {
    let mut command = env.command(OPEN);
    command
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    thread::spawn(move || {
        if let Ok(mut child) = env::spawn(&mut command) {
            // The exit of the command says nothing that the view shows.
            let _ = child.wait();
        }
    });
}
