//! An agent in Pi: the look at an agent for its view, and `o`, which opens it in Pi with `harness attach` in an hc
//! terminal beside Orda. Each one runs on a thread of its own, so that no watch and no `hc` call blocks a key or a draw.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;

use crate::env::Env;
use crate::model::agent::{Note, Noted, Pick, Seen, Target};
use crate::model::{Mark, Project};
use crate::workflows::{self, Entry, SUMMARIZER};
use crate::{hc, host};

/// What the host of the project `project` says of the agent `target`, or the error of its watch.
#[derive(Debug)]
pub struct Looked {
    pub project: String,
    pub target: Target,
    pub seen: Result<Seen, String>,
}

/// Watches `target` on the host of `project` once, on a thread of its own, and sends what it says to `sender`, or the
/// error of the watch. It sends nothing when no host listens or the host closed the connection.
pub fn look<M: From<Looked> + Send + 'static>(
    env: Env,
    project: String,
    target: Target,
    sender: Sender<M>,
) {
    thread::spawn(move || {
        let seen = match host::watch(&env, &project, &target) {
            Ok(watched) => Ok(watched.seen()),
            Err(host::Error::Failed(error)) => Err(error),
            Err(host::Error::Absent | host::Error::Closed) => return,
        };
        // The send fails only when the app ended, and then no one waits for the look.
        let _ = sender.send(M::from(Looked {
            project,
            target,
            seen,
        }));
    });
}

/// Opens `pick` in Pi on a thread of its own, and sends the note of the open to `sender`, when it has one.
pub fn launch<M: From<Noted> + Send + 'static>(
    env: Env,
    project: Project,
    pick: Pick,
    sender: Sender<M>,
) {
    thread::spawn(move || {
        let note = match open(&env, &project, &pick) {
            Ok(None) => return,
            Ok(Some(hint)) => Note::Hint(hint),
            Err(error) => Note::Failed(error),
        };
        // The send fails only when the app ended, and then no one waits for the note.
        let _ = sender.send(M::from(Noted {
            project: project.name,
            note,
        }));
    });
}

/// Opens `pick` in Pi. In an hc terminal, it runs `harness attach` in a new background hc terminal, beside Orda, and
/// gives no note. Outside hc, it gives the command that opens it.
fn open(env: &Env, project: &Project, pick: &Pick) -> Result<Option<String>, String> {
    let target = match pick {
        Pick::Agent(target) => target.clone(),
        Pick::Run(id) => agent_of(env, project, id)?,
    };
    let attach = attach(env, &project.name, &target);

    let Some(terminal) = &env.hc_terminal else {
        return Ok(Some(format!("not in hc: run {}", attach.join(" "))));
    };

    let child = host::watch(env, &project.name, &target)
        .ok()
        .map(|watched| watched.child);
    let cwd = child
        .as_ref()
        .map_or_else(|| project.dir.clone(), |child| child.cwd.clone());
    let name = child
        .as_ref()
        .and_then(|child| terminal_name(child.label()));
    let flags = hc::labels(env, terminal)?;

    let mut args: Vec<String> = ["run", "--bg", "--keep", "--no-parent", "--cwd"]
        .map(String::from)
        .into();
    args.push(cwd.display().to_string());

    if let Some(name) = name {
        args.extend(["--name".to_owned(), name]);
    }
    args.extend(flags);
    args.push("--".to_owned());
    args.extend(assignments(env));
    args.extend(attach);

    hc::run(env, &args).map(|_| None)
}

/// The agent of the run `id` that works, else the last one that started, as `workflows attach` picks it. On a run that
/// ended, the agents of the role `summarizer` do not count: the roles come from `workflows show <run> --json`.
fn agent_of(env: &Env, project: &Project, id: &str) -> Result<Target, String> {
    let agents = workflows::agents(env, project, id).map_err(|error| error.to_string())?;
    let conversations = if agents.ended {
        let detail = workflows::detail(env, project, id).map_err(|error| error.to_string())?;
        Some(workflows::conversations(&detail.calls))
    } else {
        None
    };
    let summarizer = |conversation: u64| {
        conversations.as_ref().is_some_and(|conversations| {
            conversations.role(&conversation.to_string()) == Some(SUMMARIZER)
        })
    };
    let sessions: Vec<(Mark, u64, workflows::Time)> = agents
        .agents
        .iter()
        .filter_map(|entry| match entry {
            Entry::Agent {
                mark,
                conversation: Some(conversation),
                started_at,
                ..
            } if !summarizer(*conversation) => Some((*mark, *conversation, *started_at)),
            Entry::Agent { .. } | Entry::Phase { .. } | Entry::Run { .. } => None,
        })
        .collect();

    sessions
        .iter()
        .rfind(|(mark, ..)| *mark == Mark::AtWork)
        .or_else(|| sessions.iter().max_by_key(|(.., started)| *started))
        .map(|(_, conversation, _)| Target::Conversation(conversation.to_string()))
        .ok_or_else(|| format!("The run {id} has no agent"))
}

/// The words of the `harness` command that opens `target` of `project` in Pi.
fn attach(env: &Env, project: &str, target: &Target) -> Vec<String> {
    let mut words = vec![env.harness.name.clone()];
    words.extend(env.harness.args.iter().cloned());
    words.extend(["--project", project, "attach"].map(String::from));

    match target {
        Target::Handle(handle) => words.push(handle.clone()),
        Target::Conversation(id) => words.extend(["--conversation".to_owned(), id.clone()]),
    }

    words
}

/// The words before the command of an hc terminal: hc gives it the environment of the hc server, so the command starts
/// with `env` and the `XDG_STATE_HOME` and `XDG_CONFIG_HOME` of Orda, when they are set.
fn assignments(env: &Env) -> Vec<String> {
    let set: Vec<String> = [
        ("XDG_STATE_HOME", &env.state_home),
        ("XDG_CONFIG_HOME", &env.config_home),
    ]
    .into_iter()
    .filter_map(|(name, dir)| {
        dir.as_ref()
            .map(|dir: &PathBuf| format!("{name}={}", dir.display()))
    })
    .collect();

    if set.is_empty() {
        return set;
    }

    ["env".to_owned()].into_iter().chain(set).collect()
}

/// The hc name of the terminal of an agent with the label `label`, as harness gives it: the label in lowercase, with
/// `-` in place of each character other than `a-z`, `0-9`, `-` and `_`, without the characters before the first letter
/// or digit, and cut to 32 characters. There is no name when nothing is left, or when it has the shape of an hc
/// terminal ID, such as `t7`.
pub fn terminal_name(label: &str) -> Option<String> {
    let name: String = label
        .to_lowercase()
        .chars()
        .map(|char| match char {
            'a'..='z' | '0'..='9' | '_' | '-' => char,
            _ => '-',
        })
        .skip_while(|char| !char.is_ascii_alphanumeric())
        .take(32)
        .collect();
    let id = name.strip_prefix('t').is_some_and(|rest| {
        rest.starts_with(|char: char| ('1'..='9').contains(&char))
            && rest
                .chars()
                .all(|char| char.is_ascii_digit() || "bcdfghjkmnpqrstvwxyz".contains(char))
    });

    (!name.is_empty() && !id).then_some(name)
}
