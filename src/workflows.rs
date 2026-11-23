//! The `workflows` command as a child process, its JSON parsed with serde into typed structs at the boundary.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::env::{self, Env};
use crate::host::Todo;
use crate::model::agent::Answer;
use crate::model::preview::Script;
use crate::model::{HarnessHost, Label, Mark, State, Status};

/// A run of `workflows list --json`: a run with a task, or a run directory whose run has no task.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Listed {
    Run(Box<ListedRun>),
    Unstarted(Unstarted),
}

/// A run with a task of `workflows list --json`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedRun {
    pub run_id: String,
    pub workflow: String,
    pub title: String,
    #[serde(flatten)]
    pub status: Status,
    /// The question of a waiting run.
    #[serde(default)]
    pub question: Option<String>,
    #[serde(default)]
    pub started_at: Option<Time>,
    /// The labels of the run, which its start gave with `--serves`. A run of an earlier workflows has none.
    #[serde(default)]
    pub labels: Vec<Label>,
    /// How `workflows sweep` ended the worktree of the run, once it did.
    #[serde(default)]
    pub swept: Option<Swept>,
    /// The Git repository of the worktree of the run, if it has one.
    pub repository: Option<PathBuf>,
    /// The branch of the run, from its result or its worktree, if it has one.
    #[serde(default)]
    pub branch: Option<String>,
    /// The step and log lines of the progress of the run.
    pub steps: Vec<String>,
}

/// A run directory whose run has no task: `{runId, state: "unstarted", repository: null}`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Unstarted {
    pub run_id: String,
    pub state: UnstartedState,
    pub repository: Option<PathBuf>,
}

/// The state `unstarted`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnstartedState {
    Unstarted,
}

/// How `workflows sweep` ended the worktree of a run: its branch landed on main, or it was dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Swept {
    Landed,
    Dropped,
}

/// The agent of a run, in `workflows show <run> --json`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RunAgent {
    pub conversation: u64,
}

/// A run of `workflows show <run> --json`, with its todos, its calls and its agents, for its map.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub run_id: String,
    pub workflow: String,
    pub title: String,
    #[serde(flatten)]
    pub status: Status,
    /// The todos of the run, in ID order.
    pub todos: Vec<Todo>,
    /// The step and log lines of the progress of the run.
    pub steps: Vec<String>,
    /// The name that `workflows log` takes for each line of `steps`: `s<n>` for a step of the run, `<child>/s<n>` for a
    /// step of a child run, and none for a log line. It pairs with `steps`, or is empty: `detail()` drops names that do
    /// not pair with `steps`, and an older workflows gives none.
    #[serde(default)]
    pub step_names: Vec<Option<String>>,
    pub calls: Vec<Call>,
    /// The lines of the tree of the agents, in order.
    pub agents: Vec<Entry>,
    /// The agent that `workflows attach` opens, when the run has one.
    #[serde(default)]
    pub agent: Option<RunAgent>,
    /// The lines of the report of a run that ended, when it has one.
    #[serde(default)]
    pub report: Vec<String>,
    /// The error of a run that failed.
    #[serde(default)]
    pub error: Option<String>,
}

/// A call of a run.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Call {
    /// For `run`, the workflow and the child run ID. For `todo`, such as `set <id> doing`.
    pub label: String,
    /// The end of a call that ended.
    #[serde(default)]
    pub end: Option<CallEnd>,
    #[serde(flatten)]
    pub kind: Kind,
}

/// The kind of a call, with the fields of that kind that Orda reads. An unknown kind fails the parse.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Kind {
    /// A session, with the conversation that it opened and the model that it used.
    Session {
        args: SessionArgs,
        #[serde(default)]
        conversation: Option<u64>,
        #[serde(default)]
        model: Option<SessionModel>,
    },
    Ask {
        args: AskArgs,
    },
    Sh,
    Ok,
    /// A run of a child workflow, with its child run once it started.
    Run {
        #[serde(default)]
        child: Option<ChildRun>,
    },
    Input,
    PastRuns,
    Todo,
}

/// The arguments of a `session` that Orda reads: its role.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SessionArgs {
    pub profile: String,
}

/// The arguments of an `ask` that Orda reads: the conversation of its session and its prompt.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AskArgs {
    pub conversation: u64,
    pub prompt: String,
}

/// The model that a session used.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SessionModel {
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub thinking: Option<String>,
}

/// The child run of a `run` call: its todos and its calls.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ChildRun {
    pub todos: Vec<Todo>,
    pub calls: Vec<Call>,
}

/// The end of a call: `done` with its result, `failed` with its error, or `cancelled`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum CallEnd {
    Done { at: Time, result: Value },
    Failed { at: Time, error: String },
    Cancelled { at: Time },
}

impl Call {
    /// The answer of an `ask`: the result of its `done` end when it is a string, else the string `text` of that result,
    /// else that result as JSON.
    pub fn answer(&self) -> Option<Answer> {
        let Some(CallEnd::Done { result, .. }) = &self.end else {
            return None;
        };

        match result {
            Value::String(text) => Some(Answer::Text(text.clone())),
            result => Some(match result.get("text") {
                Some(Value::String(text)) => Answer::Text(text.clone()),
                _ => Answer::Json(result.clone()),
            }),
        }
    }

    /// The calls of the child run of a `run` call, none for another call.
    fn children(&self) -> &[Call] {
        match &self.kind {
            Kind::Run { child: Some(child) } => &child.calls,
            _ => &[],
        }
    }
}

/// The role of a summarizer, which compresses the notes of the run memory: its sessions are no session of a step.
pub const SUMMARIZER: &str = "summarizer";

/// The role, the last prompt and the last answer of each conversation of some calls, by conversation ID.
#[derive(Debug, Default)]
pub struct Conversations {
    roles: HashMap<String, String>,
    prompts: HashMap<String, String>,
    answers: HashMap<String, Answer>,
}

impl Conversations {
    /// The role of the `session` of the conversation `id`.
    pub fn role(&self, id: &str) -> Option<&str> {
        self.roles.get(id).map(String::as_str)
    }

    /// The prompt of the last `ask` of the conversation `id` that has one.
    pub fn prompt(&self, id: &str) -> Option<&str> {
        self.prompts.get(id).map(String::as_str)
    }

    /// The answer of the last `ask` of the conversation `id` that has one.
    pub fn answer(&self, id: &str) -> Option<&Answer> {
        self.answers.get(id)
    }

    fn add(&mut self, calls: &[Call]) {
        for call in calls {
            match &call.kind {
                Kind::Session {
                    args,
                    conversation: Some(id),
                    ..
                } => {
                    self.roles.insert(id.to_string(), args.profile.clone());
                }
                Kind::Ask { args } => {
                    let id = args.conversation.to_string();
                    self.prompts.insert(id.clone(), args.prompt.clone());
                    if let Some(answer) = call.answer() {
                        self.answers.insert(id, answer);
                    }
                }
                _ => {}
            }
            self.add(call.children());
        }
    }
}

/// The conversations of `calls` and of the calls under them, in the order of the calls.
pub fn conversations(calls: &[Call]) -> Conversations {
    let mut conversations = Conversations::default();
    conversations.add(calls);
    conversations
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
        #[serde(default)]
        model: Option<SessionModel>,
        asks: u64,
        conversation: u64,
        started_at: Time,
        ended_at: Option<Time>,
        facts: String,
    },
}

/// A time that workflows gives, in whole seconds from 1970-01-01 UTC, from an ISO time with `Z`. The fraction is
/// dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub struct Time(pub i64);

impl Time {
    /// The time of the clock of the machine.
    pub fn now() -> Time {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());

        Time(i64::try_from(seconds).unwrap_or(i64::MAX))
    }

    /// The time in milliseconds from 1970-01-01 UTC, none before 1970.
    pub fn epoch_millis(self) -> Option<u64> {
        u64::try_from(self.0).ok().map(|seconds| seconds * 1000)
    }
}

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

/// The root runs of `host`, the newest first.
pub fn list(env: &Env, host: &HarnessHost) -> Result<Vec<Listed>, Error> {
    run(env, host, &["list", "--json"])
}

/// The run `id`, with its todos, its calls and its agents.
pub fn detail(env: &Env, host: &HarnessHost, id: &str) -> Result<Detail, Error> {
    let mut detail: Detail = run(env, host, &["show", id, "--json"])?;

    if detail.step_names.len() != detail.steps.len() {
        detail.step_names.clear();
    }

    Ok(detail)
}

/// The lines of `workflows log <id> <name>`: the log of a step (`s<n>` or `<child>/s<n>`) or of a call of the run `id`,
/// as plain text.
pub fn log(env: &Env, host: &HarnessHost, id: &str, name: &str) -> Result<Vec<String>, Error> {
    let stdout = output(env, host, &host.dir, &["log", id, name])?;

    Ok(String::from_utf8_lossy(&stdout)
        .lines()
        .map(str::to_owned)
        .collect())
}

/// Resumes the run `id` in the background, with the answer `answer` when it waits. Its output, plain text, is not read.
pub fn resume(env: &Env, host: &HarnessHost, id: &str, answer: Option<&str>) -> Result<(), Error> {
    let answer = answer.map(|answer| format!("--answer={answer}"));
    let mut args = vec!["resume", id];
    args.extend(answer.as_deref());
    args.push("--background");

    output(env, host, &host.dir, &args).map(|_| ())
}

/// Lands the branch of the run `id` on `main` in the background, with `workflows land <id> --background`. Its output,
/// plain text, is not read.
pub fn land(env: &Env, host: &HarnessHost, id: &str) -> Result<(), Error> {
    output(env, host, &host.dir, &["land", id, "--background"]).map(|_| ())
}

/// The entries of `workflows outline --json` in `dir`, one for each script, in its order.
pub fn outline(env: &Env, host: &HarnessHost, dir: &Path) -> Result<Vec<Script>, Error> {
    let args = ["outline", "--json"];

    parse(&args, &output(env, host, dir, &args)?)
}

/// The entry of `workflow` in `dir`, from `workflows outline <workflow> --json`.
pub fn outline_of(
    env: &Env,
    host: &HarnessHost,
    dir: &Path,
    workflow: &str,
) -> Result<Script, Error> {
    let args = ["outline", workflow, "--json"];

    parse(&args, &output(env, host, dir, &args)?)
}

/// The outcome line of a start: the run ID and the state of the run.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub run_id: String,
    #[serde(flatten)]
    pub state: Started,
}

/// The state of a run that a start gives, with the fields of that state, tagged on `state`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Started {
    Done,
    Waiting,
    Failed { error: String },
    Orphaned { error: String },
    Aborted,
    Running { follow: Follow },
}

impl Started {
    /// The state of the run.
    fn state(&self) -> State {
        match self {
            Started::Done => State::Done,
            Started::Waiting => State::Waiting,
            Started::Failed { .. } => State::Failed,
            Started::Orphaned { .. } => State::Orphaned,
            Started::Aborted => State::Aborted,
            Started::Running { .. } => State::Running,
        }
    }
}

/// What the start command did with a run that runs: it `started` it in the background, `detached` from it, or lost its
/// host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Follow {
    Started,
    Detached,
    HostStopped,
}

impl Outcome {
    /// The run ID of a run that started in the background, else the error of the outcome, or `The run <id> is
    /// <state>`.
    pub fn started(self) -> Result<String, String> {
        match self.state {
            Started::Running {
                follow: Follow::Started,
            } => Ok(self.run_id),
            Started::Failed { error } | Started::Orphaned { error } => Err(error),
            ref other => Err(format!(
                "The run {} is {}",
                self.run_id,
                other.state().as_str()
            )),
        }
    }
}

/// Starts `workflows <args>` in `dir`, such as `ship --background --json`, with the work item `item` on its stdin, and
/// gives its outcome: the JSON of the last line of its output.
pub fn start(
    env: &Env,
    host: &HarnessHost,
    dir: &Path,
    args: &[String],
    item: &str,
) -> Result<Outcome, Error> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (command, label) = command(env, host, dir, &args);
    let stdout = env::run_with(command, &label, item).map_err(Error)?;
    let text = String::from_utf8_lossy(&stdout);
    let last = text
        .lines()
        .rfind(|line| !line.trim().is_empty())
        .unwrap_or_default();

    parse(&args, last.as_bytes())
}

/// The JSON output of `workflows <args>`, as `output` gives it.
fn run<T: DeserializeOwned>(env: &Env, host: &HarnessHost, args: &[&str]) -> Result<T, Error> {
    parse(args, &output(env, host, &host.dir, args)?)
}

/// The JSON `stdout` of `workflows <args>`.
fn parse<T: DeserializeOwned>(args: &[&str], stdout: &[u8]) -> Result<T, Error> {
    serde_json::from_slice(stdout)
        .map_err(|error| Error(format!("workflows {}: {error}", args.join(" "))))
}

/// The output of `workflows <args>` in `dir`, with `HARNESS_HOST=<host>` and no input. A command that fails gives its
/// stderr lines joined with a space, else `workflows <args> exited with <code>`.
fn output(env: &Env, host: &HarnessHost, dir: &Path, args: &[&str]) -> Result<Vec<u8>, Error> {
    let (command, label) = command(env, host, dir, args);

    env::run(command, &label).map_err(Error)
}

/// The command `workflows <args>` in `dir`, with `HARNESS_HOST=<host>`, and its label `workflows <args>`.
fn command(env: &Env, host: &HarnessHost, dir: &Path, args: &[&str]) -> (Command, String) {
    let mut command = env.command(&env.workflows.name);
    command
        .args(&env.workflows.args)
        .args(args)
        .current_dir(dir)
        .env("HARNESS_HOST", &host.name);

    (command, format!("workflows {}", args.join(" ")))
}
