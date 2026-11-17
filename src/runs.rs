//! The runs of home and the library: one read of `workflows list`, and the thread that reads the runs, so that a read
//! blocks no key and no draw. Orda runs no Git command for a run: the list tells which runs ended swept. Also the read
//! of the map of a run from one `workflows show`, and of a log of a run from one `workflows log`, each on a thread of
//! its own, and the resume of a run from its map with `workflows resume`, which the queue sends: a resume that succeeds
//! asks the reader to read the runs again.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::day;
use crate::env::Env;
use crate::host::Todo;
use crate::model::agent::{Leaf, Note, Noted};
use crate::model::log::LogRead;
use crate::model::map::{self, Child, Phase, Session, Source, Took, Tree};
use crate::model::{self, Ended, Mark, Project, Run, Runs};
use crate::workflows::{
    self, Call, Conversations, Entry, Kind, Listed, ListedRun, SUMMARIZER, Time,
};

/// The time from the end of a read to the start of the next one.
const PERIOD: Duration = Duration::from_secs(5);

/// The runs of `project`: home, with what needs you first, then the newest run first, and the runs that ended, the
/// newest first.
pub fn read(env: &Env, project: &Project) -> Result<Runs, workflows::Error> {
    let listed: Vec<ListedRun> = workflows::list(env, project)?
        .into_iter()
        .filter_map(|run| match run {
            Listed::Run(run) => Some(*run),
            Listed::Unstarted(_) => None,
        })
        .collect();

    let mut runs = Runs::default();

    for run in listed {
        let started = run.started_at.and_then(Time::epoch_millis);

        if run.status.ended() {
            runs.ended.push(Ended {
                id: run.run_id.clone(),
                when: started.map(|at| day::month_day_time(at, env.zone)),
                workflow: run.workflow.clone(),
                title: run.title.clone(),
                status: run.status.clone(),
                folder: run
                    .repository
                    .as_deref()
                    .and_then(Path::file_name)
                    .map(|name| name.to_string_lossy().into_owned()),
                serves: run.serves.clone(),
            });
        }

        runs.home.extend(line(run, started));
    }

    runs.home.sort_by(|a, b| {
        needs_you(b)
            .cmp(&needs_you(a))
            .then_with(|| b.id.cmp(&a.id))
    });
    runs.ended.sort_by(|a, b| b.id.cmp(&a.id));

    Ok(runs)
}

fn needs_you(run: &Run) -> bool {
    run.status.mark() == Mark::NeedsYou
}

/// The line of home of `run` with its start `started`, or nothing when it is not on home.
fn line(run: ListedRun, started: Option<u64>) -> Option<Run> {
    let unswept = run.repository.is_some() && run.swept.is_none();
    let place = model::place(&run.status, run.question.as_deref(), &run.steps, unswept)?;

    Some(Run {
        id: run.run_id,
        workflow: run.workflow,
        title: run.title,
        status: run.status,
        place,
        started,
        serves: run.serves,
        branch: run.branch,
    })
}

/// A read of the runs of the project `project`: its runs, or the error line of the read.
#[derive(Debug)]
pub struct Read {
    pub project: String,
    pub runs: Result<Runs, String>,
}

/// What the app asks of the thread that reads the runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Read this project, and read it again on the timer.
    Project(Project),
    /// Read the project again.
    Again,
    /// Turn the timer on or off. It reads nothing at once.
    Timed(bool),
}

/// The thread that reads the runs: at its start, at a request, and `PERIOD` after the end of each read while its timer is
/// on. It ends when the last clone of its `Reader` drops.
#[derive(Clone, Debug)]
pub struct Reader {
    asks: Sender<Ask>,
}

impl Reader {
    /// Starts the thread with a read of `project`, with the timer on. It sends its reads to `reads`.
    pub fn start<M: From<Read> + Send + 'static>(
        env: Env,
        project: Project,
        reads: Sender<M>,
    ) -> Reader {
        let (asks, asked) = mpsc::channel();
        thread::spawn(move || serve(&env, project, &asked, &reads));

        Reader { asks }
    }

    /// Asks `ask` of the thread. The asks that wait during a read count once, after it.
    pub fn ask(&self, ask: Ask) {
        // The send fails only after a panic of the thread, and then no read comes.
        let _ = self.asks.send(ask);
    }
}

fn serve<M: From<Read>>(env: &Env, mut project: Project, asks: &Receiver<Ask>, reads: &Sender<M>) {
    let mut timed = true;

    loop {
        let runs = read(env, &project).map_err(|error| error.to_string());
        let read = Read {
            project: project.name.clone(),
            runs,
        };

        if reads.send(M::from(read)).is_err() {
            return;
        }

        let mut deadline = Instant::now() + PERIOD;

        let first = loop {
            let ask = if timed {
                match asks.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(ask) => ask,
                    Err(RecvTimeoutError::Timeout) => break None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match asks.recv() {
                    Ok(ask) => ask,
                    Err(_) => return,
                }
            };

            match ask {
                Ask::Timed(on) => {
                    if on && !timed {
                        deadline = Instant::now() + PERIOD;
                    }
                    timed = on;
                }
                ask => break Some(ask),
            }
        };

        for ask in first.into_iter().chain(asks.try_iter()) {
            match ask {
                Ask::Project(asked) => {
                    project = asked;
                    timed = true;
                }
                Ask::Again => {}
                Ask::Timed(on) => timed = on,
            }
        }
    }
}

/// The levels of the run `id` of `project` at the time `now`, from `workflows show <run> --json`.
pub fn tree(env: &Env, project: &Project, id: &str, now: Time) -> Result<Tree, workflows::Error> {
    let detail = workflows::detail(env, project, id)?;

    let mut items = HashMap::from([(detail.run_id.clone(), doing(&detail.todos, &detail.calls))]);
    child_items(&detail.calls, &mut items);

    let source = Source {
        id: detail.run_id,
        workflow: detail.workflow,
        status: detail.status,
        steps: detail.steps,
        step_names: detail.step_names,
        runs: detail
            .calls
            .iter()
            .filter(|call| matches!(call.kind, Kind::Run { .. }))
            .count(),
        phases: phases(&detail.agents, &detail.calls, now),
        items,
        report: detail.report,
        error: detail.error,
    };

    Ok(map::tree(&source))
}

/// The texts of the todos of `todos` that the `todo` calls of `calls` set to `doing` (`set <id> doing`), in call order.
fn doing(todos: &[Todo], calls: &[Call]) -> Vec<String> {
    calls
        .iter()
        .filter(|call| call.kind == Kind::Todo)
        .filter_map(|call| {
            let id: u64 = call
                .label
                .strip_prefix("set ")?
                .strip_suffix(" doing")?
                .parse()
                .ok()?;
            todos
                .iter()
                .find(|todo| todo.id == id)
                .map(|todo| todo.text.clone())
        })
        .collect()
}

/// Adds the items of the child run of each `run` call of `calls` that has one, and of their child runs, by child run
/// ID: the last word of the label.
fn child_items(calls: &[Call], items: &mut HashMap<String, Vec<String>>) {
    for call in calls {
        let Kind::Run { child: Some(child) } = &call.kind else {
            continue;
        };
        if let Some(run) = call.label.rsplit(' ').next() {
            items.insert(run.to_owned(), doing(&child.todos, &child.calls));
        }
        child_items(&child.calls, items);
    }
}

/// The time from `start` to `end`, when `end` is not before `start`.
fn took(start: Time, end: Time) -> Option<Took> {
    u64::try_from(end.0 - start.0).ok().map(Took)
}

/// The phases of the tree of the agents `entries`, each with its child run and its sessions, with the roles, the prompts
/// and the answers of `calls`. The child run is the `run` line at its depth that comes after it, before any other line
/// at that depth or less. The sessions are the agent lines after it, before a line at a lower depth or a phase line at
/// its depth, except those of summarizers. A conversation with no `session` call has the role `conversation <id>`. The
/// time of a phase runs from the first start of the agent lines of its span to `now`, and so does the time of an agent
/// at work.
fn phases(entries: &[Entry], calls: &[Call], now: Time) -> Vec<Phase> {
    let conversations = workflows::conversations(calls);

    entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let Entry::Phase { depth, text } = entry else {
                return None;
            };
            let after = &entries[index + 1..];
            let next = after.iter().find(|entry| depth_of(entry) <= *depth);
            let child = match next {
                Some(Entry::Run {
                    depth: run_depth,
                    text,
                    ..
                }) if run_depth == depth => child(text),
                _ => None,
            };

            let span: Vec<&Entry> = after
                .iter()
                .take_while(|entry| match entry {
                    Entry::Phase { depth: next, .. } => next > depth,
                    entry => depth_of(entry) >= *depth,
                })
                .collect();
            let start = span
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Agent { started_at, .. } => Some(*started_at),
                    Entry::Phase { .. } | Entry::Run { .. } => None,
                })
                .min();

            Some(Phase {
                text: text.clone(),
                child,
                sessions: span
                    .into_iter()
                    .filter_map(|entry| session(entry, &conversations, now))
                    .collect(),
                elapsed: start.and_then(|start| took(start, now)),
            })
        })
        .collect()
}

/// The session of the agent line `entry`, with the role, the prompt and the answer of its conversation in
/// `conversations`, and its time: to its end, or to `now` while it is at work. A line that is not an agent and a summarizer
/// give none.
fn session(entry: &Entry, conversations: &Conversations, now: Time) -> Option<Session> {
    let Entry::Agent {
        mark,
        model,
        conversation,
        started_at,
        ended_at,
        ..
    } = entry
    else {
        return None;
    };
    let id = conversation.to_string();
    let role = conversations
        .role(&id)
        .map_or_else(|| format!("conversation {id}"), str::to_owned);

    if role == SUMMARIZER {
        return None;
    }

    Some(Session {
        mark: *mark,
        took: ended_at
            .or((*mark == Mark::AtWork).then_some(now))
            .and_then(|end| took(*started_at, end)),
        leaf: Leaf {
            answer: conversations.answer(&id).cloned(),
            prompt: conversations.prompt(&id).map(str::to_owned),
            conversation: id,
            role,
            model: model
                .as_ref()
                .map(|model| model.model.clone())
                .unwrap_or_default(),
        },
    })
}

fn depth_of(entry: &Entry) -> usize {
    match entry {
        Entry::Phase { depth, .. } | Entry::Run { depth, .. } | Entry::Agent { depth, .. } => {
            *depth
        }
    }
}

/// The child run of the text `run <workflow> <child run-id>`.
fn child(text: &str) -> Option<Child> {
    let mut words = text.split(' ');
    let (Some("run"), Some(workflow), Some(run), None) =
        (words.next(), words.next(), words.next(), words.next())
    else {
        return None;
    };

    Some(Child {
        workflow: workflow.to_owned(),
        run: run.to_owned(),
    })
}

/// A read of the map of the run `id` of the project `project`: its levels, or the error line of the read.
#[derive(Debug)]
pub struct Opened {
    pub project: String,
    pub id: String,
    pub tree: Result<Tree, String>,
}

/// Reads the map of the run `id` of `project` on a thread of its own, and sends the read to `sender`.
pub fn open<M: From<Opened> + Send + 'static>(
    env: Env,
    project: Project,
    id: String,
    sender: Sender<M>,
) {
    thread::spawn(move || {
        let tree = tree(&env, &project, &id, Time::now()).map_err(|error| error.to_string());
        // The send fails only when the app ended, and then no one waits for the read.
        let _ = sender.send(M::from(Opened {
            project: project.name,
            id,
            tree,
        }));
    });
}

/// A read of a log of a run of the project `project`: its lines, or the error line of the read.
#[derive(Debug)]
pub struct Logged {
    pub project: String,
    pub read: LogRead,
    pub lines: Result<Vec<String>, String>,
}

/// Reads the log of `read` of `project` on a thread of its own, and sends the read to `sender`.
pub fn log<M: From<Logged> + Send + 'static>(
    env: Env,
    project: Project,
    read: LogRead,
    sender: Sender<M>,
) {
    thread::spawn(move || {
        let lines = workflows::log(&env, &project, &read.run, &read.name)
            .map_err(|error| error.to_string());
        // The send fails only when the app ended, and then no one waits for the read.
        let _ = sender.send(M::from(Logged {
            project: project.name,
            read,
            lines,
        }));
    });
}

/// Resumes the run `id` of `project` in the background, and waits for the end of `workflows resume`. When the resume
/// succeeds, it asks `reader` to read the runs again. When it fails, it sends the error to `sender`.
pub fn resume<M: From<Noted>>(
    env: &Env,
    project: Project,
    id: &str,
    reader: &Reader,
    sender: &Sender<M>,
) {
    let started = workflows::resume(env, &project, id, None);
    background(started, project, reader, sender);
}

/// Lands the run `id` of `project` in the background, and waits for the end of `workflows land`. When the land
/// starts, it asks `reader` to read the runs again. When it fails, it sends the error to `sender`.
pub fn land<M: From<Noted>>(
    env: &Env,
    project: Project,
    id: &str,
    reader: &Reader,
    sender: &Sender<M>,
) {
    let started = workflows::land(env, &project, id);
    background(started, project, reader, sender);
}

/// Asks `reader` to read the runs again when the run of `project` `started` in the background, else sends the error
/// to `sender`.
fn background<M: From<Noted>>(
    started: Result<(), workflows::Error>,
    project: Project,
    reader: &Reader,
    sender: &Sender<M>,
) {
    match started {
        Ok(()) => reader.ask(Ask::Again),
        Err(error) => {
            // The send fails only when the app ended, and then no one waits for the failure.
            let _ = sender.send(M::from(Noted {
                project: project.name,
                note: Note::Failed(error.to_string()),
            }));
        }
    }
}
