//! The one-shot writes of Orda to the messages, the rules, the persons, the threads, the work items
//! and the parleys of the store of the host, the drop of a typed work item whose start failed, and the read of its
//! done work items: each opens a connection to a host that serves the store, sends one request with the caller
//! `orda`, and gives the reply.

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::{CALLER, Connection, Error};
use crate::env::Env;
use crate::project::{self, Author, Change, ItemEnd, ItemList, StoreItem, StoreParley};

/// Sends `request` with the caller `CALLER` to the host `host` on a connection that closes after its reply, and
/// gives the reply. A host that does not serve the store gets no request, and gives `Unserved`.
fn send<T: DeserializeOwned>(env: &Env, host: &str, mut request: Value) -> Result<T, Error> {
    request["caller"] = json!(CALLER);

    Connection::open_store(env, host)?.request(&request)
}

/// Marks the message out `message` with `state`, from a `message mark` that closes after its reply, and gives the
/// message.
pub fn mark(
    env: &Env,
    host: &str,
    message: u64,
    state: project::MessageMark,
) -> Result<project::Message, Error> {
    let request =
        json!({ "type": "message", "action": "mark", "message": message, "state": state });

    send(env, host, request)
}

/// Makes `change` to a message of the thread `thread`, from a `message log`, `message edit` or `message delete` that
/// closes after its reply, and gives the message, for a delete the message as it was. The author of a log sets its
/// direction: a message of the user goes out as sent, and a message of a person comes in.
pub fn message(
    env: &Env,
    host: &str,
    thread: u64,
    change: &Change,
) -> Result<project::Message, Error> {
    let request = match change {
        Change::Log { from, at, text } => {
            let (direction, state) = match from {
                Author::User => ("out", Some("sent")),
                Author::Person(_) => ("in", None),
            };
            let mut request = json!({
                "type": "message", "action": "log", "thread": thread, "from": from, "direction": direction,
                "text": text,
            });
            if let Some(state) = state {
                request["state"] = json!(state);
            }
            if let Some(at) = at {
                request["at"] = json!(at);
            }
            request
        }
        Change::Edit {
            message,
            text,
            at,
            from,
        } => {
            let mut request =
                json!({ "type": "message", "action": "edit", "message": message, "text": text });
            if let Some(at) = at {
                request["at"] = json!(at);
            }
            if let Some(from) = from {
                request["from"] = json!(from);
            }
            request
        }
        Change::Delete { message } => {
            json!({ "type": "message", "action": "delete", "message": message })
        }
    };

    send(env, host, request)
}

/// Makes `change` to a rule, from a `rule` request that closes after its reply, and gives the rule, for a delete the
/// rule as it was.
pub fn rule(env: &Env, host: &str, change: &project::RuleChange) -> Result<project::Rule, Error> {
    let mut request = json!(change);
    request["type"] = json!("rule");

    send(env, host, request)
}

/// Adds the open work item `title`, from an `item add` that closes after its reply, and gives the work item.
pub fn add_item(env: &Env, host: &str, title: &str) -> Result<StoreItem, Error> {
    send(
        env,
        host,
        json!({ "type": "item", "action": "add", "title": title }),
    )
}

/// Sets the work item `id` to `state`, from an `item set` that closes after its reply, and gives the work item.
pub fn set_item(env: &Env, host: &str, id: u64, state: ItemEnd) -> Result<StoreItem, Error> {
    send(
        env,
        host,
        json!({ "type": "item", "action": "set", "id": id, "state": state }),
    )
}

/// Drops the typed work item `id` after its start failed with `error`, from an `item set` to `dropped`, and gives the
/// error of the start: `error`, or `<error>; <drop error>` when the drop fails too.
pub fn drop_typed(env: &Env, host: &str, id: u64, error: String) -> String {
    match set_item(env, host, id, ItemEnd::Dropped) {
        Ok(_) => error,
        Err(drop) => format!("{error}; {drop}"),
    }
}

/// Drops the parley `slug`, from a `parley end` with the status `dropped` that closes after its reply, and gives the
/// parley. The host then stops the agents that serve the parley.
pub fn drop_parley(env: &Env, host: &str, slug: &str) -> Result<StoreParley, Error> {
    send(
        env,
        host,
        json!({ "type": "parley", "action": "end", "slug": slug, "status": "dropped" }),
    )
}

/// The done work items, in ID order, from an `item list` that closes after its reply.
pub fn done_items(env: &Env, host: &str) -> Result<Vec<StoreItem>, Error> {
    let list: ItemList = send(
        env,
        host,
        json!({ "type": "item", "action": "list", "state": "done" }),
    )?;

    Ok(list.items)
}

/// Adds the person `name`, from a `person add` that closes after its reply, and gives the person.
pub fn person_add(env: &Env, host: &str, name: &str) -> Result<project::Person, Error> {
    send(
        env,
        host,
        json!({ "type": "person", "action": "add", "name": name }),
    )
}

/// Starts a thread on `topic` with `persons`, from a `thread add` that closes after its reply, and gives the thread.
pub fn thread_add(
    env: &Env,
    host: &str,
    topic: &str,
    persons: &[u64],
) -> Result<project::Thread, Error> {
    let request = json!({ "type": "thread", "action": "add", "topic": topic, "persons": persons });

    send(env, host, request)
}

/// Adds the person `person` to the thread `id`, from a `thread join` that closes after its reply, and gives the thread.
pub fn thread_join(env: &Env, host: &str, id: u64, person: u64) -> Result<project::Thread, Error> {
    let request = json!({ "type": "thread", "action": "join", "id": id, "person": person });

    send(env, host, request)
}
