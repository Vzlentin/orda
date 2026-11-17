//! The image of the clipboard that `ctrl-v` pastes into the field of a message: its read with the command of the
//! system on a thread of its own, so that no command blocks a key or a draw, and its copy into `attachments/` of the
//! vault.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::sync::mpsc::Sender;
use std::thread;

use crate::day;
use crate::env::{self, Env, System};
use crate::model::message::Pasted;
use crate::vault;

/// The folder of the vault where the images go.
const ATTACHMENTS: &str = "attachments";

/// Reads the image of the clipboard on a thread of its own, copies it into the vault of `project`, and sends the
/// result for the field of a message of the thread `thread`.
pub fn paste<M: From<Pasted> + Send + 'static>(
    env: Env,
    project: String,
    thread: u64,
    sender: Sender<M>,
) {
    thread::spawn(move || {
        let result = read(&env, &project);
        // A closed app takes no result.
        let _ = sender.send(M::from(Pasted {
            project,
            thread,
            result,
        }));
    });
}

/// The path in the vault of `project` of the image of the clipboard, once copied there, none when the clipboard has no
/// image or its command fails, or the error of a file as `<path>: <error>`. The temporary file goes on every path.
fn read(env: &Env, project: &str) -> Result<Option<String>, String> {
    let temp = env.temp.join(format!("{}.png", env::unique()));
    File::create_new(&temp).map_err(|error| failed(&temp, &error))?;
    let result = match save(env, &temp) {
        true => keep(env, project, &temp),
        false => Ok(None),
    };
    // A temporary file that is already gone needs nothing.
    let _ = fs::remove_file(&temp);

    result
}

/// Whether the command of the system wrote the image of the clipboard into the empty file `temp`.
fn save(env: &Env, temp: &Path) -> bool {
    match env.system {
        System::Mac => mac(env, temp),
        System::Wsl => wsl(env, temp),
        System::Other => false,
    }
}

/// Whether `osascript` wrote the image of the clipboard of macOS into the empty file `temp`.
fn mac(env: &Env, temp: &Path) -> bool {
    let mut command = env.command("osascript");
    command
        .args(["-e", "on run argv"])
        .args([
            "-e",
            "write (the clipboard as «class PNGf») to (POSIX file (item 1 of argv))",
        ])
        .args(["-e", "end run"])
        .arg(temp);
    env::run(command, "osascript").is_ok()
}

/// Whether PowerShell wrote the image of the clipboard of Windows into the empty file `temp`, at its Windows path that
/// `wslpath` gives.
fn wsl(env: &Env, temp: &Path) -> bool {
    let mut command = env.command("wslpath");
    command.arg("-w").arg(temp);
    let Ok(out) = env::run(command, "wslpath") else {
        return false;
    };
    let windows = String::from_utf8_lossy(&out).trim().to_owned();
    if windows.is_empty() {
        return false;
    }
    let script = [
        "Add-Type -AssemblyName System.Windows.Forms",
        "Add-Type -AssemblyName System.Drawing",
        &format!("$path = '{}'", windows.replace('\'', "''")),
        "$img = [System.Windows.Forms.Clipboard]::GetImage()",
        "if ($img) { $img.Save($path, [System.Drawing.Imaging.ImageFormat]::Png); \
         Write-Output 'ok' } else { Write-Output 'empty' }",
    ]
    .join("; ");
    let mut command = env.command("powershell.exe");
    command
        .args(["-NoProfile", "-Command", &script])
        .current_dir("/");
    env::run(command, "powershell.exe")
        .is_ok_and(|out| String::from_utf8_lossy(&out).trim() == "ok")
}

/// Copies the image in `temp` into `attachments/` of the vault of `project`, under the stamp of the time now, with
/// `-2`, `-3`… when that name is taken, and gives its path in the vault. An empty file gives none.
fn keep(env: &Env, project: &str, temp: &Path) -> Result<Option<String>, String> {
    let bytes = fs::read(temp).map_err(|error| failed(temp, &error))?;
    if bytes.is_empty() {
        return Ok(None);
    }
    let folder = vault::folder(env, project).join(ATTACHMENTS);
    fs::create_dir_all(&folder).map_err(|error| failed(&folder, &error))?;
    let stamp = day::stamp(env.clock.now(), env.zone);

    let mut count = 1;
    loop {
        let name = match count {
            1 => format!("{stamp}.png"),
            _ => format!("{stamp}-{count}.png"),
        };
        let path = folder.join(&name);
        match File::create_new(&path) {
            Ok(mut file) => {
                file.write_all(&bytes)
                    .and_then(|()| file.sync_all())
                    .map_err(|error| {
                        let _ = fs::remove_file(&path);
                        failed(&path, &error)
                    })?;
                return Ok(Some(format!("{ATTACHMENTS}/{name}")));
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => count += 1,
            Err(error) => return Err(failed(&path, &error)),
        }
    }
}

/// Removes the image `name`, a path in the vault of `project` that `paste` gave, which no field took.
pub fn remove(env: &Env, project: &str, name: &str) {
    // An image that is already gone needs nothing.
    let _ = fs::remove_file(vault::folder(env, project).join(name));
}

/// The error of a file: `<path>: <error>`.
fn failed(path: &Path, error: &io::Error) -> String {
    format!("{}: {error}", path.display())
}
