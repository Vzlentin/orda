//! The `workflows` command as a child process, its JSON parsed with serde into typed structs at the boundary.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::env::{self, Env};
use crate::host::Todo;
use crate::model::agent::Answer;
use crate::model::preview::{Outline, Text, Usage};
use crate::model::{Mark, Project, Serves, State, Status};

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
    /// The branch of the worktree of the run, if it has one.
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub started_at: Option<Time>,
    /// What the run builds, when its start named it.
    #[serde(default)]
    pub serves: Option<Serves>,
    /// The Git repository of the worktree of the run, if it has one.
    pub repository: Option<PathBuf>,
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

/// A run of `workflows show <run> --json`, for its state and its steps.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Shown {
    #[serde(flatten)]
    pub status: Status,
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
    #[serde(flatten)]
    pub status: Status,
    /// The todos of the run, in ID order.
    pub todos: Vec<Todo>,
    /// The step and log lines of the progress of the run.
    pub steps: Vec<String>,
    pub calls: Vec<Call>,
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

/// The agents of a run, from `workflows show <run> --agents --json`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agents {
    pub run_id: String,
    pub workflow: String,
    pub title: String,
    #[serde(flatten)]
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

    output(
        env,
        project,
        &project.dir,
        &["resume", id, &answer, "--background"],
    )
    .map(|_| ())
}

/// The workflows of `workflows outline --json` in `dir`, with the steps of each one.
pub fn outline(env: &Env, project: &Project, dir: &Path) -> Result<Vec<Outline>, Error> {
    let args = ["outline", "--json"];

    parse(&args, &output(env, project, dir, &args)?)
}

/// The outline of `workflow` in `dir`, from `workflows outline <workflow> --json`.
pub fn outline_of(
    env: &Env,
    project: &Project,
    dir: &Path,
    workflow: &str,
) -> Result<Outline, Error> {
    let args = ["outline", workflow, "--json"];

    parse(&args, &output(env, project, dir, &args)?)
}

/// The usage of `workflow` in `dir`, from the line `usage: …` of `workflows <workflow> --help`, as workflows gives no
/// JSON of the arguments of a workflow.
pub fn usage(env: &Env, project: &Project, dir: &Path, workflow: &str) -> Result<Usage, Error> {
    let args = [workflow, "--help"];
    let stdout = output(env, project, dir, &args)?;
    let text = String::from_utf8_lossy(&stdout);

    text.lines()
        .find_map(|line| line.strip_prefix("usage: "))
        .map(read_usage)
        .ok_or_else(|| Error(format!("workflows {}: no usage line", args.join(" "))))
}

/// The usage of the usage line `line`: whether it has `--repo`, and its text argument. A positional text argument, such
/// as `[<item.md> | <text>]`, wins over a text option, such as `[--item <item.md | text>]`.
fn read_usage(line: &str) -> Usage {
    let mut usage = Usage::default();

    for part in parts(line) {
        if let Some(option) = part.strip_prefix("--") {
            let (name, value) = option.split_once(' ').unwrap_or((option, ""));

            usage.repo |= name == "repo";
            if value.ends_with("| text>") && usage.text.is_none() {
                usage.text = Some(Text::Option(name.to_owned()));
            }
        } else if part.starts_with('<') && part.ends_with("| <text>") {
            usage.text = Some(Text::Positional);
        }
    }

    usage
}

/// The parts of a usage line: the text in each `[…]`, and each word outside them, with the `<…>` value after an option.
fn parts(line: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = line.trim();

    while !rest.is_empty() {
        let (part, after) = if let Some(inside) = rest.strip_prefix('[') {
            inside.split_once(']').unwrap_or((inside, ""))
        } else if rest.starts_with("--")
            && let Some((option, value)) = rest.split_once(' ')
            && value.starts_with('<')
            && let Some(close) = value.find('>')
        {
            rest.split_at(option.len() + 1 + close + 1)
        } else {
            rest.split_once(' ').unwrap_or((rest, ""))
        };
        parts.push(part);
        rest = after.trim_start();
    }

    parts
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

/// Starts `workflows <args>` in `dir`, such as `ship --background --json <item>`, and gives its outcome: the JSON of the
/// last line of its output.
pub fn start(env: &Env, project: &Project, dir: &Path, args: &[String]) -> Result<Outcome, Error> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let stdout = output(env, project, dir, &args)?;
    let text = String::from_utf8_lossy(&stdout);
    let last = text
        .lines()
        .rfind(|line| !line.trim().is_empty())
        .unwrap_or_default();

    parse(&args, last.as_bytes())
}

/// The JSON output of `workflows <args>`, as `output` gives it.
fn run<T: DeserializeOwned>(env: &Env, project: &Project, args: &[&str]) -> Result<T, Error> {
    parse(args, &output(env, project, &project.dir, args)?)
}

/// The JSON `stdout` of `workflows <args>`.
fn parse<T: DeserializeOwned>(args: &[&str], stdout: &[u8]) -> Result<T, Error> {
    serde_json::from_slice(stdout)
        .map_err(|error| Error(format!("workflows {}: {error}", args.join(" "))))
}

/// The output of `workflows <args>` in `dir`, with `HARNESS_PROJECT=<project>`. A command that
/// fails gives its stderr lines joined with a space, else `workflows <args> exited with <code>`.
fn output(env: &Env, project: &Project, dir: &Path, args: &[&str]) -> Result<Vec<u8>, Error> {
    let command = format!("workflows {}", args.join(" "));

    let output = env
        .command(&env.workflows.name)
        .args(&env.workflows.args)
        .args(args)
        .current_dir(dir)
        .env("HARNESS_PROJECT", &project.name)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| Error(format!("{command}: {error}")))?;

    if !output.status.success() {
        return Err(Error(env::failure(&command, &output)));
    }

    Ok(output.stdout)
}
