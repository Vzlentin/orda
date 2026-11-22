//! An agent in Pi: the look at an agent for its view, and `o`, which opens it in Pi with `harness attach --side`. Each
//! one runs on a thread of its own, so that no watch and no harness call blocks a key or a draw.

use std::sync::mpsc::Sender;
use std::thread;

use crate::env::{self, Env};
use crate::host;
use crate::model::HarnessHost;
use crate::model::agent::{Note, Noted, Pick, Seen, Target};
use crate::workflows;

/// What the host of the project `project` says of the agent `target`, nothing when no host listens or the host closed
/// the connection, or the error of its watch.
#[derive(Debug)]
pub struct Looked {
    pub project: String,
    pub target: Target,
    pub seen: Result<Option<Seen>, String>,
}

/// Watches `target` on the host of `project` once, on a thread of its own, and sends what it says to `sender`, nothing
/// when no host listens or the host closed the connection, or the error of the watch.
pub fn look<M: From<Looked> + Send + 'static>(
    env: Env,
    project: String,
    target: Target,
    sender: Sender<M>,
) {
    thread::spawn(move || {
        let seen = match host::watch(&env, &project, &target) {
            Ok(watched) => Ok(Some(watched.seen())),
            Err(error @ (host::Error::Failed(_) | host::Error::Unserved(_))) => {
                Err(error.to_string())
            }
            Err(host::Error::Absent | host::Error::Closed) => Ok(None),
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
    host: HarnessHost,
    pick: Pick,
    sender: Sender<M>,
) {
    thread::spawn(move || {
        let note = match open(&env, &host, &pick) {
            Ok(None) => return,
            Ok(Some(hint)) => Note::Hint(hint),
            Err(error) => Note::Failed(error),
        };
        // The send fails only when the app ended, and then no one waits for the note.
        let _ = sender.send(M::from(Noted {
            project: host.name,
            note,
        }));
    });
}

/// Opens `pick` in Pi. In an hc terminal, it runs `harness attach --side`, which opens it in an hc terminal beside
/// Orda, and gives no note. Outside hc, it gives the command that opens it.
fn open(env: &Env, host: &HarnessHost, pick: &Pick) -> Result<Option<String>, String> {
    let target = match pick {
        Pick::Agent(target) => target.clone(),
        Pick::Run(id) => workflows::detail(env, host, id)
            .map_err(|error| error.to_string())?
            .agent
            .map(|agent| Target::Conversation(agent.conversation.to_string()))
            .ok_or_else(|| format!("The run {id} has no agent"))?,
    };
    let mut words = attach(env, &host.name, &target);

    if env.hc_terminal.is_none() {
        return Ok(Some(format!("not in hc: run {}", words.join(" "))));
    }

    words.push("--side".to_owned());
    let command = words.join(" ");
    let mut cmd = env.command(&words[0]);
    cmd.args(&words[1..]);

    env::run(cmd, &command).map(|_| None)
}

/// The words of the `harness` command that opens `target` of the host `host` in Pi.
fn attach(env: &Env, host: &str, target: &Target) -> Vec<String> {
    let mut words = vec![env.harness.name.clone()];
    words.extend(env.harness.args.iter().cloned());
    words.extend(["--host", host, "attach"].map(String::from));

    match target {
        Target::Handle(handle) => words.push(handle.clone()),
        Target::Conversation(id) => words.extend(["--conversation".to_owned(), id.clone()]),
    }

    words
}
