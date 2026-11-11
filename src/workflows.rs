//! The `workflows` command as a child process, its JSON parsed with serde into typed structs at the boundary.

use std::fmt;
use std::path::PathBuf;
use std::process::Stdio;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::env::{self, Env};
use crate::host::Todo;
use crate::model::{Mark, Project, Status};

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

/// A run of `workflows show <run> --json`, with its todos and its calls, for its map.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub run_id: String,
    pub workflow: String,
    pub title: String,
    pub status: Status,
    #[serde(default)]
    pub report: Vec<String>,
    /// The todos of the run, in ID order.
    pub todos: Vec<Todo>,
    /// The step and log lines of the progress of the run.
    pub steps: Vec<String>,
    pub calls: Vec<Call>,
}

/// A call of a run.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Call {
    /// What it is, such as `run`, `todo`, `session` or `sh`.
    pub kind: String,
    /// For `run`, the workflow and the child run ID. For `todo`, such as `set <id> doing`.
    pub label: String,
    pub started_at: Time,
    pub ended_at: Option<Time>,
    /// The todos of the child run of a `run` call.
    #[serde(default)]
    pub todos: Vec<Todo>,
    /// The calls of the child run of a `run` call.
    #[serde(default)]
    pub calls: Vec<Call>,
    #[serde(default)]
    pub args: Args,
    /// The conversation ID of a `session` that opened.
    #[serde(default)]
    pub conversation: Option<Id>,
    /// What the call gave, such as the answer of an `ask`.
    #[serde(default)]
    pub result: Option<Value>,
}

impl Call {
    /// The role of a `session`: the profile of its arguments.
    pub fn role(&self) -> Option<&str> {
        self.args.profile.as_deref()
    }

    /// The conversation of a `session` that opened, or of an `ask`.
    pub fn conversation(&self) -> Option<String> {
        self.conversation
            .as_ref()
            .or(self.args.conversation.as_ref())
            .map(Id::text)
    }

    /// The answer of an `ask`: its result when it is a string, else the string `text` of its result, else its result as
    /// compact JSON.
    pub fn answer(&self) -> Option<String> {
        match self.result.as_ref()? {
            Value::String(text) => Some(text.clone()),
            result => Some(match result.get("text") {
                Some(Value::String(text)) => text.clone(),
                _ => result.to_string(),
            }),
        }
    }
}

/// The arguments of a call that Orda uses: the role of a `session`, and the conversation of an `ask`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Args {
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub conversation: Option<Id>,
}

/// A conversation ID, which a call writes as a number or as a string.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Id {
    Number(u64),
    Text(String),
}

impl Id {
    pub fn text(&self) -> String {
        match self {
            Id::Number(number) => number.to_string(),
            Id::Text(text) => text.clone(),
        }
    }
}

/// The agents of a run, from `workflows show <run> --agents --json`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agents {
    pub run_id: String,
    pub workflow: String,
    pub title: String,
    pub status: Status,
    pub ended: bool,
    /// The lines of the tree of the agents, in order.
    pub agents: Vec<Entry>,
}

/// A line of the tree of the agents of a run.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum Entry {
    /// A phase line, with the whole text of its step.
    Phase { depth: usize, text: String },
    /// A child run: `run <workflow> <child run-id>`.
    Run {
        depth: usize,
        mark: Mark,
        text: String,
    },
    /// An agent: a session that opened a conversation.
    Agent {
        depth: usize,
        mark: Mark,
        text: String,
        /// The phase of its call, cut at 80 characters, or none before the first phase.
        phase: Option<String>,
        model: String,
        asks: u64,
        conversation: Option<u64>,
        started_at: Time,
        ended_at: Option<Time>,
        facts: String,
    },
}

/// A time of a call, in whole seconds from 1970-01-01 UTC, from an ISO time with `Z`. The fraction is dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub struct Time(pub i64);

impl TryFrom<String> for Time {
    type Error = String;

    fn try_from(text: String) -> Result<Time, String> {
        time(&text).ok_or_else(|| format!("not an ISO time with Z: {text}"))
    }
}

/// The time `YYYY-MM-DDTHH:MM:SS[.fff]Z`.
fn time(text: &str) -> Option<Time> {
    let (date, clock) = text.strip_suffix('Z')?.split_once('T')?;
    let clock = clock.split_once('.').map_or(clock, |(whole, _)| whole);
    let numbers = |text: &str, separator: char| -> Option<Vec<i64>> {
        text.split(separator)
            .map(|part| {
                (!part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
                    .then(|| part.parse().ok())
                    .flatten()
            })
            .collect()
    };
    let [year, month, day] = numbers(date, '-')?[..] else {
        return None;
    };
    let [hour, minute, second] = numbers(clock, ':')?[..] else {
        return None;
    };

    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    // The days from 1970-01-01 of the civil date, from the algorithm of Howard Hinnant.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;

    Some(Time(days * 86_400 + hour * 3_600 + minute * 60 + second))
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

/// The run `id`, with its todos and its calls.
pub fn detail(env: &Env, project: &Project, id: &str) -> Result<Detail, Error> {
    run(env, project, &["show", id, "--json"])
}

/// The agents of the run `id`.
pub fn agents(env: &Env, project: &Project, id: &str) -> Result<Agents, Error> {
    run(env, project, &["show", id, "--agents", "--json"])
}

/// Resumes the waiting run `id` in the background with the answer `answer`. Its output, plain text, is not read.
pub fn resume(env: &Env, project: &Project, id: &str, answer: &str) -> Result<(), Error> {
    let answer = format!("--answer={answer}");

    output(env, project, &["resume", id, &answer, "--background"]).map(|_| ())
}

/// The JSON output of `workflows <args>`, as `output` gives it.
fn run<T: DeserializeOwned>(env: &Env, project: &Project, args: &[&str]) -> Result<T, Error> {
    let stdout = output(env, project, args)?;

    serde_json::from_slice(&stdout)
        .map_err(|error| Error(format!("workflows {}: {error}", args.join(" "))))
}

/// The output of `workflows <args>` in the directory of `project`, with `HARNESS_PROJECT=<project>`. A command that
/// fails gives its stderr lines joined with a space, else `workflows <args> exited with <code>`.
fn output(env: &Env, project: &Project, args: &[&str]) -> Result<Vec<u8>, Error> {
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
        return Err(Error(env::failure(&command, &output)));
    }

    Ok(output.stdout)
}
