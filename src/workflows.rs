//! The `workflows` command as a child process, its JSON parsed with serde into typed structs at the boundary.

use std::fmt;
use std::path::PathBuf;
use std::process::Stdio;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::env::Env;
use crate::model::{Project, Status};

/// A run of `workflows list --json`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub run_id: String,
    pub workflow: String,
    pub title: String,
    pub status: Status,
    /// The Git repository of the worktree of the run, if it has one.
    pub repository: Option<PathBuf>,
}

/// A run of `workflows show <run> --json`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Shown {
    pub status: Status,
    /// The report lines of a run that finished or waits. Other runs have none.
    #[serde(default)]
    pub report: Vec<String>,
    /// The step and log lines of the progress of the run.
    pub steps: Vec<String>,
}

/// The error of a `workflows` command, on one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// The root runs of `project`, the newest first.
pub fn list(env: &Env, project: &Project) -> Result<Vec<Listed>, Error> {
    run(env, project, &["list", "--json"])
}

/// The run `id`.
pub fn show(env: &Env, project: &Project, id: &str) -> Result<Shown, Error> {
    run(env, project, &["show", id, "--json"])
}

/// The JSON output of `workflows <args>` in the directory of `project`, with `HARNESS_PROJECT=<project>`. A command
/// that fails gives its stderr lines joined with a space, else `workflows <args> exited with <code>`.
fn run<T: DeserializeOwned>(env: &Env, project: &Project, args: &[&str]) -> Result<T, Error> {
    let command = format!("workflows {}", args.join(" "));

    let output = env
        .command(&env.workflows.name)
        .args(&env.workflows.args)
        .args(args)
        .current_dir(&project.dir)
        .env("HARNESS_PROJECT", &project.name)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| Error(format!("{command}: {error}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let lines: Vec<&str> = stderr
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();

        return Err(Error(if !lines.is_empty() {
            lines.join(" ")
        } else if let Some(code) = output.status.code() {
            format!("{command} exited with {code}")
        } else {
            format!("{command} ended with {}", output.status)
        }));
    }

    serde_json::from_slice(&output.stdout).map_err(|error| Error(format!("{command}: {error}")))
}
