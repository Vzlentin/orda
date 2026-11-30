//! The terminal tool of the drive, `tools/term.py`, run with `uv` as an agent runs it.

use std::fs;
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::support::{READ, Sandbox, output, safe_path, until};

const TOOL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/term.py");
/// The cache of `uv` is build state, so that each run does not fetch `pyte` again.
const UV_CACHE: &str = concat!(env!("CARGO_TARGET_TMPDIR"), "/uv-cache");
/// The Python of `uv` is also build state: a test never uses or installs into a Python of the user.
const UV_PYTHON: &str = concat!(env!("CARGO_TARGET_TMPDIR"), "/uv-python");

/// `uv run tools/term.py` with the directories of the sandbox.
fn tool(sandbox: &Sandbox) -> Command {
    let mut command = Command::new("uv");
    command
        .args(["run", "--quiet", TOOL])
        .env("HOME", &sandbox.home)
        .env("XDG_CONFIG_HOME", &sandbox.config)
        .env("XDG_STATE_HOME", &sandbox.state)
        .env("PATH", safe_path())
        .env("UV_CACHE_DIR", UV_CACHE)
        .env("UV_PYTHON_PREFERENCE", "only-managed")
        .env("UV_PYTHON_INSTALL_DIR", UV_PYTHON);
    command
}

/// A `serve` process, killed when the test ends.
struct Server {
    child: Child,
    socket: PathBuf,
}

impl Server {
    /// Serves `program` at 40x10 on the socket `<temp>/<name>.sock`, and waits until the socket exists.
    fn start(sandbox: &Sandbox, name: &str, deadline: &str, program: &str) -> Server {
        let socket = sandbox.temp.join(format!("{name}.sock"));
        let log_path = sandbox.temp.join(format!("{name}.log"));
        let log = fs::File::create(&log_path).unwrap();
        let child = tool(sandbox)
            .arg("serve")
            .arg(&socket)
            .args([
                "40",
                "10",
                "--deadline",
                deadline,
                "--",
                "sh",
                "-c",
                program,
            ])
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        let mut server = Server { child, socket };
        let log = || fs::read_to_string(&log_path).unwrap_or_default();
        until(
            || {
                thread::sleep(Duration::from_millis(20));
                if server.socket.exists() {
                    return Some(());
                }
                if let Some(status) = server.child.try_wait().unwrap() {
                    panic!(
                        "the server exited with {status} before its socket existed\n{}",
                        log()
                    );
                }
                None
            },
            || format!("no socket {}\n{}", server.socket.display(), log()),
        );
        server
    }

    /// Waits until the server exits, and checks that it removed its socket.
    fn ends(&mut self) {
        until(
            || {
                thread::sleep(Duration::from_millis(20));
                self.child.try_wait().unwrap()
            },
            || "the server did not exit".to_owned(),
        );
        assert!(!self.socket.exists(), "the socket is still there");
    }
}

impl Drop for Server {
    /// Sends SIGTERM, which `uv` passes to Python, and SIGKILL if `uv` is still there after one second.
    fn drop(&mut self) {
        let pid = self.child.id() as i32;
        // SAFETY: kill only sends a signal to the child, which is not reaped yet.
        unsafe { libc::kill(pid, libc::SIGTERM) };
        let deadline = Instant::now() + Duration::from_secs(1);
        while Instant::now() < deadline && matches!(self.child.try_wait(), Ok(None)) {
            thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `send <socket> <args>`.
fn send(sandbox: &Sandbox, socket: &Path, args: &[&str]) -> Output {
    output(
        tool(sandbox).arg("send").arg(socket).args(args),
        &format!("send {args:?}"),
    )
}

/// The answer of `send`, which must succeed.
fn answer(sandbox: &Sandbox, socket: &Path, args: &[&str]) -> String {
    let output = send(sandbox, socket, args);
    assert!(
        output.status.success(),
        "send {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// The one line that a failed `send` wrote on stderr.
fn failure(output: &Output) -> String {
    assert!(!output.status.success(), "send succeeded");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 1, "{stderr}");
    lines[0].to_owned()
}

#[test]
fn the_requests_type_wait_read_resize_and_quit() {
    let sandbox = Sandbox::new();
    let mut server = Server::start(
        &sandbox,
        "a",
        "60",
        r#"printf "a\033[41mbc\033[0m\n"; exec cat"#,
    );
    let socket = server.socket.clone();

    assert_eq!(
        answer(&sandbox, &socket, &["wait", "0.5", "hello"]),
        "timeout\n"
    );
    assert_eq!(answer(&sandbox, &socket, &["keys", "hello<enter>"]), "ok\n");
    assert_eq!(answer(&sandbox, &socket, &["wait", "5", "hello"]), "seen\n");

    let screen = answer(&sandbox, &socket, &["screen"]);
    assert!(screen.contains("a«bc»"), "{screen}");
    let plain = answer(&sandbox, &socket, &["screen", "plain"]);
    assert!(plain.contains("abc") && plain.contains("hello"), "{plain}");

    assert_eq!(answer(&sandbox, &socket, &["resize", "50", "12"]), "ok\n");
    assert_eq!(answer(&sandbox, &socket, &["quit"]), "ok\n");
    server.ends();
}

/// The answer of the server to `request`, sent with no check by `send`.
fn raw_answer(socket: &Path, request: &str) -> String {
    let mut stream = UnixStream::connect(socket).unwrap();
    stream.set_read_timeout(Some(READ)).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

#[test]
fn a_malformed_request_fails_and_the_server_stays_up() {
    let sandbox = Sandbox::new();
    let server = Server::start(&sandbox, "e", "60", "exec cat");
    let socket = server.socket.clone();

    let line = failure(&send(&sandbox, &socket, &["wait", "abc", "x"]));
    assert!(line.contains("bad request"), "{line}");
    let line = failure(&send(&sandbox, &socket, &["resize", "5"]));
    assert!(line.contains("bad request"), "{line}");
    let raw = raw_answer(&socket, "resize 5");
    assert!(
        raw.starts_with("bad ") && raw.lines().count() == 1,
        "{raw:?}"
    );
    let line = failure(&send(&sandbox, &socket, &["resize", "²", "5"]));
    assert!(line.contains("bad request"), "{line}");
    let raw = raw_answer(&socket, "resize ² 5");
    assert!(
        raw.starts_with("bad ") && raw.lines().count() == 1,
        "{raw:?}"
    );

    assert_eq!(answer(&sandbox, &socket, &["keys", "--x"]), "ok\n");
    assert_eq!(answer(&sandbox, &socket, &["wait", "5", "--x"]), "seen\n");
}

#[test]
fn a_screen_that_starts_with_bad_passes_through_send() {
    let sandbox = Sandbox::new();
    let server = Server::start(&sandbox, "f", "60", r#"printf "bad luck"; exec cat"#);
    let socket = server.socket.clone();

    assert_eq!(answer(&sandbox, &socket, &["wait", "5", "luck"]), "seen\n");
    let screen = answer(&sandbox, &socket, &["screen", "plain"]);
    assert!(screen.starts_with("bad luck\n"), "{screen}");
}

#[test]
fn a_silent_server_makes_send_fail_at_its_limit() {
    let sandbox = Sandbox::new();
    let socket = sandbox.temp.join("b.sock");
    // The backlog takes the connection, and no one accepts it.
    let _listener = UnixListener::bind(&socket).unwrap();
    let start = Instant::now();

    let output = send(&sandbox, &socket, &["--timeout", "1", "screen"]);

    failure(&output);
    assert!(start.elapsed() < READ / 2, "{:?}", start.elapsed());
}

#[test]
fn the_end_of_the_program_answers_its_code_and_last_screen() {
    let sandbox = Sandbox::new();
    let mut server = Server::start(&sandbox, "c", "60", "printf bye; exit 3");

    let answer = answer(&sandbox, &server.socket.clone(), &["wait", "5", "never"]);

    assert!(answer.starts_with("ended 3\nbye\n"), "{answer}");
    server.ends();
}

/// Serves a program that starts `sleep 600` in its group, and gives the server with the PID of `sleep`.
fn serve_sleep(sandbox: &Sandbox, name: &str, deadline: &str) -> (Server, i32) {
    let pid_file = sandbox.temp.join(format!("{name}.pid"));
    let program = format!("sleep 600 & echo $! > '{}'; wait", pid_file.display());
    let server = Server::start(sandbox, name, deadline, &program);
    let pid = until(
        || {
            thread::sleep(Duration::from_millis(20));
            fs::read_to_string(&pid_file).ok()?.trim().parse().ok()
        },
        || "no pid of sleep".to_owned(),
    );
    (server, pid)
}

/// Waits until the process `pid` is gone.
fn gone(pid: i32) {
    until(
        || {
            thread::sleep(Duration::from_millis(20));
            // SAFETY: signal 0 only checks that the process exists.
            let alive = unsafe { libc::kill(pid, 0) } == 0
                || io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH);
            (!alive).then_some(())
        },
        || format!("sleep {pid} is still alive"),
    );
}

#[test]
fn a_term_to_serve_ends_the_program_and_removes_the_socket() {
    let sandbox = Sandbox::new();
    let (mut server, pid) = serve_sleep(&sandbox, "t", "60");

    // SAFETY: kill only sends a signal to the child, which is not reaped yet.
    unsafe { libc::kill(server.child.id() as i32, libc::SIGTERM) };

    server.ends();
    gone(pid);
    let line = failure(&send(&sandbox, &server.socket, &["screen", "plain"]));
    assert!(line.contains("no server"), "{line}");
}

#[test]
fn the_deadline_kills_the_process_group_and_send_says_the_time_is_over() {
    let sandbox = Sandbox::new();
    let (mut server, pid) = serve_sleep(&sandbox, "d", "3");

    // The deadline passes while this wait is in progress.
    let line = failure(&send(&sandbox, &server.socket, &["wait", "30", "never"]));
    assert!(line.contains("time of the drive is over"), "{line}");
    server.ends();
    gone(pid);

    let line = failure(&send(&sandbox, &server.socket, &["screen"]));
    assert!(line.contains("time of the drive is over"), "{line}");
}

#[test]
fn a_deadline_request_moves_the_deadline_of_the_server() {
    let sandbox = Sandbox::new();
    let (mut server, pid) = serve_sleep(&sandbox, "m", "4");
    let socket = server.socket.clone();

    assert_eq!(answer(&sandbox, &socket, &["deadline", "8"]), "ok\n");
    thread::sleep(Duration::from_secs(5));
    // The first deadline passed, and the server still answers.
    assert_eq!(
        answer(&sandbox, &socket, &["wait", "0", "never"]),
        "timeout\n"
    );
    let line = failure(&send(&sandbox, &socket, &["deadline", "0"]));
    assert!(line.contains("bad request"), "{line}");

    let line = failure(&send(&sandbox, &socket, &["wait", "30", "never"]));
    assert!(line.contains("time of the drive is over"), "{line}");
    server.ends();
    gone(pid);
}

/// A program that redraws its whole screen at each SIGWINCH, and keeps writing in between.
const REDRAW: &str = r#"import os, signal

def redraw(*_):
    cols = os.get_terminal_size(1).columns
    write(("\033[2J\033[H" + "x" * cols + "\r\nEND " + str(cols)).encode())

def write(data):
    while data:
        data = data[os.write(1, data):]

signal.signal(signal.SIGWINCH, redraw)
redraw()
flood = ("\0337\033[10;1H" + "z" * 30 + "\0338").encode() * 100
while True:
    signal.pthread_sigmask(signal.SIG_BLOCK, [signal.SIGWINCH])
    write(flood)
    signal.pthread_sigmask(signal.SIG_UNBLOCK, [signal.SIGWINCH])
"#;

#[test]
fn a_resize_gives_the_screen_of_the_new_size() {
    let sandbox = Sandbox::new();
    let program = sandbox.temp.join("redraw.py");
    fs::write(&program, REDRAW).unwrap();
    let server = Server::start(
        &sandbox,
        "r",
        "120",
        &format!("exec uv run --quiet '{}'", program.display()),
    );
    let socket = server.socket.clone();

    // A redraw at the new size that reaches a screen of the old size fails some rounds, not each one.
    for round in 1..=40 {
        assert_eq!(raw_answer(&socket, "resize 50 10"), "ok\n");
        assert_eq!(
            raw_answer(&socket, "wait 5 END 50"),
            "seen\n",
            "round {round}"
        );
        assert_eq!(raw_answer(&socket, "resize 100 10"), "ok\n");
        let seen = raw_answer(&socket, "wait 5 END 100");
        let screen = raw_answer(&socket, "screen plain");
        let lines: Vec<&str> = screen.lines().collect();
        assert!(
            seen == "seen\n" && lines[0] == "x".repeat(100) && lines[1] == "END 100",
            "round {round}: {seen}{screen}"
        );
    }
}
