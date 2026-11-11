//! The process environment, read once. Tests build an `Env` with temporary directories.

use std::ffi::OsStr;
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
    /// `HARNESS_PROJECT`.
    pub harness_project: Option<String>,
    /// The current directory.
    pub cwd: PathBuf,
}

impl Env {
    /// The environment of this process.
    pub fn read() -> io::Result<Env> {
        let home = std::env::home_dir()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home directory"))?;

        Ok(Env {
            home,
            config_home: std::env::var_os("XDG_CONFIG_HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from),
            harness_project: std::env::var_os("HARNESS_PROJECT")
                .filter(|value| !value.is_empty())
                .map(|value| value.to_string_lossy().into_owned()),
            cwd: std::env::current_dir()?,
        })
    }

    /// A child process that sees the `HOME` and `XDG_CONFIG_HOME` of this environment.
    pub fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        command.env("HOME", &self.home);

        match &self.config_home {
            Some(dir) => command.env("XDG_CONFIG_HOME", dir),
            None => command.env_remove("XDG_CONFIG_HOME"),
        };

        command
    }
}
