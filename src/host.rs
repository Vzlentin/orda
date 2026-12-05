//! The client of the socket of the harness host: `hello`, the requests, and the watch of the tree, as `client.ts` of
//! harness speaks them, the guard of the requests to the store of the projects entry, the text of a parley from
//! `projects parley show`, and the start of the host when none listens, one start of a host at a time. The lines from
//! the host are parsed with serde into typed values here.

use std::collections::HashMap;
use std::fmt;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::{Map, Value, json};

use crate::env::{self, Env};
use crate::model::agent::{Answer, Seen, Target, Task};
use crate::model::parley::Said;
use crate::model::{AgentState, Label, Mark, Serves};
use crate::project::{AskWrite, ParleyAsks, Served, ThreadMessages};
use crate::workflows::Id;

pub mod store;

/// The version of the protocol that Orda was written for. Orda sends it in `hello`, and goes on with a host of another
/// version.
pub const VERSION: u64 = 50;

/// The version of the protocol of the projects entry that Orda was written for. Orda sends a request to the store only
/// to a host whose `hello` gives this version for the entry `projects`.
pub const PROJECTS_VERSION: u64 = 1;

/// The name of the entry of the host that serves the store.
const PROJECTS: &str = "projects";

/// The socket of the host `host`: `<state>/harness/<host>/host.sock`.
pub fn socket(env: &Env, host: &str) -> PathBuf {
    env.state().join("harness").join(host).join("host.sock")
}

/// An error of a connection or of a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// No host listens at the socket.
    Absent,
    /// The host closed the connection.
    Closed,
    /// An error reply, an invalid line or an error of the socket, with its text.
    Failed(String),
    /// The host does not serve the store, so Orda sent no request to it.
    Unserved(Unserved),
}

/// Why a host does not serve the store to Orda.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unserved {
    /// The host has no projects entry loaded.
    Unloaded,
    /// The projects entry of the host speaks this protocol version, not `PROJECTS_VERSION`.
    Projects(u64),
}

impl fmt::Display for Unserved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unserved::Unloaded => f.write_str("projects entry: not loaded"),
            Unserved::Projects(host) => {
                write!(f, "projects protocol: Orda {PROJECTS_VERSION}, host {host}")
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Absent => f.write_str("no host"),
            Error::Closed => f.write_str("The harness host closed the connection"),
            Error::Failed(error) => f.write_str(error),
            Error::Unserved(unserved) => unserved.fmt(f),
        }
    }
}

fn failed(error: io::Error) -> Error {
    Error::Failed(error.to_string())
}

fn invalid(line: &str) -> Error {
    Error::Failed(format!("The harness host sent an invalid reply: {line}"))
}

/// A line from the host.
enum Line {
    /// A reply: its value, or its error.
    Reply(Result<Value, String>),
    /// An event of the watch of the connection.
    Event(Value),
}

/// The line `text`, or nothing when it is not a reply or an event: `{"ok":true,"value":...}`, `{"ok":false,"error":
/// "..."}` or `{"event":...}`. Extra keys are allowed.
fn parse(text: &str) -> Option<Line> {
    let Ok(Value::Object(mut object)) = serde_json::from_str::<Value>(text) else {
        return None;
    };

    match (object.get("ok"), object.get("error")) {
        (Some(Value::Bool(true)), _) => {
            return Some(Line::Reply(Ok(object.remove("value").unwrap_or_default())));
        }
        (Some(Value::Bool(false)), Some(Value::String(error))) => {
            return Some(Line::Reply(Err(error.clone())));
        }
        _ => {}
    }

    object.remove("event").map(Line::Event)
}

/// The reply of `hello`: the protocol version of the host, and the protocol version of each loaded entry that gives
/// one, by its name. A host with no `entries` has no entry loaded.
#[derive(Deserialize)]
struct Hello {
    version: u64,
    #[serde(default)]
    entries: HashMap<String, u64>,
}

/// A connection to the host, after its `hello`, with the protocol version of the host and of its projects entry. The
/// replies come in request order, and the events of the watch of the connection come between them.
#[derive(Debug)]
pub struct Connection {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    version: u64,
    projects: Option<u64>,
}

impl Connection {
    /// A connection to the host `host`, after a `hello` that it accepted. The `hello` is `external`, so a host of
    /// another version accepts it too. A socket that does not exist or that nothing listens at gives `Absent`.
    pub fn open(env: &Env, host: &str) -> Result<Connection, Error> {
        let stream =
            UnixStream::connect(socket(env, host)).map_err(|error| match error.kind() {
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => Error::Absent,
                _ => failed(error),
            })?;
        let mut writer = stream.try_clone().map_err(failed)?;
        let mut reader = BufReader::new(stream);
        let hello: Hello = exchange(
            &mut reader,
            &mut writer,
            &json!({
                "type": "hello",
                "version": VERSION,
                "external": true,
            }),
        )?;

        Ok(Connection {
            reader,
            writer,
            version: hello.version,
            projects: hello.entries.get(PROJECTS).copied(),
        })
    }

    /// A connection to the host `host` for a request to the store, as `open` gives it. A host whose `hello` has no
    /// projects entry, or a projects entry of another version, gives `Unserved`, and gets no request.
    pub fn open_store(env: &Env, host: &str) -> Result<Connection, Error> {
        let connection = Connection::open(env, host)?;
        connection.serves_store().map_err(Error::Unserved)?;

        Ok(connection)
    }

    /// Whether the host serves the store to Orda: its projects entry speaks `PROJECTS_VERSION`.
    fn serves_store(&self) -> Result<(), Unserved> {
        match self.projects {
            Some(PROJECTS_VERSION) => Ok(()),
            Some(version) => Err(Unserved::Projects(version)),
            None => Err(Unserved::Unloaded),
        }
    }

    /// The protocol version of the host, from its `hello`.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Sends `request`, and gives its reply as a `T`. A value that is not a `T` is an invalid reply.
    pub fn request<T: DeserializeOwned>(&mut self, request: &Value) -> Result<T, Error> {
        exchange(&mut self.reader, &mut self.writer, request)
    }

    /// The next event of the watch of the connection, as a `T`. It skips the replies. An event that is not a `T` is an
    /// invalid reply.
    pub fn event<T: DeserializeOwned>(&mut self) -> Result<T, Error> {
        loop {
            let (text, line) = line(&mut self.reader)?;

            if let Line::Event(value) = line {
                return serde_json::from_value(value).map_err(|_| invalid(&text));
            }
        }
    }

    /// The socket of the connection, for another thread that shuts it down: a blocked read then ends.
    pub fn socket(&self) -> io::Result<UnixStream> {
        self.writer.try_clone()
    }
}

/// Sends `request` on `writer`, and gives its reply from `reader` as a `T`. It skips the events. A value that is not a
/// `T` is an invalid reply.
fn exchange<T: DeserializeOwned>(
    reader: &mut BufReader<UnixStream>,
    writer: &mut UnixStream,
    request: &Value,
) -> Result<T, Error> {
    let mut text = request.to_string();
    text.push('\n');
    writer.write_all(text.as_bytes()).map_err(failed)?;

    loop {
        let (text, line) = line(reader)?;

        match line {
            Line::Reply(Ok(value)) => {
                return serde_json::from_value(value).map_err(|_| invalid(&text));
            }
            Line::Reply(Err(error)) => return Err(Error::Failed(error)),
            Line::Event(_) => {}
        }
    }
}

/// The next line of `reader`, with its text. The end of the stream is `Closed`.
fn line(reader: &mut BufReader<UnixStream>) -> Result<(String, Line), Error> {
    let mut bytes = Vec::new();

    if reader.read_until(b'\n', &mut bytes).map_err(failed)? == 0 {
        return Err(Error::Closed);
    }

    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_suffix('\n').unwrap_or(&text).to_owned();

    match parse(&text) {
        Some(line) => Ok((text, line)),
        None => Err(invalid(&text)),
    }
}

/// The conversation of a view, of which Orda uses the ID.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Conversation {
    pub id: Id,
}

/// The view of the reply of a `watch`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct View {
    pub conversation: Conversation,
    /// A window over the transcript, in entry order.
    pub entries: Vec<Entry>,
    /// The entry just before the window: absent when the window starts the transcript.
    #[serde(default)]
    pub before: Option<Value>,
    pub docs: Map<String, Value>,
}

/// The kind of the doc of the list of todos of a conversation.
const TODOS: &str = "harness.todos";

/// The kind of the entry of an assistant message.
const ASSISTANT: &str = "pi.assistant";

/// The role of the first message of an assistant answer.
const ROLE: &str = "assistant";

/// The doc of a list of todos.
#[derive(Deserialize)]
struct TodoList {
    todos: Vec<Todo>,
}

impl View {
    /// The todos of the list of the conversation, in ID order: none when it has no list, or a list of another shape.
    pub fn todos(&self) -> Vec<Todo> {
        self.docs
            .get(TODOS)
            .and_then(|doc| TodoList::deserialize(doc).ok())
            .map(|list| list.todos)
            .unwrap_or_default()
    }

    /// The assistant answers of the window in entry order, with their entry IDs and their texts: the entries of the
    /// kind `pi.assistant` whose first message has the role `assistant`, when their text is not empty.
    pub fn answers(&self) -> Vec<Said> {
        self.entries
            .iter()
            .filter(|entry| {
                entry.kind == ASSISTANT
                    && entry
                        .model
                        .get(0)
                        .and_then(|message| message["role"].as_str())
                        == Some(ROLE)
            })
            .filter_map(|entry| {
                let text = entry.text().filter(|text| !text.is_empty())?;

                Some(Said {
                    entry: entry.id.clone(),
                    text,
                })
            })
            .collect()
    }

    /// The last answer of the window, if it has one.
    pub fn said(&self) -> Option<Said> {
        self.answers().pop()
    }

    /// `change` applied to the view: the whole view, or the entries from `from` on and the docs that changed. A `null`
    /// doc removes the doc.
    pub fn apply(&mut self, change: ViewChange) {
        match change {
            ViewChange::Whole { view } => *self = view,
            ViewChange::Parts { entries, docs } => {
                if let Some(entries) = entries {
                    self.entries.truncate(entries.from.min(self.entries.len()));
                    self.entries.extend(entries.items);
                }

                for (kind, doc) in docs.unwrap_or_default() {
                    if doc.is_null() {
                        self.docs.remove(&kind);
                    } else {
                        self.docs.insert(kind, doc);
                    }
                }
            }
        }
    }
}

/// What one commit changed in a watched view: the whole view, or some of its parts.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum ViewChange {
    Whole {
        view: View,
    },
    Parts {
        #[serde(default)]
        entries: Option<Entries>,
        #[serde(default)]
        docs: Option<Map<String, Value>>,
    },
}

/// The entries of a view from the index `from` on.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Entries {
    pub from: usize,
    pub items: Vec<Entry>,
}

/// An event of a `watch`: the change of a commit to the watched conversation, or an empty change after a rename, an end
/// or a resume, with its child after it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Changed {
    pub change: ViewChange,
    pub child: Child,
}

/// An entry of a transcript: its kind, such as `pi.user`, and its messages for the model.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Entry {
    pub id: Id,
    pub kind: String,
    #[serde(default)]
    pub model: Value,
}

impl Entry {
    /// The text of the messages of the entry, with a line break between two texts: the text content of a user or an
    /// assistant message. Nothing when its messages have no content of these shapes.
    pub fn text(&self) -> Option<String> {
        let messages: Vec<Message> = serde_json::from_value(self.model.clone()).ok()?;
        let texts: Vec<&str> = messages
            .iter()
            .flat_map(|message| match &message.content {
                Content::Text(text) => vec![text.as_str()],
                Content::Parts(parts) => parts
                    .iter()
                    .filter(|part| part.kind == "text")
                    .filter_map(|part| part.text.as_deref())
                    .collect(),
            })
            .collect();

        Some(texts.join("\n"))
    }

    /// The time of the first message of the entry, in epoch milliseconds, when it has one.
    pub fn timestamp(&self) -> Option<u64> {
        let messages: Vec<Stamped> = serde_json::from_value(self.model.clone()).ok()?;

        messages.first()?.timestamp
    }
}

/// A user or an assistant message of pi-ai.
#[derive(Deserialize)]
struct Message {
    content: Content,
}

/// The time of a message of pi-ai, in epoch milliseconds.
#[derive(Deserialize)]
struct Stamped {
    #[serde(default)]
    timestamp: Option<u64>,
}

/// The content of a message: a text, or parts such as texts, images and tool calls.
#[derive(Deserialize)]
#[serde(untagged)]
enum Content {
    Text(String),
    Parts(Vec<Part>),
}

#[derive(Deserialize)]
struct Part {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    text: Option<String>,
}

/// The reply of a `watch`: the view of the conversation, and the child.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Watched {
    pub view: View,
    pub child: Child,
}

/// A child, as the host gives it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Child {
    pub handle: String,
    #[serde(default)]
    pub name: Option<String>,
    pub provider: String,
    pub model: String,
    pub thinking: String,
    pub state: ChildState,
}

/// A request of the type `kind` to `target`: with its handle, or with its conversation.
fn to(kind: &str, target: &Target) -> Value {
    match target {
        Target::Handle(handle) => json!({ "type": kind, "handle": handle }),
        Target::Conversation(id) => json!({ "type": kind, "conversation": id }),
    }
}

/// The view and the child of `target`, from a `watch` that closes after its reply.
pub fn watch(env: &Env, host: &str, target: &Target) -> Result<Watched, Error> {
    watch_target(env, host, target).map(|(_, watched)| watched)
}

/// Opens a connection to the host `host`, and sends a `watch` of `target`. It gives the connection, whose events
/// are `Changed` lines, and the reply.
pub fn watch_target(
    env: &Env,
    host: &str,
    target: &Target,
) -> Result<(Connection, Watched), Error> {
    let mut connection = Connection::open(env, host)?;
    let watched = connection.request(&to("watch", target))?;

    Ok((connection, watched))
}

/// The reply of `input`.
#[derive(Deserialize)]
struct Sent {
    verb: String,
}

/// Sends `message` to `target` as a follow-up, from an `input` that closes after its reply, and gives the verb of the
/// reply, such as `Prompted`.
pub fn input(env: &Env, host: &str, target: &Target, message: &str) -> Result<String, Error> {
    let mut line = to("input", target);
    line["requestId"] = Value::from(env::unique());
    line["message"] = Value::from(message);
    line["followUp"] = Value::from(true);

    Connection::open(env, host)?
        .request::<Sent>(&line)
        .map(|sent| sent.verb)
}

/// The host agent as the caller of a spawn: the ID of its conversation, and its model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
    pub id: String,
    pub provider: String,
    pub model: String,
    pub thinking: String,
}

/// The host agent of `host` as a caller, from a `watch` of the handle `agent` that closes after its reply: no
/// other request gives the ID of its conversation and its model.
pub fn host_agent(env: &Env, host: &str) -> Result<Caller, Error> {
    let Watched { view, child } = watch(env, host, &Target::Handle(HOST_AGENT.to_owned()))?;

    Ok(Caller {
        id: view.conversation.id.text(),
        provider: child.provider,
        model: child.model,
        thinking: child.thinking,
    })
}

/// The model of a child: its provider, its model ID, and the thinking level to ask for, when one is given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Engine {
    pub provider: String,
    pub model: String,
    pub thinking: Option<String>,
}

/// What a spawn starts: the child `name` in `cwd` with the first message `prompt`, which serves `serves`, else its
/// caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spawn<'a> {
    pub name: &'a str,
    pub cwd: &'a Path,
    pub prompt: &'a str,
    pub serves: Option<&'a Serves>,
}

/// Spawns the child of `spawn` of `caller` with the model `engine`, from a `spawn` that closes after its reply, and
/// gives the child. With no thinking level in `engine`, the host uses the level of the caller. The spawn has `notify`
/// false: the host pushes no answer of the child to the caller, so the host agent does not act on the answers of the
/// children of Orda, and Orda shows them.
pub fn spawn(
    env: &Env,
    host: &str,
    caller: &Caller,
    engine: &Engine,
    spawn: &Spawn,
) -> Result<Child, Error> {
    let mut line = json!({
        "type": "spawn",
        "requestId": env::unique(),
        "caller": caller.id,
        "notify": false,
        "name": spawn.name,
        "provider": engine.provider,
        "model": engine.model,
        "callerThinking": caller.thinking,
        "cwd": spawn.cwd.to_string_lossy(),
        "prompt": spawn.prompt,
    });

    if let Some(thinking) = &engine.thinking {
        line["thinking"] = Value::from(thinking.as_str());
    }
    if let Some(serves) = spawn.serves {
        line["serves"] = json!(serves);
    }

    Connection::open(env, host)?.request(&line)
}

/// Stops `target` as `caller`, from a `stop` that closes after its reply. A child stops with the children that it
/// spawned. The caller `cli` stops any child, and aborts the turn of a conversation that is no child.
pub fn stop(env: &Env, host: &str, caller: &str, target: &Target) -> Result<(), Error> {
    let mut line = to("stop", target);
    line["caller"] = json!(caller);

    Connection::open(env, host)?
        .request::<IgnoredAny>(&line)
        .map(|_| ())
}

/// The state of a todo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TodoState {
    Open,
    Doing,
    Done,
    Dropped,
    /// A state that Orda does not know. It reads as open.
    #[serde(other)]
    Unknown,
}

impl TodoState {
    /// The mark of a todo in this state.
    pub fn mark(self) -> Mark {
        match self {
            TodoState::Open | TodoState::Unknown => Mark::Open,
            TodoState::Doing => Mark::AtWork,
            TodoState::Done => Mark::EndedWell,
            TodoState::Dropped => Mark::Failed,
        }
    }
}

/// A line of intent with a state.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Todo {
    pub id: u64,
    pub text: String,
    pub state: TodoState,
}

impl Todo {
    /// The todo with the mark of its state.
    pub fn task(&self) -> Task {
        Task {
            id: self.id,
            mark: self.state.mark(),
            text: self.text.clone(),
        }
    }
}

impl Watched {
    /// What its agent is: its model, its todos, its last answer and whether it ended.
    pub fn seen(&self) -> Seen {
        let child = &self.child;

        Seen {
            model: format!("{}/{} · {}", child.provider, child.model, child.thinking),
            todos: self.view.todos().iter().map(Todo::task).collect(),
            answer: self.view.said().map(|said| Answer::Text(said.text)),
            ended: child.state == ChildState::Ended,
        }
    }
}

/// The state of an agent node: the state of a child.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChildState {
    Busy,
    Idle,
    Error,
    Ended,
    /// A state that Orda does not know. It reads as idle.
    #[serde(other)]
    Unknown,
}

impl ChildState {
    /// The state of an agent of home in this state: none for an ended child.
    pub fn agent(self) -> Option<AgentState> {
        match self {
            ChildState::Busy => Some(AgentState::Busy),
            ChildState::Idle | ChildState::Unknown => Some(AgentState::Idle),
            ChildState::Error => Some(AgentState::Error),
            ChildState::Ended => None,
        }
    }
}

/// The state of a session node: the state of the Pi session of a caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionState {
    Busy,
    Idle,
    /// A state that Orda does not know.
    #[serde(other)]
    Unknown,
}

/// The kind of a node, with the state of an agent node, and the state and the folder of a session node. Orda does not
/// read the state of a run node, and reads a kind that it does not know as a run node.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Kind {
    Agent {
        state: ChildState,
    },
    /// The Pi session of a caller, `session:<caller>`: a root with no labels. The agents that it spawns are its
    /// children.
    Session {
        state: SessionState,
        cwd: String,
    },
    #[serde(other)]
    Run,
}

/// The ID of the node of the host agent.
pub const HOST_AGENT: &str = "agent";

/// A node of the tree of a host.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Node {
    pub id: String,
    /// The ID of the node above. A root has none.
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(flatten)]
    pub kind: Kind,
    pub name: String,
    /// Its list of todos, in ID order.
    pub todos: Vec<Todo>,
    /// The labels of an agent node, such as `parley:<slug>` or `item:<id>`, which the host fixes at the spawn. A run
    /// node, a session node and a conversation of a task have none.
    #[serde(default)]
    pub labels: Vec<Label>,
}

/// The reply of `watch-tree`.
#[derive(Deserialize)]
struct TreeReply {
    nodes: Vec<Node>,
}

/// An event of `watch-tree`: the nodes that are new or changed, or the IDs of the nodes that went.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum TreeEvent {
    Nodes { nodes: Vec<Node> },
    Removed { removed: Vec<String> },
}

/// The nodes of the tree, each parent before its children, and the siblings in creation order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree(Vec<Node>);

impl Tree {
    pub fn nodes(&self) -> &[Node] {
        &self.0
    }

    /// Applies `event`, and gives the IDs of the nodes that came, changed or went. A changed node keeps its place. A new
    /// node goes at the end of the subtree of its parent, and a new root, or a node whose parent is not in the tree, at
    /// the end, as the host gives the siblings in creation order.
    pub fn apply(&mut self, event: TreeEvent) -> Vec<String> {
        match event {
            TreeEvent::Nodes { nodes } => nodes
                .into_iter()
                .map(|node| {
                    let id = node.id.clone();
                    self.put(node);
                    id
                })
                .collect(),
            TreeEvent::Removed { removed } => {
                self.0.retain(|node| !removed.contains(&node.id));
                removed
            }
        }
    }

    fn put(&mut self, node: Node) {
        if let Some(old) = self.0.iter_mut().find(|old| old.id == node.id) {
            *old = node;
            return;
        }

        let at = node
            .parent
            .as_ref()
            .and_then(|parent| self.end_of(parent))
            .unwrap_or(self.0.len());

        self.0.insert(at, node);
    }

    /// The index after the last node of the subtree of `id`, when `id` is in the tree.
    fn end_of(&self, id: &str) -> Option<usize> {
        let start = self.0.iter().position(|node| node.id == id)?;
        let mut inside = vec![id];
        let mut end = start + 1;

        while let Some(node) = self.0.get(end) {
            match &node.parent {
                Some(parent) if inside.contains(&parent.as_str()) => inside.push(&node.id),
                _ => break,
            }
            end += 1;
        }

        Some(end)
    }

    /// Whether the node `id` or one of its ancestors has an ID that starts with `prefix`.
    pub fn under(&self, id: &str, prefix: &str) -> bool {
        self.ancestors(id).any(|id| id.starts_with(prefix))
    }

    /// The ID `id`, then the IDs of its ancestors, the parent first. A node that is not in the tree has only its own
    /// ID. The walk up takes at most one step for each node, also when the parents of the host make a loop.
    pub fn ancestors<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        std::iter::successors(Some(id), |id| {
            self.0
                .iter()
                .find(|node| node.id == *id)
                .and_then(|node| node.parent.as_deref())
        })
        .take(self.0.len() + 1)
    }
}

/// Opens a connection to the host `host`, and sends `watch-tree`. It gives the connection, whose events are
/// `TreeEvent`s, and the tree of the reply.
pub fn watch_tree(env: &Env, host: &str) -> Result<(Connection, Tree), Error> {
    let mut connection = Connection::open(env, host)?;
    let reply: TreeReply = connection.request(&json!({ "type": "watch-tree" }))?;

    Ok((connection, Tree(reply.nodes)))
}

/// The caller of the writes of Orda to the store.
pub const CALLER: &str = "orda";

/// The caller of the stops of agents that the user asks for: the host lets it stop any agent.
pub const CLI: &str = "cli";

/// Opens a connection to the host `host`, and sends `watch-project`. It gives the connection, whose events are
/// `project::Event`s, and the store of the reply. A host that does not serve the store gets no `watch-project`, and
/// gives the connection with the reason.
pub fn watch_project(env: &Env, host: &str) -> Result<(Connection, Served), Error> {
    let mut connection = Connection::open(env, host)?;
    let served = match connection.serves_store() {
        Ok(()) => Served::Store(connection.request(&json!({ "type": "watch-project" }))?),
        Err(unserved) => Served::Unserved(unserved),
    };

    Ok((connection, served))
}

/// The thread `id` and its messages, from a `thread read` that closes after its reply.
pub fn read_thread(env: &Env, host: &str, id: u64) -> Result<ThreadMessages, Error> {
    Connection::open_store(env, host)?
        .request(&json!({ "type": "thread", "action": "read", "id": id }))
}

/// An ask on the wire: by its ID, or by its number `n` in the parley `slug`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AskRef {
    Id(u64),
    Numbered { slug: String, n: u64 },
}

/// What an answer picks: the option `key` of the ask, `ok` to the read-back of a parley, or the own words of the user,
/// with the label that names them. The label of a key or of `ok` is optional.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnswerPick {
    Key { key: char, label: Option<String> },
    Ok { label: Option<String> },
    Own { label: String },
}

/// The answer of the user to the ask `ask`: its pick, and the words of the user with it, none when empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskAnswer {
    pub ask: AskRef,
    pub pick: AnswerPick,
    pub words: Vec<String>,
}

impl AskAnswer {
    /// The answer as `AnswerInput` of harness.
    fn line(&self) -> Value {
        let mut line = match &self.ask {
            AskRef::Id(id) => json!({ "id": id }),
            AskRef::Numbered { slug, n } => json!({ "slug": slug, "n": n }),
        };
        let (answer, label) = match &self.pick {
            AnswerPick::Key { key, label } => (key.to_string(), label.as_deref()),
            AnswerPick::Ok { label } => ("ok".to_owned(), label.as_deref()),
            AnswerPick::Own { label } => ("own".to_owned(), Some(label.as_str())),
        };

        line["answer"] = Value::from(answer);
        if let Some(label) = label {
            line["label"] = Value::from(label);
        }
        if !self.words.is_empty() {
            line["words"] = json!(self.words);
        }

        line
    }
}

/// Writes `answers` of the user in one write, from an `ask answer` that closes after its reply, and gives the write.
pub fn answer_asks(env: &Env, host: &str, answers: &[AskAnswer]) -> Result<AskWrite, Error> {
    let answers: Vec<Value> = answers.iter().map(AskAnswer::line).collect();

    Connection::open_store(env, host)?.request(&json!({
        "type": "ask",
        "action": "answer",
        "caller": CALLER,
        "user": true,
        "answers": answers,
    }))
}

/// Makes the open parley `slug` with `text` as its title and its goal, and the edge `parley:<slug> shapes item:<item>`,
/// from an `ask round` of `caller` with no asks that closes after its reply, and gives the write.
pub fn create_parley(
    env: &Env,
    host: &str,
    caller: &str,
    slug: &str,
    text: &str,
    item: u64,
) -> Result<AskWrite, Error> {
    Connection::open_store(env, host)?.request(&json!({
        "type": "ask",
        "action": "round",
        "caller": caller,
        "parley": { "slug": slug, "title": text, "goal": text },
        "item": item,
        "asks": [],
    }))
}

/// Makes `caller` the asker of the open asks of the parley `slug`, from a `parley take` that closes after its reply, and
/// gives the parley and its asks.
pub fn take_parley(env: &Env, host: &str, caller: &str, slug: &str) -> Result<ParleyAsks, Error> {
    Connection::open_store(env, host)?.request(&json!({
        "type": "parley",
        "action": "take",
        "caller": caller,
        "slug": slug,
    }))
}

/// The text of the parley `slug` in Markdown, from `<projects> --host <host> parley show <slug>`.
pub fn parley_show(env: &Env, host: &str, slug: &str) -> Result<String, String> {
    env::run_program(
        env,
        &env.projects,
        "projects",
        &["--host", host, "parley", "show", slug],
    )
    .map(|stdout| String::from_utf8_lossy(&stdout).into_owned())
}

/// Sends a request to the host `host` with `send`, and sends it again after a start of the host when no host
/// listens.
pub fn hosted<T>(env: &Env, host: &str, send: impl Fn() -> Result<T, Error>) -> Result<T, String> {
    match send() {
        Err(Error::Absent) => {
            start(env, host)?;
            send()
        }
        sent => sent,
    }
    .map_err(|error| error.to_string())
}

/// The lock of each host that a start holds, by the socket of the host.
static STARTS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = LazyLock::new(Mutex::default);

/// Starts the host `host` when none listens, and gives the error of the start that failed. One start of a host runs
/// at a time: a start that comes while another runs waits for it, then finds its host and starts none.
pub fn start(env: &Env, host: &str) -> Result<(), String> {
    let lock = Arc::clone(
        STARTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(socket(env, host))
            .or_default(),
    );
    let _started = lock.lock().unwrap_or_else(PoisonError::into_inner);

    if Connection::open(env, host).is_ok() {
        return Ok(());
    }

    launch_host(env, host)
}

/// Starts the host `host` with `<harness> --host <host> tree --json`, which starts it when none runs.
fn launch_host(env: &Env, host: &str) -> Result<(), String> {
    env::run_program(
        env,
        &env.harness,
        "harness",
        &["--host", host, "tree", "--json"],
    )
    .map(|_| ())
}
