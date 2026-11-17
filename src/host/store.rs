//! The one-shot writes of Orda to the held actions, the messages, the rules, the persons and the threads of the store
//! of the host: each opens a connection, sends one request with the caller `orda`, and gives the reply.

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::{CALLER, Connection, Error};
use crate::env::Env;
use crate::project::{self, Author, Decision, Held};

/// Sends `request` with the caller `CALLER` to the host of `project` on a connection that closes after its reply, and
/// gives the reply.
fn send<T: DeserializeOwned>(env: &Env, project: &str, mut request: Value) -> Result<T, Error> {
    request["caller"] = json!(CALLER);

    Connection::open(env, project)?.request(&request)
}

/// Approves or drops the held action `id`, from a `held` that closes after its reply, and gives the held action.
pub fn held(env: &Env, project: &str, id: u64, decision: Decision) -> Result<Held, Error> {
    send(
        env,
        project,
        json!({ "type": "held", "action": decision, "id": id }),
    )
}

/// Marks the message out `message` with `state`, from a `message mark` that closes after its reply, and gives the
/// message.
pub fn mark(
    env: &Env,
    project: &str,
    message: u64,
    state: project::MessageMark,
) -> Result<project::Message, Error> {
    let request =
        json!({ "type": "message", "action": "mark", "message": message, "state": state });

    send(env, project, request)
}

/// Logs `text` by `from` in the thread `thread` as a final message, from a `message log` that closes after its reply,
/// and gives the message. The author sets the direction: a message of the user goes out as sent, and a message of a
/// person comes in.
pub fn message_log(
    env: &Env,
    project: &str,
    thread: u64,
    from: Author,
    text: &str,
) -> Result<project::Message, Error> {
    let (direction, state) = match from {
        Author::User => ("out", Some("sent")),
        Author::Person(_) => ("in", None),
    };
    let mut request = json!({
        "type": "message", "action": "log", "thread": thread, "from": from, "direction": direction, "text": text,
    });
    if let Some(state) = state {
        request["state"] = json!(state);
    }

    send(env, project, request)
}

/// Makes `change` to a rule, from a `rule` request that closes after its reply, and gives the rule, for a delete the
/// rule as it was.
pub fn rule(
    env: &Env,
    project: &str,
    change: &project::RuleChange,
) -> Result<project::Rule, Error> {
    let mut request = json!(change);
    request["type"] = json!("rule");

    send(env, project, request)
}

/// Adds the person `name`, from a `person add` that closes after its reply, and gives the person.
pub fn person_add(env: &Env, project: &str, name: &str) -> Result<project::Person, Error> {
    send(
        env,
        project,
        json!({ "type": "person", "action": "add", "name": name }),
    )
}

/// Starts a thread on `topic` with `persons`, from a `thread add` that closes after its reply, and gives the thread.
pub fn thread_add(
    env: &Env,
    project: &str,
    topic: &str,
    persons: &[u64],
) -> Result<project::Thread, Error> {
    let request = json!({ "type": "thread", "action": "add", "topic": topic, "persons": persons });

    send(env, project, request)
}

/// Adds the person `person` to the thread `id`, from a `thread join` that closes after its reply, and gives the thread.
pub fn thread_join(
    env: &Env,
    project: &str,
    id: u64,
    person: u64,
) -> Result<project::Thread, Error> {
    let request = json!({ "type": "thread", "action": "join", "id": id, "person": person });

    send(env, project, request)
}
