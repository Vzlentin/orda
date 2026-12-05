//! The binary in a pseudo-terminal of its own: a new session whose controlling terminal is the pseudo-terminal, so that
//! its raw mode and its alternate screen take no terminal of the test run.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use unicode_width::UnicodeWidthChar;

use crate::support::{Host, Sandbox, finished_calls, fixture, screen, until};

const WIDTH: u16 = 100;
const HEIGHT: u16 = 15;

/// A child process in a pseudo-terminal, with all that it wrote.
struct Pty {
    master: File,
    output: Arc<Mutex<Vec<u8>>>,
    child: Child,
}

impl Pty {
    /// Starts `command` in a new pseudo-terminal of `WIDTH` columns and `HEIGHT` rows, in a session of its own.
    fn spawn(mut command: Command) -> Pty {
        let (mut master, mut slave) = (0, 0);
        let size = libc::winsize {
            ws_row: HEIGHT,
            ws_col: WIDTH,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: the pointers are to live locals, and a null name and termios are allowed.
        let opened = unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                // The size is `*const` on Linux and `*mut` on macOS.
                &raw const size as _,
            )
        };
        assert_eq!(opened, 0, "openpty: {}", io::Error::last_os_error());
        // SAFETY: openpty gave these two open descriptors, and nothing else owns them.
        let (master, slave) = unsafe { (File::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };

        command
            .stdin(Stdio::from(slave.try_clone().unwrap()))
            .stdout(Stdio::from(slave.try_clone().unwrap()))
            .stderr(Stdio::from(slave));
        // SAFETY: setsid and ioctl are async-signal-safe, so they can run between fork and exec.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = command.spawn().unwrap();
        // The command keeps copies of the slave until it drops: the reads of the master then end with the child.
        drop(command);

        let output = Arc::new(Mutex::new(Vec::new()));
        let mut reader = master.try_clone().unwrap();
        let written = Arc::clone(&output);
        thread::spawn(move || {
            let mut buffer = [0; 4096];

            while let Ok(count) = reader.read(&mut buffer) {
                if count == 0 {
                    return;
                }
                written.lock().unwrap().extend_from_slice(&buffer[..count]);
            }
        });

        Pty {
            master,
            output,
            child,
        }
    }

    /// Types `keys` in the terminal.
    fn send(&mut self, keys: &str) {
        self.master.write_all(keys.as_bytes()).unwrap();
    }

    /// The rows of the screen that the output drew.
    fn rows(&self) -> Vec<String> {
        let output = self.output.lock().unwrap();
        draw(&String::from_utf8_lossy(&output))
    }

    /// Waits until `done` holds for the rows of the screen, and fails with `what` after `READ`.
    fn wait(&self, what: &str, done: impl Fn(&[String]) -> bool) {
        until(
            || {
                if done(&self.rows()) {
                    return Some(());
                }
                thread::sleep(Duration::from_millis(20));
                None
            },
            || format!("no {what}: {:#?}", self.rows()),
        );
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        // A child that exited does not take the signal.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The screen that `output` draws, with the cursor moves (`CSI <row>;<column> H`) and the clears (`CSI 2 J`, `CSI J`,
/// `CSI K`) of a terminal. Other escape sequences, such as colors, draw nothing.
fn draw(output: &str) -> Vec<String> {
    let blank = || vec![' '; usize::from(WIDTH)];
    let mut cells = vec![blank(); usize::from(HEIGHT)];
    let (mut x, mut y) = (0, 0);
    let mut chars = output.chars().peekable();

    while let Some(char) = chars.next() {
        match char {
            '\u{1b}' => {
                if chars.next_if_eq(&'[').is_none() {
                    chars.next();
                    continue;
                }
                let mut params = String::new();
                let mut last = ' ';

                for char in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&char) {
                        last = char;
                        break;
                    }
                    params.push(char);
                }

                let numbers: Vec<usize> = params
                    .split(';')
                    .map(|part| part.parse().unwrap_or(1))
                    .collect();

                match last {
                    'H' => {
                        y = numbers.first().copied().unwrap_or(1).saturating_sub(1);
                        x = numbers.get(1).copied().unwrap_or(1).saturating_sub(1);
                    }
                    'J' if params == "2" => cells = vec![blank(); usize::from(HEIGHT)],
                    'J' => {
                        for (row, line) in cells.iter_mut().enumerate().skip(y) {
                            let from = if row == y { x } else { 0 };
                            line.iter_mut().skip(from).for_each(|cell| *cell = ' ');
                        }
                    }
                    'K' => {
                        if let Some(line) = cells.get_mut(y) {
                            line.iter_mut().skip(x).for_each(|cell| *cell = ' ');
                        }
                    }
                    _ => {}
                }
            }
            '\r' => x = 0,
            '\n' => y += 1,
            char => {
                if let Some(cell) = cells.get_mut(y).and_then(|line| line.get_mut(x)) {
                    *cell = char;
                }
                x += char.width().unwrap_or(0);
            }
        }
    }

    cells.into_iter().map(String::from_iter).collect()
}

#[test]
fn the_binary_takes_the_keys_of_a_burst_that_comes_while_the_map_reads() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut pty = Pty::spawn(orda_walking(&sandbox));

    pty.wait("campaign on home", |rows| {
        rows.iter().any(|row| row.contains("campaign "))
    });
    pty.send("\t");
    pty.wait("library", |rows| rows[0].contains("library · 1 run"));
    let wait = sandbox.home.join("workflows.wait");
    fs::write(&wait, "").unwrap();
    pty.send("\r\x1b[C\r\x1b[C\x1b[C\r");
    pty.wait("map that reads", |rows| rows[2].contains("reading…"));
    fs::remove_file(&wait).unwrap();
    pty.wait("agent", |rows| rows == screen("Agent (100 columns)"));

    pty.send("q");
    exits_well(&mut pty);
}

#[test]
fn the_binary_walks_to_an_agent_and_opens_it_in_pi() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut pty = Pty::spawn(orda_walking(&sandbox));

    pty.wait("campaign on home", |rows| {
        rows.iter().any(|row| row.contains("campaign "))
    });
    pty.send("\t");
    pty.wait("library", |rows| rows[0].contains("library · 1 run"));
    pty.send("\r");
    pty.wait("campaign map", |rows| rows[2].contains("┏"));
    pty.send("\x1b[C\r");
    pty.wait("ship map", |rows| rows[0].contains("› ship "));
    pty.send("\x1b[C\x1b[C\r");
    pty.wait("agent", |rows| rows == screen("Agent (100 columns)"));

    pty.send("o");
    let harness_log = || fs::read_to_string(sandbox.home.join("harness.log")).unwrap_or_default();
    let attach = until(
        || {
            let attach = finished_calls(&harness_log())
                .into_iter()
                .find(|call| call.iter().any(|arg| arg == "attach"))
                .map(|call| call.join("\n"));
            if attach.is_none() {
                thread::sleep(Duration::from_millis(20));
            }
            attach
        },
        || format!("no harness attach: {}", harness_log()),
    );
    assert!(
        attach.ends_with("attach\n--conversation\n769\n--side"),
        "{attach}"
    );

    pty.send("\x1b");
    pty.wait("ship map again", |rows| {
        rows[0].starts_with(" campaign › item 1 › try 1 › ship ") && rows[2].contains("┏")
    });
    pty.send("\x1b");
    pty.wait("campaign map again", |rows| {
        rows[0].starts_with(" campaign  ")
    });

    pty.send("q");
    exits_well(&mut pty);
}

/// The binary in the directory of the project `orda` on the `new` fixtures, with the fake `harness`, the fake editor and
/// the script `ship.js` in the saved folder, at the level of `ship` of the new screen.
fn orda_at_ship(sandbox: &Sandbox) -> Pty {
    let repo = sandbox.home_host();
    let scripts = sandbox.state.join("orda/.workflows/scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::copy(fixture("scripts/ship.js"), scripts.join("ship.js")).unwrap();
    let mut command = sandbox.orda(&repo);
    command
        .env(
            "ORDA_WORKFLOWS",
            format!(
                "sh {} {}",
                fixture("workflows.sh").display(),
                fixture("new").display()
            ),
        )
        .env(
            "ORDA_HARNESS",
            format!("sh {}", fixture("bin/harness").display()),
        )
        .env("EDITOR", format!("sh {}", fixture("editor.sh").display()))
        .env("TMPDIR", &sandbox.temp)
        .env("TERM", "xterm-256color");
    let mut pty = Pty::spawn(command);

    pty.wait("home", |rows| rows[0].contains("Orda"));
    pty.send("n");
    pty.wait("the workflows", |rows| {
        rows.iter().any(|row| row.contains("custom"))
    });
    pty.send("\t\x1b[B\x1b[B\x1b[B\r");
    pty.wait("the level of ship", |rows| rows[0].contains("new › ship"));
    pty
}

#[test]
fn the_binary_with_a_multiplexer_opens_the_editor_beside_it_and_draws_the_change() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    fs::write(sandbox.home.join("harness.multiplexer"), "").unwrap();
    let mut pty = orda_at_ship(&sandbox);
    pty.send("e");

    let harness_log = || fs::read_to_string(sandbox.home.join("harness.log")).unwrap_or_default();
    let place = until(
        || {
            let place = finished_calls(&harness_log())
                .into_iter()
                .find(|call| call[0] == "place" && call[1] == "side");
            if place.is_none() {
                thread::sleep(Duration::from_millis(20));
            }
            place
        },
        || format!("no harness place side: {}", harness_log()),
    );
    let script = place.last().unwrap().clone();
    assert!(script.ends_with("/.workflows/scripts/ship.js"), "{place:?}");
    assert_eq!(place[..4], ["place", "side", "--", "sh"], "{place:?}");
    assert!(!sandbox.home.join("editor.log").exists());

    // The editor beside Orda saves the file: the map draws the change.
    let mut file = fs::OpenOptions::new().append(true).open(&script).unwrap();
    file.write_all(b"// edited\n").unwrap();
    drop(file);
    pty.wait("the mark", |rows| {
        rows[0].contains("● changed, for this run")
    });
}

#[test]
fn the_binary_with_no_multiplexer_leaves_the_screen_to_the_editor_and_draws_the_change() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut pty = orda_at_ship(&sandbox);
    let calls =
        finished_calls(&fs::read_to_string(sandbox.home.join("harness.log")).unwrap_or_default());
    assert_eq!(calls[0], ["place", "which"], "{calls:?}");
    pty.send("e");

    until(
        || {
            if sandbox.home.join("editor.log").exists() {
                return Some(());
            }
            thread::sleep(Duration::from_millis(20));
            None
        },
        || "no editor".to_owned(),
    );
    pty.wait("the mark", |rows| {
        rows[0].contains("● changed, for this run")
    });
}

/// The binary in the directory of the project `orda`, with no host and the fake `workflows` of the fixtures `fixtures`.
fn orda_on(sandbox: &Sandbox, fixtures: &str) -> Command {
    let mut command = sandbox.orda(&sandbox.home_host());
    command
        .env(
            "ORDA_WORKFLOWS",
            format!(
                "sh {} {}",
                fixture("workflows.sh").display(),
                fixture(fixtures).display()
            ),
        )
        .env("TERM", "xterm-256color");
    command
}

/// The binary on the `map` fixtures, with the fake `harness` and a multiplexer, which the Agent screen of
/// `docs/screens.md` needs.
fn orda_walking(sandbox: &Sandbox) -> Command {
    fs::write(sandbox.home.join("harness.multiplexer"), "").unwrap();
    let mut command = orda_on(sandbox, "map");
    command.env(
        "ORDA_HARNESS",
        format!("sh {}", fixture("bin/harness").display()),
    );
    command
}

/// Waits until the binary in `pty` exits, and asserts that it exited with 0.
fn exits_well(pty: &mut Pty) {
    let status = until(
        || {
            let status = pty.child.try_wait().unwrap();
            if status.is_none() {
                thread::sleep(Duration::from_millis(20));
            }
            status
        },
        || "orda did not quit".to_owned(),
    );
    assert!(status.success(), "{status}");
}

#[test]
fn the_library_shows_when_a_run_started_in_the_local_time_zone() {
    let sandbox = Sandbox::new();
    let mut command = orda_on(&sandbox, "map");
    command.env("TZ", "IST-5:30");
    let mut pty = Pty::spawn(command);

    pty.wait("campaign on home", |rows| {
        rows.iter().any(|row| row.contains("campaign "))
    });
    pty.send("\t");
    pty.wait("the run at 13:16 in the library", |rows| {
        rows.iter()
            .any(|row| row.starts_with(" 11-09 13:16  campaign "))
    });
    pty.send("q");
    exits_well(&mut pty);
}

#[test]
fn ctrl_c_quits_the_binary_from_a_view() {
    let sandbox = Sandbox::new();
    let mut pty = Pty::spawn(orda_on(&sandbox, "map"));

    pty.wait("campaign on home", |rows| {
        rows.iter().any(|row| row.contains("campaign "))
    });
    pty.send("\t");
    pty.wait("library", |rows| rows[0].contains("library · 1 run"));
    pty.send("\x03");
    exits_well(&mut pty);
}

#[test]
fn ctrl_c_quits_the_binary_from_the_draft_line() {
    let sandbox = Sandbox::new();
    let mut pty = Pty::spawn(orda_on(&sandbox, "home"));

    pty.wait("the waiting run on home", |rows| {
        rows.iter().any(|row| row.contains("question 3 of 4"))
    });
    // The cursor starts on the waiting run, below the host line.
    pty.send("t");
    pty.send("5 levels");
    pty.wait("the draft line", |rows| {
        rows[usize::from(HEIGHT) - 1].contains("question 3 of 4  5 levels")
    });
    pty.send("\x03");
    exits_well(&mut pty);
}

#[test]
fn the_binary_turns_bracketed_paste_on_and_off_at_exit() {
    let sandbox = Sandbox::new();
    let mut pty = Pty::spawn(orda_on(&sandbox, "map"));

    pty.wait("home", |rows| rows[0].contains("Orda"));
    pty.send("q");
    exits_well(&mut pty);

    let output = String::from_utf8_lossy(&pty.output.lock().unwrap()).into_owned();
    let on = output.find("\x1b[?2004h").expect("no bracketed paste on");
    assert!(
        output[on..].contains("\x1b[?2004l"),
        "no bracketed paste off after on"
    );
}

#[test]
fn a_paste_in_the_draft_line_types_its_text_and_no_key_of_it_acts() {
    let sandbox = Sandbox::new();
    let mut pty = Pty::spawn(orda_on(&sandbox, "home"));

    pty.wait("the waiting run on home", |rows| {
        rows.iter().any(|row| row.contains("question 3 of 4"))
    });
    // The cursor starts on the waiting run, below the host line.
    pty.send("t");
    pty.wait("the draft line", |rows| {
        rows[usize::from(HEIGHT) - 1].starts_with(" question 3 of 4")
    });
    pty.send("\x1b[200~one\r\ntwo\rq\x1b[201~");
    pty.wait("the pasted text", |rows| {
        rows[usize::from(HEIGHT) - 1].contains("question 3 of 4  one two q")
    });
    assert_eq!(
        pty.child.try_wait().unwrap(),
        None,
        "orda quit on the paste"
    );
    pty.send("\x03");
    exits_well(&mut pty);
}

#[test]
fn an_alt_arrow_and_an_option_character_keep_the_new_screen_open() {
    let sandbox = Sandbox::new();
    let mut pty = Pty::spawn(orda_on(&sandbox, "map"));

    pty.wait("home", |rows| rows[0].contains("Orda"));
    pty.send("n");
    pty.wait("new", |rows| {
        rows.iter().any(|row| row.contains("work item"))
    });
    pty.send("abc");
    pty.wait("the typed text", |rows| {
        rows.iter().any(|row| row.contains("› abc▏"))
    });
    // A terminal sends Alt+← as a CSI modifier sequence, and a macOS Option key that types a character sends that
    // character.
    pty.send("\x1b[1;3D");
    pty.send("é");
    pty.wait("new with the typed character", |rows| {
        rows.iter().any(|row| row.contains("› abcé▏"))
    });
    pty.send("\x03");
    exits_well(&mut pty);
}

#[test]
fn esc_and_n_in_one_write_go_back_to_home_and_open_a_new_screen() {
    let sandbox = Sandbox::new();
    let mut pty = Pty::spawn(orda_on(&sandbox, "map"));

    pty.wait("home", |rows| rows[0].contains("Orda"));
    pty.send("n");
    pty.wait("new", |rows| {
        rows.iter().any(|row| row.contains("work item"))
    });
    pty.send("abc");
    pty.wait("the typed text", |rows| {
        rows.iter().any(|row| row.contains("› abc▏"))
    });
    // A terminal parses `esc` and `n` that come in one write as `n` with `Alt`.
    pty.send("\x1bn");
    pty.wait("a new screen with no text", |rows| {
        rows.iter().any(|row| row.contains("› ▏"))
    });
    pty.send("\x03");
    exits_well(&mut pty);
}
