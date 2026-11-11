//! The process environment, read once. Tests build an `Env` with temporary directories.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::PathBuf;
use std::process::Command;

/// The environment that Orda uses. An empty variable counts as unset.
#[derive(Clone, Debug)]
pub struct Env {
    /// The home directory, also the directory of the project `main`.
    pub home: PathBuf,
    /// `XDG_CONFIG_HOME`.
    pub config_home: Option<PathBuf>,
    /// `XDG_STATE_HOME`.
    pub state_home: Option<PathBuf>,
    /// `HARNESS_PROJECT`.
    pub harness_project: Option<String>,
    /// The current directory.
    pub cwd: PathBuf,
    /// The `workflows` command: `ORDA_WORKFLOWS`, else `workflows` on `PATH`.
    pub workflows: Program,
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
        let mut words = line
            .unwrap_or_default()
            .split(' ')
            .filter(|word| !word.is_empty())
            .map(String::from);

        match words.next() {
            Some(name) => Program {
                name,
                args: words.collect(),
            },
            None => Program {
                name: default.to_owned(),
                args: Vec::new(),
            },
        }
    }
}

impl Env {
    /// The environment of this process.
    pub fn read() -> io::Result<Env> {
        let home = std::env::home_dir()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home directory"))?;

        let [harness_project, workflows] = ["HARNESS_PROJECT", "ORDA_WORKFLOWS"]
            .map(|name| var(name).map(|value| value.to_string_lossy().into_owned()));

        Ok(Env {
            home,
            config_home: var("XDG_CONFIG_HOME").map(PathBuf::from),
            state_home: var("XDG_STATE_HOME").map(PathBuf::from),
            harness_project,
            cwd: std::env::current_dir()?,
            workflows: Program::parse(workflows.as_deref(), "workflows"),
        })
    }

    /// The state directory: `XDG_STATE_HOME`, default `~/.local/state`.
    pub fn state(&self) -> PathBuf {
        self.state_home
            .clone()
            .unwrap_or_else(|| self.home.join(".local").join("state"))
    }

    /// A child process that sees the `HOME`, `XDG_CONFIG_HOME` and `XDG_STATE_HOME` of this environment.
    pub fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        command.env("HOME", &self.home);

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

/// The variable `name`, when it is set and not empty.
fn var(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}
