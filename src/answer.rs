//! The answers of Orda: the watch of the agent of the parley view, an envoy or the khan of an ask, on a thread that
//! follows it until the view closes, and the send of an answer, the write of an answer to an ask of the store and the
//! stop of an envoy whose parley is no longer open, which the queue sends, so that no request blocks a key or a draw.

use std::ops::ControlFlow;
use std::sync::mpsc::Sender;
use std::thread;

use crate::env::Env;
use crate::follow::{self, Handle, Post};
use crate::host::{self, AskAnswer, Changed, ChildState, Watched};
use crate::model::HarnessHost;
use crate::model::agent::{Note, Noted, Target};
use crate::model::parley::{ParleyState, Said};
use crate::model::reply::{Recipient, Reply};
use crate::workflows;

/// The error of an envoy whose child ended.
const STOPPED: &str = "The envoy stopped";

/// What the watch of a parley says: the state of its agent, and its answers in entry order.
#[derive(Debug)]
pub struct Heard {
    /// The ID of its `Listener`.
    pub listener: u64,
    pub state: ParleyState,
    pub answers: Vec<Said>,
}

/// The failure of the send of an answer of the project `project` to `to`, with its error.
#[derive(Debug)]
pub struct Unsent {
    pub project: String,
    pub to: Recipient,
    pub error: String,
}

/// The thread that watches a parley. Its drop ends the watch, which then sends nothing.
#[derive(Debug)]
pub struct Listener(Handle);

impl Listener {
    /// The ID that its messages carry.
    pub fn id(&self) -> u64 {
        self.0.id()
    }
}

/// The state of the envoy of a child in `state`. A state that Orda does not know reads as idle.
fn state(state: ChildState) -> ParleyState {
    match state {
        ChildState::Busy => ParleyState::Busy,
        ChildState::Idle | ChildState::Error | ChildState::Unknown => ParleyState::Idle,
        ChildState::Ended => ParleyState::Ended(STOPPED.to_owned()),
    }
}

/// Watches the child `handle` on the host of `project` on a thread of its own. It sends what it hears to `sender`
/// after the reply and after each change, and the error that ends the watch.
pub fn listen<M: From<Heard> + Send + 'static>(
    env: Env,
    project: String,
    handle: String,
    sender: Sender<M>,
) -> Listener {
    let (stop, post) = follow::pair(sender);

    thread::spawn(move || {
        if let ControlFlow::Continue(error) = watch(&env, &project, handle, &post) {
            // The watch ends after this send.
            let _ = post.send(M::from(Heard {
                listener: post.id(),
                state: ParleyState::Ended(error),
                answers: Vec::new(),
            }));
        }
    });

    Listener(stop)
}

/// One watch of a parley. It gives the error that ended it, and breaks after the drop of the `Listener` and after it
/// sent an ended child, whose state already ends the parley.
fn watch<M: From<Heard>>(
    env: &Env,
    project: &str,
    handle: String,
    post: &Post<M>,
) -> ControlFlow<(), String> {
    let (
        mut connection,
        Watched {
            mut view,
            mut child,
        },
    ) = match host::watch_target(env, project, &Target::Handle(handle)) {
        Ok(opened) => opened,
        Err(error) => return ControlFlow::Continue(error.to_string()),
    };

    post.hold(connection.socket().ok())?;

    loop {
        post.send(M::from(Heard {
            listener: post.id(),
            state: state(child.state),
            answers: view.answers(),
        }))?;

        if child.state == ChildState::Ended {
            return ControlFlow::Break(());
        }

        match connection.event::<Changed>() {
            Ok(changed) => {
                view.apply(changed.change);
                child = changed.child;
            }
            Err(error) => return ControlFlow::Continue(error.to_string()),
        }
    }
}

/// Sends `reply`, and waits for its end: to an agent of `harness_host` with `input`, or to a waiting run with
/// `workflows resume`. It sends the error and the recipient to `sender` when the send fails.
pub fn send<M: From<Unsent>>(
    env: &Env,
    harness_host: HarnessHost,
    reply: Reply,
    sender: &Sender<M>,
) {
    let sent = match &reply.to {
        Recipient::Agent(target) => host::input(env, &harness_host.name, target, &reply.text)
            .map(|_| ())
            .map_err(|error| error.to_string()),
        Recipient::Run(id) => workflows::resume(env, &harness_host, id, Some(&reply.text))
            .map_err(|error| error.to_string()),
    };

    if let Err(error) = sent {
        // The send fails only when the app ended, and then no one waits for the failure.
        let _ = sender.send(M::from(Unsent {
            project: harness_host.name,
            to: reply.to,
            error,
        }));
    }
}

/// Writes `answer` of the user into the store of the host of `project`, for the agent `to`, and waits for its reply. It
/// sends the error and the agent to `sender` when the write fails.
pub fn answer<M: From<Unsent>>(
    env: &Env,
    project: String,
    to: Recipient,
    answer: AskAnswer,
    sender: &Sender<M>,
) {
    if let Err(error) = host::answer_asks(env, &project, &[answer]) {
        // The send fails only when the app ended, and then no one waits for the failure.
        let _ = sender.send(M::from(Unsent {
            project,
            to,
            error: error.to_string(),
        }));
    }
}

/// Stops the envoy `handle` on the host of `project` as the host agent, which spawned it, and waits for its reply.
/// It sends the error to `sender` when the stop fails.
pub fn stop<M: From<Noted>>(env: &Env, project: String, handle: &str, sender: &Sender<M>) {
    let stopped = host::host_agent(env, &project).and_then(|caller| {
        host::stop(
            env,
            &project,
            &caller.id,
            &Target::Handle(handle.to_string()),
        )
    });

    if let Err(error) = stopped {
        // The send fails only when the app ended, and then no one waits for the failure.
        let _ = sender.send(M::from(Noted {
            project,
            note: Note::Failed(error.to_string()),
        }));
    }
}
