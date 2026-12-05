//! The process environment, read once, every spawn of a child command with the lock around it, and the run of a child
//! command in it, with its error line.
//! Tests build an `Env` with temporary directories.

use std::ffi::{OsStr, OsString};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::day::{Clock, Zone};

/// The environment that Orda uses. An empty variable counts as unset.
#[derive(Clone, Debug)]
pub struct Env {
    /// The home directory, also the directory of the host `main`.
    pub home: PathBuf,
    /// `XDG_CONFIG_HOME`.
    pub config_home: Option<PathBuf>,
    /// `XDG_STATE_HOME`.
    pub state_home: Option<PathBuf>,
    /// `HARNESS_HOST`.
    pub harness_host: Option<String>,
    /// The current directory.
    pub cwd: PathBuf,
    /// The `workflows` command: `ORDA_WORKFLOWS`, else `workflows` on `PATH`.
    pub workflows: Program,
    /// The `harness` command that opens an agent in Pi and starts the host: `ORDA_HARNESS`, else `harness` on `PATH`.
    pub harness: Program,
    /// The `projects` command that reads the store: `ORDA_PROJECTS`, else `projects` on `PATH`.
    pub projects: Program,
    /// Whether a multiplexer is known: true when `<harness> place which` exits 0 at the start.
    pub multiplexer: bool,
    /// `PATH`, which the child processes get and use to find their program. None keeps the `PATH` of this process.
    pub path: Option<OsString>,
    /// The temporary directory of the system, where the map before a run makes its folder.
    pub temp: PathBuf,
    /// `EDITOR`, split on spaces: the editor of a prompt or a script of a map before a run.
    pub editor: Option<Program>,
    /// The time zone that shows the times: the local time zone of the system.
    pub zone: Zone,
    /// The clock that gives the time now, from which home shows the age of its lines: the clock of the system.
    pub clock: Clock,
    /// The system that Orda runs on, which gives the commands that read the clipboard.
    pub system: System,
}

/// The system that Orda runs on: macOS, Linux in WSL, or another system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Mac,
    Wsl,
    Other,
}

impl System {
    /// The system of a build for macOS when `macos` holds, else WSL when `wsl_var` holds (`WSL_DISTRO_NAME` or `WSLENV`
    /// is set) or when `proc_version`, the text of `/proc/version`, has `microsoft` or `wsl` in any case, else another
    /// system.
    pub fn of(macos: bool, wsl_var: bool, proc_version: &str) -> System {
        let version = proc_version.to_lowercase();

        if macos {
            System::Mac
        } else if wsl_var || version.contains("microsoft") || version.contains("wsl") {
            System::Wsl
        } else {
            System::Other
        }
    }
}

/// A command line: the program and its first arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub args: Vec<String>,
}

impl Program {
    /// The words of `line`, split on spaces, else `default` with no argument. A line with no word counts as unset.
    pub fn parse(line: Option<&str>, default: &str) -> Program {
        line.and_then(Program::words).unwrap_or_else(|| Program {
            name: default.to_owned(),
            args: Vec::new(),
        })
    }

    /// The words of `line`, split on spaces, none for a line with no word.
    pub fn words(line: &str) -> Option<Program> {
        let mut words = line
            .split(' ')
            .filter(|word| !word.is_empty())
            .map(String::from);

        Some(Program {
            name: words.next()?,
            args: words.collect(),
        })
    }
}

impl Env {
    /// The environment of this process. It runs `<harness> place which` once to know whether a multiplexer is known.
    pub fn read() -> io::Result<Env> {
        let home = std::env::home_dir()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home directory"))?;

        let [harness_host, workflows, harness, projects, editor] = [
            "HARNESS_HOST",
            "ORDA_WORKFLOWS",
            "ORDA_HARNESS",
            "ORDA_PROJECTS",
            "EDITOR",
        ]
        .map(|name| var(name).map(|value| value.to_string_lossy().into_owned()));

        let mut env = Env {
            home,
            config_home: var("XDG_CONFIG_HOME").map(PathBuf::from),
            state_home: var("XDG_STATE_HOME").map(PathBuf::from),
            harness_host,
            cwd: std::env::current_dir()?,
            workflows: Program::parse(workflows.as_deref(), "workflows"),
            harness: Program::parse(harness.as_deref(), "harness"),
            projects: Program::parse(projects.as_deref(), "projects"),
            multiplexer: false,
            path: var("PATH"),
            temp: std::env::temp_dir(),
            editor: editor.as_deref().and_then(Program::words),
            zone: Zone::Local,
            clock: Clock::System,
            system: System::of(
                cfg!(target_os = "macos"),
                var("WSL_DISTRO_NAME").is_some() || var("WSLENV").is_some(),
                &std::fs::read_to_string("/proc/version").unwrap_or_default(),
            ),
        };
        env.multiplexer = run_program(&env, &env.harness, "harness", &["place", "which"]).is_ok();

        Ok(env)
    }

    /// The configuration directory: `XDG_CONFIG_HOME`, default `~/.config`.
    pub fn config(&self) -> PathBuf {
        self.config_home
            .clone()
            .unwrap_or_else(|| self.home.join(".config"))
    }

    /// The state directory: `XDG_STATE_HOME`, default `~/.local/state`.
    pub fn state(&self) -> PathBuf {
        self.state_home
            .clone()
            .unwrap_or_else(|| self.home.join(".local").join("state"))
    }

    /// A child process that sees the `HOME`, `XDG_CONFIG_HOME`, `XDG_STATE_HOME` and `PATH` of this environment. Its
    /// program is found on that `PATH`.
    pub fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        command.env("HOME", &self.home);

        if let Some(path) = &self.path {
            command.env("PATH", path);
        }

        for (name, dir) in [
            ("XDG_CONFIG_HOME", &self.config_home),
            ("XDG_STATE_HOME", &self.state_home),
        ] {
            match dir {
                Some(dir) => command.env(name, dir),
                None => command.env_remove(name),
            };
        }

        command
    }
}

/// Runs `command`, which `label` names in its errors, with no input, and gives its stdout. A command that does not start
/// gives `<label>: <error>`, and a command that fails gives its error line.
pub fn run(command: Command, label: &str) -> Result<Vec<u8>, String> {
    exec(command, label, None)
}

/// Runs `command` as `run` does, but writes `input` to its stdin and then closes it. A command that exits before it
/// reads all of `input` gives the result of its exit.
pub fn run_with(command: Command, label: &str, input: &str) -> Result<Vec<u8>, String> {
    exec(command, label, Some(input))
}

/// Runs `command`, which `label` names in its errors, with `input` on its stdin, else no stdin, waits for it, and gives
/// its stdout, or the error line of a command that does not start, that refuses its input or that fails.
fn exec(mut command: Command, label: &str, input: Option<&str>) -> Result<Vec<u8>, String> {
    let stdin = match input {
        Some(_) => Stdio::piped(),
        None => Stdio::null(),
    };
    let mut child = spawn(
        command
            .stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )
    .map_err(|error| format!("{label}: {error}"))?;

    if let Some(input) = input {
        let mut stdin = child.stdin.take().expect("the stdin of the child is piped");
        if let Err(error) = stdin.write_all(input.as_bytes())
            && error.kind() != io::ErrorKind::BrokenPipe
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{label}: {error}"));
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|error| format!("{label}: {error}"))?;

    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(failure(label, &output))
    }
}

/// The lock that each spawn of Orda holds, so that no child inherits the pipe of another child that starts at the same
/// time, and keeps it open.
static SPAWN: Mutex<()> = Mutex::new(());

/// Starts `command` with the stdio that the caller set, and holds the spawn lock only while the child starts. A panic
/// in another spawn does not stop this one.
pub fn spawn(command: &mut Command) -> io::Result<Child> {
    let _guard = SPAWN.lock().unwrap_or_else(PoisonError::into_inner);

    command.spawn()
}

/// Runs `program`, the command `name` of `env`, with `args`, as `run` does with the label `<name> <args>`, and gives its
/// stdout.
pub fn run_program(
    env: &Env,
    program: &Program,
    name: &str,
    args: &[&str],
) -> Result<Vec<u8>, String> {
    let mut command = env.command(&program.name);
    command.args(&program.args).args(args);

    run(command, &format!("{name} {}", args.join(" ")))
}

/// The error line of `output` of a command that failed: its stderr lines joined with a space, else `<command> exited
/// with <code>`.
fn failure(command: &str, output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();

    if !lines.is_empty() {
        lines.join(" ")
    } else if let Some(code) = output.status.code() {
        format!("{command} exited with {code}")
    } else {
        format!("{command} ended with {}", output.status)
    }
}

/// The number of the next unique name of this process.
static UNIQUE: AtomicU64 = AtomicU64::new(0);

/// A name that no other name of this process or of another process has: `orda-<pid>-<nanoseconds>-<counter>`, such as
/// a request ID or the name of a temporary folder.
pub fn unique() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let counter = UNIQUE.fetch_add(1, Ordering::Relaxed);

    format!("orda-{}-{nanos}-{counter}", std::process::id())
}

/// The variable `name`, when it is set and not empty.
fn var(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}
