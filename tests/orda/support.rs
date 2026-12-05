//! The sandbox, the Git repositories and the screens that the tests share.

use std::cell::RefCell;
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{self, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use orda::app::{App, Flow};
use orda::day::{Clock, Zone};
use orda::env::{Env, Program, System};
use orda::model::knowledge::{Knowledge, Section};
use orda::model::preview::Script;
use orda::model::{HarnessHost, HomeKey, Model, Open, State, Status, Turn, View};
use orda::project::{Served, Store};
use orda::vault;
use orda::views;
use orda::watch::Link;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Modifier;
use serde_json::{Value, json};
use tempfile::TempDir;

/// The time now of the tests, 2026-11-13 13:42:40 UTC: 3 days after the runs of the fixtures, and 30 minutes after
/// the times of the store.
pub const NOW: u64 = 1_794_577_360_000;

/// The status of a run of `state` with no result.
pub fn status(state: State) -> Status {
    Status {
        state,
        result: None,
    }
}

/// The longest wait for a read: the timed read comes 5 s after the end of the read before it.
pub const READ: Duration = Duration::from_secs(15);

/// Calls `step` until it gives a value, and gives that value. After `READ`, it fails with the message of `failure`.
pub fn until<T>(mut step: impl FnMut() -> Option<T>, failure: impl FnOnce() -> String) -> T {
    let deadline = Instant::now() + READ;

    loop {
        if let Some(value) = step() {
            return value;
        }
        if Instant::now() >= deadline {
            panic!("{}", failure());
        }
    }
}

/// Runs `command` with no stdin, and gives its exit status and its output. It kills the child and fails after `READ`.
pub fn output(command: &mut Command, what: &str) -> Output {
    let mut stdout = tempfile::tempfile().unwrap();
    let mut stderr = tempfile::tempfile().unwrap();
    let child = RefCell::new(
        command
            .stdin(Stdio::null())
            .stdout(stdout.try_clone().unwrap())
            .stderr(stderr.try_clone().unwrap())
            .spawn()
            .unwrap(),
    );
    let status = until(
        || {
            let status = child.borrow_mut().try_wait().unwrap();
            if status.is_none() {
                thread::sleep(Duration::from_millis(10));
            }
            status
        },
        || {
            let mut child = child.borrow_mut();
            child.kill().unwrap();
            child.wait().unwrap();
            format!("{what} did not end in {}s", READ.as_secs())
        },
    );

    Output {
        status,
        stdout: contents(&mut stdout),
        stderr: contents(&mut stderr),
    }
}

/// All the bytes of `file`, from its start.
fn contents(file: &mut fs::File) -> Vec<u8> {
    let mut bytes = Vec::new();
    file.rewind().unwrap();
    file.read_to_end(&mut bytes).unwrap();
    bytes
}

/// The longest run of a test that makes a sandbox. The slowest test takes a few seconds.
const TEST: Duration = Duration::from_secs(120);

/// The watchdog of a test that holds a sandbox. Its thread ends the test process with a failure, and the name of the
/// test, when the sandbox is not dropped within `TEST`. The drop of the sender ends the thread.
struct Watch {
    _sender: mpsc::Sender<()>,
}

impl Watch {
    fn new() -> Watch {
        let name = thread::current().name().unwrap_or("a test").to_owned();
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            if receiver.recv_timeout(TEST) == Err(RecvTimeoutError::Timeout) {
                // The test harness captures `eprintln!` of the threads that a test starts, and the watchdog is one.
                let _ = writeln!(
                    std::io::stderr(),
                    "{name} did not end in {}s",
                    TEST.as_secs()
                );
                process::exit(1);
            }
        });
        Watch { _sender: sender }
    }
}

/// A temporary `HOME`, `XDG_CONFIG_HOME`, `XDG_STATE_HOME` and temporary directory. The watchdog ends the test process
/// when the test that holds it runs longer than `TEST`.
pub struct Sandbox {
    _watch: Watch,
    _root: TempDir,
    pub home: PathBuf,
    pub config: PathBuf,
    pub state: PathBuf,
    pub temp: PathBuf,
}

impl Sandbox {
    pub fn new() -> Sandbox {
        let root = tempfile::tempdir().unwrap();
        // Real paths, as the current directory of a process is one.
        let base = fs::canonicalize(root.path()).unwrap();
        let [home, config, state, temp] =
            ["home", "config", "state", "temp"].map(|name| base.join(name));

        for dir in [&home, &config, &state, &temp] {
            fs::create_dir(dir).unwrap();
        }

        Sandbox {
            _watch: Watch::new(),
            _root: root,
            home,
            config,
            state,
            temp,
        }
    }

    /// The environment of a process in `cwd`, with no `HARNESS_HOST`, a `workflows` command that prints `[]`, and a
    /// `harness` command that prints `no harness` on stderr and fails, so that no watch starts the real host.
    pub fn env(&self, cwd: &Path) -> Env {
        Env {
            home: self.home.clone(),
            config_home: Some(self.config.clone()),
            state_home: Some(self.state.clone()),
            harness_host: None,
            cwd: cwd.to_owned(),
            workflows: Program {
                name: "sh".to_owned(),
                args: vec!["-c".to_owned(), "printf '[]'".to_owned()],
            },
            harness: Program {
                name: "sh".to_owned(),
                args: vec![fixture("harness-fails.sh").display().to_string()],
            },
            projects: Program {
                name: "projects".to_owned(),
                args: Vec::new(),
            },
            multiplexer: false,
            path: Some(safe_path()),
            temp: self.temp.clone(),
            editor: None,
            zone: Zone::Fixed(0),
            clock: Clock::Fixed(NOW),
            system: System::Other,
        }
    }

    /// The environment of `env(cwd)`, with the fake `workflows` command that prints the fixtures of the directory
    /// `fixtures`, and the fake editor.
    pub fn fake(&self, cwd: &Path, fixtures: &Path) -> Env {
        Env {
            workflows: Program {
                name: "sh".to_owned(),
                args: vec![
                    fixture("workflows.sh").display().to_string(),
                    fixtures.display().to_string(),
                ],
            },
            editor: Some(Program {
                name: "sh".to_owned(),
                args: vec![fixture("editor.sh").display().to_string()],
            }),
            ..self.env(cwd)
        }
    }

    /// The lines that the fake `workflows` command logged, one for each call: the directory, `HARNESS_HOST`,
    /// `XDG_STATE_HOME`, `XDG_CONFIG_HOME` and the arguments.
    pub fn log(&self) -> Vec<String> {
        fs::read_to_string(self.home.join("workflows.log"))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    /// The lines of `log()` of the calls that resume a run.
    pub fn resumes(&self) -> Vec<String> {
        self.log()
            .into_iter()
            .filter(|line| line.contains(" resume "))
            .collect()
    }

    /// The host `orda` of the fixtures of `home`, a Git repository on `main`: `ship/add-the-todo-verbs` has a
    /// commit that `main` does not have, and `ship/rename-the-todo-states`, the branch of the run `...05`, is merged
    /// into `main`.
    pub fn home_host(&self) -> PathBuf {
        let repo = self.dir("orda");
        self.repo(&repo, "main");
        self.git(&repo, &["branch", "ship/rename-the-todo-states"]);
        self.git(&repo, &["switch", "-q", "-c", "ship/add-the-todo-verbs"]);
        self.commit(&repo, "add the todo verbs");
        self.git(&repo, &["switch", "-q", "main"]);
        self.write_hosts(&serde_json::json!({ "orda": repo }).to_string());
        repo
    }

    /// Writes `hosts.json` under `XDG_CONFIG_HOME`, and gives its path.
    pub fn write_hosts(&self, text: &str) -> PathBuf {
        write(&self.config, text)
    }

    /// A new directory `name` in the home directory.
    pub fn dir(&self, name: &str) -> PathBuf {
        let dir = self.home.join(name);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Makes `dir` a Git repository with one empty commit on `branch`.
    pub fn repo(&self, dir: &Path, branch: &str) {
        self.git(dir, &["init", "-q", "-b", branch]);
        self.commit(dir, "start");
    }

    /// An empty commit on the branch of `dir`.
    pub fn commit(&self, dir: &Path, message: &str) {
        self.git(
            dir,
            &[
                "-c",
                "user.name=Orda",
                "-c",
                "user.email=orda@example.com",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                message,
            ],
        );
    }

    pub fn git(&self, dir: &Path, args: &[&str]) {
        let output = output(
            self.env(dir)
                .command("git")
                .args(args)
                .current_dir(dir)
                .env("GIT_CONFIG_NOSYSTEM", "1"),
            &format!("git {args:?}"),
        );

        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// The `orda` binary in `cwd`, with the directories of the sandbox, no `HARNESS_HOST`, and the `harness` of
    /// `env`.
    pub fn orda(&self, cwd: &Path) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_orda"));
        command
            .current_dir(cwd)
            .env_remove("HARNESS_HOST")
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", &self.config)
            .env("XDG_STATE_HOME", &self.state)
            .env(
                "ORDA_HARNESS",
                format!("sh {}", fixture("harness-fails.sh").display()),
            )
            .env("PATH", safe_path())
            .env("TZ", "UTC")
            .stdin(Stdio::null());
        command
    }
}

/// The `PATH` of the test process with the `git` of `tests/fixtures/git` and the fake `open` and `xdg-open` of
/// `tests/fixtures/browser` first, so that no Git gets the `GIT_*` variables of the caller, and no test opens a link
/// in the real browser.
pub fn safe_path() -> OsString {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs = [fixture("git"), fixture("browser")]
        .into_iter()
        .chain(std::env::split_paths(&path));

    std::env::join_paths(dirs).unwrap()
}

/// `env` with the fake `projects` of the fixtures, which logs to `$HOME/harness.log`, and a `harness` that fails with
/// no log and no stderr, so that a call that goes to `harness` in place of `projects` fails the test.
pub fn fake_projects(env: Env) -> Env {
    Env {
        projects: Program {
            name: "sh".to_owned(),
            args: vec![fixture("bin/harness").display().to_string()],
        },
        harness: Program {
            name: "sh".to_owned(),
            args: vec!["-c".to_owned(), "exit 3".to_owned()],
        },
        ..env
    }
}

/// `env` with a multiplexer, and the fake `harness`.
pub fn with_multiplexer(env: Env) -> Env {
    Env {
        multiplexer: true,
        harness: Program {
            name: "sh".to_owned(),
            args: vec![fixture("bin/harness").display().to_string()],
        },
        ..env
    }
}

/// The finished calls in the log of a fake command, each one with its arguments. A blank line ends each call, so the
/// text after the last blank line is a call that is still being written, and is left out.
pub fn finished_calls(log: &str) -> Vec<Vec<String>> {
    let finished = log.rfind("\n\n").map_or("", |end| &log[..end + 2]);
    finished
        .split_terminator("\n\n")
        .map(|call| call.lines().map(String::from).collect())
        .collect()
}

/// The finished calls of the fake command `name`, from `$HOME/<name>.log`, once `count` calls came. It fails after
/// `READ`.
pub fn fake_calls(sandbox: &Sandbox, app: &mut App, name: &str, count: usize) -> Vec<Vec<String>> {
    let path = sandbox.home.join(format!("{name}.log"));
    until(
        || {
            let calls = finished_calls(&fs::read_to_string(&path).unwrap_or_default());

            if calls.len() >= count {
                return Some(calls);
            }
            app.receive(Duration::from_millis(50));
            None
        },
        || format!("no {count} {name} calls in {}", path.display()),
    )
}

/// The `place` call of the fake `harness` and the folder that it ran in, `$HOME/harness.cwd`, once both came. The fake
/// logs the call before it writes the folder. It fails after `READ`.
pub fn placed(sandbox: &Sandbox, app: &mut App) -> (Vec<String>, String) {
    let (log, cwd) = (
        sandbox.home.join("harness.log"),
        sandbox.home.join("harness.cwd"),
    );
    until(
        || {
            let calls = finished_calls(&fs::read_to_string(&log).unwrap_or_default());
            let call = calls
                .into_iter()
                .find(|call| call.first().is_some_and(|word| word == "place"));

            if let (Some(call), Ok(cwd)) = (call, fs::read_to_string(&cwd)) {
                return Some((call, cwd));
            }
            app.receive(Duration::from_millis(50));
            None
        },
        || format!("no place call and folder in {}", log.display()),
    )
}

/// Writes `harness/hosts.json` in the configuration directory `config`, and gives its path.
pub fn write(config: &Path, text: &str) -> PathBuf {
    let path = config.join("harness").join("hosts.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path
}

/// A copy of the fixtures of the directory `dir` in the sandbox, for a test that changes them.
pub fn copy(sandbox: &Sandbox, dir: &str) -> PathBuf {
    let copy = sandbox.dir(&format!("fixtures-{dir}"));
    copy_files(dir, &copy);
    copy
}

/// Copies each file of the fixtures of the directory `dir` into `to`, in place of the file of the same name.
fn copy_files(dir: &str, to: &Path) {
    for entry in fs::read_dir(fixture(dir)).unwrap() {
        let path = entry.unwrap().path();
        fs::copy(&path, to.join(path.file_name().unwrap())).unwrap();
    }
}

/// The fixtures of `host` in the sandbox, with each file of the fixtures of the directory `dir` in place of the file
/// of the same name.
pub fn fixtures_from(sandbox: &Sandbox, dir: &str) -> PathBuf {
    let fixtures = copy(sandbox, "host");
    copy_files(dir, &fixtures);
    fixtures
}

/// The links that the fake `open` and `xdg-open` of `tests/fixtures/browser` opened, once `count` came. It fails after
/// `READ`.
pub fn opened(sandbox: &Sandbox, app: &mut App, count: usize) -> Vec<String> {
    until(
        || {
            let log = fs::read_to_string(sandbox.home.join("open.log")).unwrap_or_default();
            let links: Vec<String> = log.lines().map(String::from).collect();

            if links.len() >= count {
                return Some(links);
            }
            app.receive(Duration::from_millis(50));
            None
        },
        || format!("no {count} links opened"),
    )
}

/// The event of the store with the lists of `value`, and each list that it does not give empty.
pub fn store_event(value: Value) -> Value {
    let mut event = json!({
        "persons": [], "rules": [], "threads": [], "parleys": [], "asks": [], "items": [], "degraded": [],
        "removed": {
            "persons": [], "rules": [], "threads": [], "parleys": [], "asks": [], "items": []
        }
    });
    for (key, value) in value.as_object().unwrap() {
        event[key] = value.clone();
    }
    event
}

/// The fixtures of `host` in the sandbox, with the file `<name>.jsonl` that has `lines`.
pub fn fixtures_with(sandbox: &Sandbox, name: &str, lines: &str) -> PathBuf {
    let fixtures = copy(sandbox, "host");
    fs::write(fixtures.join(format!("{name}.jsonl")), lines).unwrap();
    fixtures
}

/// Replaces `from` with `to` in the file `path`, which has `from`.
pub fn replace(path: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains(from), "{from}");
    fs::write(path, text.replace(from, to)).unwrap();
}

/// The path of `tests/fixtures/<path>`.
pub fn fixture(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(path)
}

/// The entries of `workflows outline --json` of the fixture `new/outline.json`, of the workflows `names`, in that order.
pub fn scripts(names: &[&str]) -> Vec<Script> {
    let catalog: Vec<Script> =
        serde_json::from_str(&fs::read_to_string(fixture("new/outline.json")).unwrap()).unwrap();

    names
        .iter()
        .map(|name| {
            catalog
                .iter()
                .find(|script| script.workflow() == *name)
                .unwrap()
                .clone()
        })
        .collect()
}

/// The fixtures of `new` with the entry of a script with a bad meta, `outline-bad.json`, at the end of `outline.json`.
pub fn bad_fixtures(sandbox: &Sandbox) -> PathBuf {
    let fixtures = copy(sandbox, "new");
    let outline = fixtures.join("outline.json");
    let mut entries: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(&outline).unwrap()).unwrap();
    entries.push(
        serde_json::from_str(&fs::read_to_string(fixtures.join("outline-bad.json")).unwrap())
            .unwrap(),
    );
    fs::write(&outline, Value::from(entries).to_string()).unwrap();
    fixtures
}

/// The error of the entry of `outline-bad.json`.
pub const BAD: &str = "bad: meta.outline/0/kind must be agent, run or loop";

/// The headings of the screens of `docs/screens.md`.
pub fn headings() -> Vec<String> {
    screens_text()
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .map(String::from)
        .collect()
}

/// The rows of the screen under `## <heading>` of `docs/screens.md`. Each row has the width that the heading gives.
pub fn screen(heading: &str) -> Vec<String> {
    let text = screens_text();
    let title = format!("## {heading}");
    let mut lines = text.lines().skip_while(|line| *line != title);
    assert!(lines.next().is_some(), "no screen {heading}");

    let width: usize = heading
        .rsplit_once('(')
        .and_then(|(_, rest)| rest.strip_suffix(" columns)"))
        .and_then(|width| width.parse().ok())
        .unwrap_or_else(|| panic!("no width in {heading}"));

    let rows: Vec<String> = lines
        .skip_while(|line| *line != "```text")
        .skip(1)
        .take_while(|line| *line != "```")
        .map(String::from)
        .collect();

    assert!(!rows.is_empty(), "{heading} has no rows");

    for row in &rows {
        assert_eq!(row.chars().count(), width, "{heading}: {row:?}");
    }

    rows
}

fn screens_text() -> String {
    fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/screens.md")).unwrap()
}

/// A test terminal of `width` columns and `height` rows.
pub fn terminal(width: u16, height: u16) -> Terminal<TestBackend> {
    let Ok(terminal) = Terminal::new(TestBackend::new(width, height));
    terminal
}

/// Draws the model of `app` in `terminal`.
pub fn draw(terminal: &mut Terminal<TestBackend>, app: &App) {
    let Ok(_) = terminal.draw(|frame| views::draw(frame, app.model()));
}

/// The rows of the model of `app`, drawn in a terminal of `width` columns and `height` rows.
pub fn screen_of(app: &App, width: u16, height: u16) -> Vec<String> {
    let mut terminal = terminal(width, height);
    draw(&mut terminal, app);
    rows(&terminal)
}

/// The rows of the terminal, as text.
pub fn rows(terminal: &Terminal<TestBackend>) -> Vec<String> {
    let buffer = terminal.backend().buffer();

    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect()
        })
        .collect()
}

/// Presses the key `code` with no modifier in `app`.
pub fn press(app: &mut App, code: KeyCode) -> Flow {
    app.update(&Event::Key(KeyEvent::new(code, KeyModifiers::NONE)))
}

/// Presses the keys `codes` in order.
pub fn presses(app: &mut App, codes: &[KeyCode]) {
    for code in codes {
        press(app, *code);
    }
}

/// Puts the cursor of home of `app` on the line `key`: it presses `Up` once for each line of home, so that the cursor
/// is on the first line that can be selected wherever it was, then `Down` once for each line that can be selected
/// before the line. It fails when home has no line `key`.
pub fn select(app: &mut App, key: HomeKey) {
    let lines = app.model().home();
    let keys: Vec<HomeKey> = lines.iter().map(|line| line.key()).collect();
    let Some(at) = keys.iter().position(|line| *line == key) else {
        panic!("home has no line {key:?}: {keys:?}");
    };
    let downs = lines[..at].iter().filter(|line| line.selectable()).count();
    presses(app, &vec![KeyCode::Up; keys.len()]);
    presses(app, &vec![KeyCode::Down; downs]);
    assert_eq!(app.model().home_cursor(), at, "{key:?}: {keys:?}");
}

/// Takes the messages of `app` until `done` holds for its model, and fails after `READ`.
pub fn wait_until(app: &mut App, what: &str, done: impl Fn(&Model) -> bool) {
    until(
        || {
            if done(app.model()) {
                return Some(());
            }
            app.receive(Duration::from_millis(50));
            None
        },
        || format!("no {what}"),
    );
}

/// Waits until the watch of the tree and the watch of the store of `app` report that their start of the host failed, as
/// the `harness` of `Sandbox::env` fails at once.
pub fn unstarted(app: &mut App) {
    wait_until(app, "a start of the host that failed", |model| {
        matches!(model.host(), Link::Unstarted(_)) && matches!(model.store(), Link::Unstarted(_))
    });
}

/// Waits until the first read of the runs of `app` ends and its watches report the start of the host that failed, so
/// that home has its runs and the host line of `Home with a host that did not start`.
pub fn first_read(app: &mut App) {
    wait_until(app, "the first read", |model| !model.reading());
    unstarted(app);
}

/// The app on the project `orda`, a repository on `main` whose runs are `[]`.
pub fn start(sandbox: &Sandbox) -> App {
    start_on(sandbox, None)
}

/// The app of `start`, with `path` as the `PATH` of its `Env` when it is given, else the `PATH` of the sandbox, which
/// has the fake `open` and `xdg-open` first.
pub fn start_on(sandbox: &Sandbox, path: Option<OsString>) -> App {
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_hosts(&json!({ "orda": repo }).to_string());
    let env = sandbox.env(&repo);
    let env = Env {
        path: path.or_else(|| env.path.clone()),
        ..env
    };

    App::start(env, None).unwrap()
}

/// The app on the project `orda`, a repository on `main` with no run, and a host with the store of the fixtures of
/// `fixtures`, with its store and its tree taken.
pub fn knowledge_app_with(sandbox: &Sandbox, fixtures: PathBuf) -> (Host, App) {
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_hosts(&json!({ "orda": repo }).to_string());
    let host = Host::serve(sandbox, "orda", &fixtures);
    let mut app = App::start(sandbox.env(&repo), None).unwrap();

    wait_until(&mut app, "store and tree", |model| {
        matches!(model.store(), Link::Watched(_)) && matches!(model.host(), Link::Watched(_))
    });
    (host, app)
}

/// The app of `knowledge_app_with` with the store of the fixtures of `knowledge`.
pub fn knowledge_app(sandbox: &Sandbox) -> (Host, App) {
    knowledge_app_with(sandbox, fixtures_from(sandbox, "knowledge"))
}

/// The vault of the project `orda` of `sandbox`.
pub fn vault_dir(sandbox: &Sandbox) -> PathBuf {
    vault::folder(&sandbox.env(&sandbox.home), "orda")
}

/// The app of `knowledge_app`, once Orda wrote `rules.md`.
pub fn ruled_app(sandbox: &Sandbox) -> (Host, App) {
    let (host, app) = knowledge_app(sandbox);
    let vault = vault_dir(sandbox);
    until(
        || vault.join("rules.md").is_file().then_some(()),
        || "no rules.md".to_owned(),
    );
    (host, app)
}

/// The app of `ruled_app`, with the notes of `tests/fixtures/vault` in its vault: an index, and the folder
/// `decisions` with its index and the notes `decisions/knowledge` and `decisions/walk`, which follow the structure.
pub fn vault_app(sandbox: &Sandbox) -> (Host, App) {
    let (host, app) = ruled_app(sandbox);
    copy_tree(&fixture("vault"), &vault_dir(sandbox));
    (host, app)
}

/// Copies each file of the folder `from` and of its subfolders into the folder `to`, at the same path, in place of
/// the file of the same name.
pub fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            fs::copy(&path, target).unwrap();
        }
    }
}

/// Checks the screens `<name> (40|100|160 columns)` against the app.
pub fn check_screens(app: &App, name: &str) {
    for width in [40, 100, 160] {
        let heading = format!("{name} ({width} columns)");
        let expected = screen(&heading);

        assert_eq!(
            screen_of(app, width, expected.len() as u16),
            expected,
            "{heading}"
        );
    }
}

/// The store of the fixtures of `knowledge`.
pub fn knowledge_store() -> Store {
    let line: Value = serde_json::from_str(
        &fs::read_to_string(fixture("knowledge/watch-project.jsonl")).unwrap(),
    )
    .unwrap();
    serde_json::from_value(line["value"].clone()).unwrap()
}

/// The knowledge screen that `model` shows, if it shows it.
pub fn shown_knowledge(model: &Model) -> Option<&Knowledge> {
    match model.view() {
        View::Store(stack) => stack.top().knowledge(),
        _ => None,
    }
}

/// The section of the knowledge screen that `model` shows, if it shows it.
pub fn shown_section(model: &Model) -> Option<Section> {
    shown_knowledge(model).map(|knowledge| knowledge.section)
}

/// Opens the knowledge screen of `model` from home, and shows `section` with `tab`.
pub fn open_section(model: &mut Model, section: Section) {
    assert_eq!(model.open_knowledge(), Some(Open::Notes));
    while shown_section(model) != Some(section) {
        model.tab(Turn::Next);
    }
}

/// Presses `shift tab` in `app`.
pub fn shift_tab(app: &mut App) -> Flow {
    app.update(&Event::Key(KeyEvent::new(
        KeyCode::BackTab,
        KeyModifiers::SHIFT,
    )))
}

/// A model of the hosts `orda` and `other` on `orda`, with the store of the fixtures of `knowledge`.
pub fn knowledge_model() -> Model {
    let hosts = ["orda", "other"].map(|name| HarnessHost {
        name: name.to_owned(),
        dir: PathBuf::from("/tmp").join(name),
    });
    let mut model = Model::new(hosts.to_vec(), 0, None, Zone::Fixed(0), NOW);
    model.set_store(Link::Watched(Served::Store(knowledge_store())));
    model
}

/// The rows of `model`, drawn in a terminal of `width` columns and `height` rows.
pub fn model_screen(model: &Model, width: u16, height: u16) -> Vec<String> {
    let mut terminal = terminal(width, height);
    let Ok(_) = terminal.draw(|frame| views::draw(frame, model));
    rows(&terminal)
}

/// The longest time that the fake host holds the reply to a request for another request of its type.
const HOLD: Duration = Duration::from_secs(1);

/// The hold of the reply to one request of the fake host.
#[derive(Default)]
enum Hold {
    #[default]
    Off,
    /// Hold the reply to the next request of this type.
    Next(String),
    /// The reply to a request of this type waits for another request of this type.
    Waiting(String),
}

/// What the connections of a fake host share.
#[derive(Default)]
struct Shared {
    requests: Mutex<Vec<Value>>,
    /// The hold of the reply to one request.
    hold: Mutex<Hold>,
    /// Wakes the request whose reply waits.
    released: Condvar,
    /// The requests that came while the reply to a request of their type waited.
    overtakers: Mutex<Vec<Value>>,
    /// The `watch-tree` and `watch-project` connections, each with its request type.
    watches: Mutex<Vec<(String, UnixStream)>>,
    /// The `watch` connections, each with its handle or conversation.
    targets: Mutex<Vec<(String, UnixStream)>>,
    stopped: AtomicBool,
}

/// A fake harness host: a Unix socket at `<state>/harness/<project>/host.sock` that answers each request line with the
/// lines of `<fixtures>/<type>.jsonl`, or of `<fixtures>/watch-<handle or conversation>.jsonl` for a `watch`, or of
/// `<fixtures>/thread-<id>.jsonl` for a `thread` read when it exists, and with an error reply when the file does not
/// exist. An empty file closes the connection with no reply. One thread serves each connection. The socket binds at
/// `bind.sock` in the same folder, and takes the name `host.sock` once it listens, so that a client never finds a
/// socket file that refuses it.
pub struct Host {
    socket: PathBuf,
    shared: Arc<Shared>,
}

impl Host {
    pub fn serve(sandbox: &Sandbox, project: &str, fixtures: &Path) -> Host {
        let socket = sandbox
            .state
            .join("harness")
            .join(project)
            .join("host.sock");
        let folder = socket.parent().unwrap();
        fs::create_dir_all(folder).unwrap();
        let bound = folder.join("bind.sock");
        let listener = UnixListener::bind(&bound).unwrap();
        fs::rename(&bound, &socket).unwrap();
        let shared = Arc::new(Shared::default());
        let fixtures = fixtures.to_owned();
        let accepting = Arc::clone(&shared);

        thread::spawn(move || {
            for stream in listener.incoming() {
                if accepting.stopped.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(stream) = stream else { return };
                let shared = Arc::clone(&accepting);
                let fixtures = fixtures.clone();
                thread::spawn(move || answer(stream, &fixtures, &shared));
            }
        });

        Host { socket, shared }
    }

    /// The request lines that the host got, in order.
    pub fn requests(&self) -> Vec<Value> {
        self.shared.requests.lock().unwrap().clone()
    }

    /// Holds the reply to the next request of the type `kind` until another request of that type comes, or `HOLD`
    /// passes. A client that waits for each reply before its next request sends no request in that time.
    pub fn hold_next(&self, kind: &str) {
        *self.shared.hold.lock().unwrap() = Hold::Next(kind.to_owned());
    }

    /// The requests that came while the reply to a request of their type waited, in order.
    pub fn overtakers(&self) -> Vec<Value> {
        self.shared.overtakers.lock().unwrap().clone()
    }

    /// Sends `line` and a line break on each connection of the request type `kind`, `watch-tree` or `watch-project`.
    pub fn push(&self, kind: &str, line: &str) {
        for (of, watch) in self.shared.watches.lock().unwrap().iter_mut() {
            if of == kind {
                // A watch that the client closed takes no line.
                let _ = watch.write_all(format!("{line}\n").as_bytes());
            }
        }
    }

    /// Sends `line` and a line break on each `watch` connection of `target`, a handle or a conversation.
    pub fn push_watch(&self, target: &str, line: &str) {
        for (of, watch) in self.shared.targets.lock().unwrap().iter_mut() {
            if of == target {
                // A watch that the client closed takes no line.
                let _ = watch.write_all(format!("{line}\n").as_bytes());
            }
        }
    }

    /// The requests of the type `kind` that the host got, in order, once `count` came. It takes the messages of `app`
    /// while it waits, and fails after `READ`.
    pub fn requests_of(&self, kind: &str, app: &mut App, count: usize) -> Vec<Value> {
        until(
            || {
                let requests: Vec<Value> = self
                    .requests()
                    .into_iter()
                    .filter(|request| request["type"] == kind)
                    .collect();

                if requests.len() >= count {
                    return Some(requests);
                }
                app.receive(Duration::from_millis(50));
                None
            },
            || format!("no {count} {kind} requests"),
        )
    }

    /// Closes each connection of the request type `kind`, `watch-tree` or `watch-project`.
    pub fn close(&self, kind: &str) {
        self.shared.watches.lock().unwrap().retain(|(of, watch)| {
            if of == kind {
                let _ = watch.shutdown(std::net::Shutdown::Both);
            }
            of != kind
        });
    }
}

/// The `item set` requests that the host got.
pub fn item_sets(host: &Host) -> Vec<Value> {
    host.requests()
        .into_iter()
        .filter(|request| request["type"] == "item" && request["action"] == "set")
        .collect()
}

impl Drop for Host {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::SeqCst);
        let watches = self
            .shared
            .watches
            .lock()
            .unwrap()
            .drain(..)
            .collect::<Vec<_>>();
        let targets = self
            .shared
            .targets
            .lock()
            .unwrap()
            .drain(..)
            .collect::<Vec<_>>();

        for (_, watch) in watches.into_iter().chain(targets) {
            let _ = watch.shutdown(std::net::Shutdown::Both);
        }
        // A connection ends the wait of the accept loop, which then sees the stop.
        let _ = UnixStream::connect(&self.socket);
        let _ = fs::remove_file(&self.socket);
    }
}

fn answer(stream: UnixStream, fixtures: &Path, shared: &Shared) {
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };

    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        let request: Value = serde_json::from_str(&line).unwrap();
        shared.requests.lock().unwrap().push(request.clone());

        let kind = request["type"].as_str().unwrap_or_default();
        hold(shared, kind, &request);
        let target = request["handle"]
            .as_str()
            .or(request["conversation"].as_str());
        let watch = target
            .filter(|_| kind == "watch")
            .map(|target| format!("watch-{target}"));
        let thread = request["id"]
            .as_u64()
            .filter(|_| kind == "thread" && request["action"] == "read")
            .map(|id| format!("thread-{id}"));
        let action = request["action"]
            .as_str()
            .map(|action| format!("{kind}-{action}"));
        let name = [watch, thread, action]
            .into_iter()
            .flatten()
            .find(|name| fixtures.join(format!("{name}.jsonl")).exists())
            .unwrap_or_else(|| kind.to_owned());

        if kind == "watch-tree" || kind == "watch-project" {
            shared
                .watches
                .lock()
                .unwrap()
                .push((kind.to_owned(), writer.try_clone().unwrap()));
        }
        if let Some(target) = target.filter(|_| kind == "watch") {
            shared
                .targets
                .lock()
                .unwrap()
                .push((target.to_owned(), writer.try_clone().unwrap()));
        }

        let text =
            fs::read_to_string(fixtures.join(format!("{name}.jsonl"))).unwrap_or_else(|_| {
                format!("{{\"ok\":false,\"error\":\"Unknown request: {name}\"}}\n")
            });

        if text.is_empty() {
            // The connection that `push_watch` keeps would keep the socket open after a drop.
            let _ = writer.shutdown(std::net::Shutdown::Both);
            return;
        }
        if writer.write_all(text.as_bytes()).is_err() {
            return;
        }
    }
}

/// Holds the reply to `request` of the type `kind` when `Host::hold_next` asked for it, until another request of that
/// type comes or `HOLD` passes. Releases the held reply when `request` is that other request.
fn hold(shared: &Shared, kind: &str, request: &Value) {
    let mut hold = shared.hold.lock().unwrap();

    match &*hold {
        Hold::Next(of) if of == kind => {
            *hold = Hold::Waiting(kind.to_owned());
            let (mut hold, _) = shared
                .released
                .wait_timeout_while(hold, HOLD, |hold| matches!(hold, Hold::Waiting(_)))
                .unwrap();
            *hold = Hold::Off;
        }
        Hold::Waiting(of) if of == kind => {
            shared.overtakers.lock().unwrap().push(request.clone());
            *hold = Hold::Off;
            shared.released.notify_all();
        }
        _ => {}
    }
}

/// The text of the cells of row `y` of `buffer` from column `x` that have `Modifier::BOLD`, and of those that do not.
pub fn bold_split(buffer: &Buffer, y: u16) -> (String, String) {
    let mut bold = String::new();
    let mut plain = String::new();

    for x in 0..buffer.area.width {
        let cell = &buffer[(x, y)];
        match cell.modifier.contains(Modifier::BOLD) {
            true => bold.push_str(cell.symbol()),
            false => plain.push_str(cell.symbol()),
        }
    }
    (bold, plain.trim_end().to_owned())
}

/// `left`, then `place`, 2 spaces and `age` right-aligned in `age_width` columns at the end of a row of `width`
/// columns with its margin.
pub fn aged(width: usize, left: &str, place: &str, age: &str, age_width: usize) -> String {
    let right = format!("{place}  {age:>age_width$} ");
    let gap = width - left.chars().count() - right.chars().count();

    format!("{left}{}{right}", " ".repeat(gap))
}

/// `row` up to the end of `title`.
pub fn through<'a>(row: &'a str, title: &str) -> &'a str {
    &row[..row.find(title).unwrap() + title.len()]
}
