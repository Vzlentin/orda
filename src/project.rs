//! The store of the project that the host keeps: its persons, rules, threads, held actions, parleys, asks and open work
//! items, and the degraded states of the host, from the `watch-project` of the host, or why the host does not serve it,
//! and the thread that watches it, so that the watch blocks no key and no draw. Also the requests that change the store
//! or stop an agent, which the queue sends, the replies of a write of asks, and the reads of a thread and of the done
//! work items, each on a thread of its own.

use std::ops::ControlFlow;
use std::sync::mpsc::Sender;
use std::thread;

use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

use crate::env::Env;
use crate::host::{self, Connection, Error, Unserved};
use crate::model::agent::{Note, Noted, Target};
use crate::watch::{Link, Outbox, Report, Watcher};

/// Who said or wrote something: a person, or the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "AuthorLine", into = "AuthorLine")]
pub enum Author {
    Person(u64),
    User,
}

/// An author as the host writes it: the ID of a person, or `"user"`.
#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum AuthorLine {
    Id(u64),
    Text(String),
}

impl From<Author> for AuthorLine {
    fn from(author: Author) -> AuthorLine {
        match author {
            Author::Person(id) => AuthorLine::Id(id),
            Author::User => AuthorLine::Text("user".to_owned()),
        }
    }
}

impl TryFrom<AuthorLine> for Author {
    type Error = String;

    fn try_from(line: AuthorLine) -> Result<Author, String> {
        match line {
            AuthorLine::Id(id) => Ok(Author::Person(id)),
            AuthorLine::Text(text) if text == "user" => Ok(Author::User),
            AuthorLine::Text(text) => Err(format!("not an author: {text}")),
        }
    }
}

/// A person that the user talks with.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Person {
    pub id: u64,
    pub name: String,
}

/// The kind of a rule: how an agent acts, or a fact of the project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleKind {
    Conduct,
    Domain,
    /// A kind that Orda does not know. It shows as `other`.
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleStatus {
    Decided,
    Retired,
    /// Also a status that Orda does not know.
    #[serde(other)]
    Open,
}

/// A rule of the project, with who said it, the message that is its source, and the thread of that message. A rule
/// that the user creates or edits has no source and no thread.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: u64,
    pub name: String,
    pub kind: RuleKind,
    pub value: String,
    pub status: RuleStatus,
    pub said_by: Author,
    #[serde(default)]
    pub source: Option<u64>,
    #[serde(default)]
    pub thread: Option<u64>,
    #[serde(default)]
    pub replaces: Option<u64>,
    pub at: u64,
    pub by: String,
}

/// The group of a rule that is not retired, in the order of `rules.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuleGroup {
    DecidedConduct,
    DecidedDomain,
    DecidedUnknown,
    Open,
}

impl Rule {
    /// Its group: the decided conduct rules, the decided domain rules, the decided rules of a kind that Orda does not
    /// know, then the open rules. A retired rule has none.
    pub fn group(&self) -> Option<RuleGroup> {
        match (self.status, self.kind) {
            (RuleStatus::Decided, RuleKind::Conduct) => Some(RuleGroup::DecidedConduct),
            (RuleStatus::Decided, RuleKind::Domain) => Some(RuleGroup::DecidedDomain),
            (RuleStatus::Decided, RuleKind::Unknown) => Some(RuleGroup::DecidedUnknown),
            (RuleStatus::Open, _) => Some(RuleGroup::Open),
            (RuleStatus::Retired, _) => None,
        }
    }
}

/// `rules` that are not retired, in their groups, each group in ID order.
pub fn grouped(rules: &[Rule]) -> Vec<(RuleGroup, &Rule)> {
    let mut grouped: Vec<(RuleGroup, &Rule)> = rules
        .iter()
        .filter_map(|rule| rule.group().map(|group| (group, rule)))
        .collect();
    grouped.sort_by_key(|(group, rule)| (*group, rule.id));
    grouped
}

/// A thread of messages with one or more persons. `last` is the latest time of its messages, absent while it has none.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Thread {
    pub id: u64,
    pub topic: String,
    pub persons: Vec<u64>,
    #[serde(default)]
    pub last: Option<u64>,
}

/// A thread of the store, with its messages that wait: the drafts and the sent messages, oldest first.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ProjectThread {
    #[serde(flatten)]
    pub thread: Thread,
    pub waits: Vec<Message>,
}

/// The direction of a message: in from a person, or out to the persons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Out,
    /// Also a direction that Orda does not know.
    #[serde(other)]
    In,
}

/// The state of a message: `received` for a message in, the others for a message out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageState {
    Received,
    Draft,
    Sent,
    Answered,
    Dropped,
    /// A state that Orda does not know. The message does not wait, and shows no state.
    #[serde(other)]
    Unknown,
}

/// A message of a thread.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Message {
    pub id: u64,
    pub thread: u64,
    pub from: Author,
    pub direction: Direction,
    pub state: MessageState,
    pub at: u64,
    pub text: String,
    pub by: String,
}

/// A state that the user marks a message out with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageMark {
    Sent,
    Draft,
    Dropped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HeldState {
    Held,
    Approved,
    Dropped,
    /// A state that Orda does not know. The action is not held.
    #[serde(other)]
    Unknown,
}

/// A tool call that the gate held, with the rule that it breaks, absent when the gate failed.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Held {
    pub id: u64,
    pub request_id: String,
    pub agent: String,
    pub tool: String,
    pub command: String,
    #[serde(default)]
    pub rule: Option<u64>,
    pub reason: String,
    pub state: HeldState,
    pub at: u64,
    pub by: String,
}

/// The status of a parley.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParleyStatus {
    Open,
    Contract,
    Done,
    Dropped,
    /// A status that Orda does not know.
    #[serde(other)]
    Unknown,
}

/// A parley of the store: a group of asks with a frame. Each ask names its parley.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct StoreParley {
    pub id: u64,
    pub slug: String,
    pub title: String,
    pub goal: String,
    #[serde(default)]
    pub evidence: Option<Vec<String>>,
    pub status: ParleyStatus,
    #[serde(default)]
    pub design_sense: Option<String>,
    pub at: u64,
    pub by: String,
}

/// The kind of an ask: a choice of the user, or a choice of the asker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum AskKind {
    #[serde(rename = "your call")]
    YourCall,
    #[serde(rename = "my call")]
    MyCall,
    /// A kind that Orda does not know.
    #[serde(other)]
    Unknown,
}

/// An option of an ask, with what it gains and what it costs.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AskOption {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub gains: Option<Vec<String>>,
    #[serde(default)]
    pub costs: Option<Vec<String>>,
}

/// The parley that an ask serves, and the number of the ask there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct AskParley {
    pub id: u64,
    pub n: u64,
}

/// The author of the last answer of an ask: the user, the agent of a conversation of the host, or another agent, which
/// the host knows only by its caller.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum AnswerAuthor {
    User,
    Hosted {
        conversation: u64,
    },
    Agent {
        caller: String,
    },
    /// An author that Orda does not know.
    #[serde(other)]
    Unknown,
}

/// The state of an ask: open, answered with its answer and the author of that answer, or dropped.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum AskState {
    Open,
    Answered {
        author: AnswerAuthor,
        /// The key of an option, `ok` to a read-back, or `own` for an answer in the own words of the user.
        answer: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        words: Option<Vec<String>>,
    },
    Dropped,
    /// A state that Orda does not know.
    #[serde(other)]
    Unknown,
}

/// A question that someone put to the user, with the parley that it serves and the ID of its note in the vault.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct StoreAsk {
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub kind: Option<AskKind>,
    #[serde(default)]
    pub tension: Option<String>,
    #[serde(default)]
    pub options: Option<Vec<AskOption>>,
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default)]
    pub view: Option<String>,
    #[serde(default)]
    pub parley: Option<AskParley>,
    #[serde(default)]
    pub note: Option<String>,
    pub asker: String,
    #[serde(flatten)]
    pub state: AskState,
    pub at: u64,
    pub by: String,
}

/// A parley and its asks, in the order of their numbers.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ParleyAsks {
    pub parley: StoreParley,
    pub asks: Vec<StoreAsk>,
}

/// The reply of a write of asks: each parley that it changed or whose asks it changed, with all of its asks, and the asks
/// with no parley that it added or changed.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AskWrite {
    pub parleys: Vec<ParleyAsks>,
    pub asks: Vec<StoreAsk>,
}

/// The state of a work item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemState {
    Open,
    Done,
    Dropped,
    /// A state that Orda does not know.
    #[serde(other)]
    Unknown,
}

/// The stage of a work item, which the host works out at each read: the column of the item on a board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemStage {
    Inbox,
    Shaping,
    Ready,
    Building,
    Done,
    Dropped,
    /// A stage that Orda does not know.
    #[serde(other)]
    Unknown,
}

impl ItemStage {
    /// The stage as the host writes it, or `unknown`.
    pub fn as_str(self) -> &'static str {
        match self {
            ItemStage::Inbox => "inbox",
            ItemStage::Shaping => "shaping",
            ItemStage::Ready => "ready",
            ItemStage::Building => "building",
            ItemStage::Done => "done",
            ItemStage::Dropped => "dropped",
            ItemStage::Unknown => "unknown",
        }
    }
}

/// A work item of the project, with the time of its last change in epoch milliseconds, its stage, and `needs_you` when
/// one of its parleys, agents or runs waits for the user.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreItem {
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub text: Option<String>,
    pub state: ItemState,
    pub edges: Vec<ItemEdge>,
    pub at: u64,
    pub stage: ItemStage,
    pub needs_you: bool,
}

impl StoreItem {
    /// The slugs of the parleys that shape it: the `from` of each of its `shapes` edges that is `parley:<slug>`.
    pub fn shaped_by(&self) -> impl Iterator<Item = &str> {
        self.edges
            .iter()
            .filter(|edge| edge.kind == EdgeKind::Shapes)
            .filter_map(|edge| edge.from.strip_prefix("parley:"))
    }

    /// The commit of its last `landed` edge: the `to` of that edge, without `commit:`.
    pub fn landed(&self) -> Option<&str> {
        self.edges
            .iter()
            .rev()
            .filter(|edge| edge.kind == EdgeKind::Landed)
            .find_map(|edge| edge.to.strip_prefix("commit:"))
    }
}

/// An edge of a work item: the node that it comes from, such as `parley:<slug>`, `agent:<id>` or `item:<id>`, its kind,
/// and the node that it goes to, such as `item:<id>` or `commit:<sha>`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ItemEdge {
    pub from: String,
    pub kind: EdgeKind,
    pub to: String,
}

/// The state that Orda sets on a work item: done, or dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemEnd {
    Done,
    Dropped,
}

/// The work items of a reply, in ID order: the reply of `item list`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ItemList {
    pub items: Vec<StoreItem>,
}

/// The kind of an edge to a work item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeKind {
    Shapes,
    Landed,
    /// A kind that Orda does not know.
    #[serde(other)]
    Unknown,
}

/// The kind of a degraded state of the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DegradedKind {
    GateClassifier,
    NoClassifier,
    PackageSkipped,
    EntrySkipped,
    PushFailed,
    ApproveTell,
    AnswerWaits,
    AwakeFailed,
    CatchUpFailed,
    DigestFailed,
    ResourcesFailed,
    /// A kind that Orda does not know.
    #[serde(other)]
    Unknown,
}

/// A degraded state of the host: its kind, a line for the user, and the time of its start.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Degraded {
    pub kind: DegradedKind,
    pub line: String,
    pub since: u64,
}

/// What the user decides of a held action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Approve,
    Drop,
}

/// A thread and its messages, oldest first: the reply of `thread read`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ThreadMessages {
    pub thread: Thread,
    pub messages: Vec<Message>,
}

/// An object of the store, with the ID of its kind.
trait Keyed {
    fn id(&self) -> u64;
}

impl Keyed for Person {
    fn id(&self) -> u64 {
        self.id
    }
}

impl Keyed for Rule {
    fn id(&self) -> u64 {
        self.id
    }
}

impl Keyed for ProjectThread {
    fn id(&self) -> u64 {
        self.thread.id
    }
}

impl Keyed for Held {
    fn id(&self) -> u64 {
        self.id
    }
}

impl Keyed for StoreParley {
    fn id(&self) -> u64 {
        self.id
    }
}

impl Keyed for StoreAsk {
    fn id(&self) -> u64 {
        self.id
    }
}

impl Keyed for StoreItem {
    fn id(&self) -> u64 {
        self.id
    }
}

/// The store of the project, each list in ID order, the open work items, and the degraded states of the host, oldest
/// first: the reply of `watch-project`. `done` has the items that an event of the watch gave as done, which the reply
/// does not give.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Store {
    pub persons: Vec<Person>,
    pub rules: Vec<Rule>,
    pub threads: Vec<ProjectThread>,
    pub held: Vec<Held>,
    pub parleys: Vec<StoreParley>,
    pub asks: Vec<StoreAsk>,
    pub items: Vec<StoreItem>,
    pub degraded: Vec<Degraded>,
    #[serde(skip)]
    pub done: Vec<StoreItem>,
}

/// The IDs of the objects of each kind that went.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Removed {
    pub persons: Vec<u64>,
    pub rules: Vec<u64>,
    pub threads: Vec<u64>,
    pub held: Vec<u64>,
    pub parleys: Vec<u64>,
    pub asks: Vec<u64>,
    pub items: Vec<u64>,
}

/// An event of `watch-project`: the objects of each kind that are new or changed, the IDs of each kind that went, and
/// the whole list of the degraded states of the host.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Event {
    #[serde(flatten)]
    pub changed: Store,
    pub removed: Removed,
}

/// `list` with each object of `changed` in place of the object of the same ID, or at its place in ID order, and without
/// the objects of the IDs `removed`.
fn merge<T: Keyed>(list: &mut Vec<T>, changed: Vec<T>, removed: &[u64]) {
    for item in changed {
        match list.binary_search_by_key(&item.id(), Keyed::id) {
            Ok(at) => list[at] = item,
            Err(at) => list.insert(at, item),
        }
    }
    list.retain(|item| !removed.contains(&item.id()));
}

impl Store {
    /// Applies `event`: for each kind, its new and changed objects, then the IDs that went of that kind only, as the
    /// kinds share the IDs 1, 2, 3. An item that is done or dropped leaves the open items: a done item goes to `done`,
    /// and an item that is not done leaves `done`. The degraded states of the event replace those of the store.
    pub fn apply(&mut self, event: Event) {
        let Event { changed, removed } = event;
        let ids: Vec<u64> = changed.items.iter().map(|item| item.id).collect();
        let done: Vec<StoreItem> = changed
            .items
            .iter()
            .filter(|item| item.state == ItemState::Done)
            .cloned()
            .collect();

        merge(&mut self.persons, changed.persons, &removed.persons);
        merge(&mut self.rules, changed.rules, &removed.rules);
        merge(&mut self.threads, changed.threads, &removed.threads);
        merge(&mut self.held, changed.held, &removed.held);
        merge(&mut self.parleys, changed.parleys, &removed.parleys);
        merge(&mut self.asks, changed.asks, &removed.asks);
        merge(&mut self.items, changed.items, &removed.items);
        self.items
            .retain(|item| !matches!(item.state, ItemState::Done | ItemState::Dropped));
        self.done.retain(|item| !ids.contains(&item.id));
        merge(&mut self.done, done, &removed.items);
        self.degraded = changed.degraded;
    }
}

/// What a host gives for the store: the store, or why it does not serve it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Served {
    Store(Store),
    Unserved(Unserved),
}

/// Starts the watch of the store of `project`, which sends its reports to `reports`, and starts the host when none
/// listens. It reports the store after the reply and after each event, and no host, a start that failed or an error
/// only when it differs from the last state that it reported.
pub fn watch<M: From<Report<Link<Served>>> + Send + 'static>(
    env: Env,
    project: String,
    reports: Sender<M>,
) -> Watcher {
    Watcher::start(env, project, reports, host::watch_project, follow)
}

/// One watch of the store: it reports the store after the reply and after each event. A host that does not serve the
/// store is reported once, and the watch holds its connection until the host closes it, so that a restart of the host
/// gives a new `hello`. It gives the error that ends the watch, and breaks after the drop of the `Watcher`.
fn follow<M: From<Report<Link<Served>>>>(
    _: &Env,
    _: &str,
    mut connection: Connection,
    served: Served,
    outbox: &mut Outbox<M, Link<Served>>,
) -> ControlFlow<(), Error> {
    let mut store = match served {
        Served::Store(store) => store,
        Served::Unserved(unserved) => {
            outbox.send(Link::Watched(Served::Unserved(unserved)))?;

            loop {
                if let Err(error) = connection.event::<IgnoredAny>() {
                    return ControlFlow::Continue(error);
                }
            }
        }
    };

    loop {
        outbox.send(Link::Watched(Served::Store(store.clone())))?;

        match connection.event::<Event>() {
            Ok(event) => store.apply(event),
            Err(error) => return ControlFlow::Continue(error),
        }
    }
}

/// A kind that Orda writes on a rule: how an agent acts, or a fact of the project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WriteKind {
    Conduct,
    Domain,
}

impl WriteKind {
    /// The kind as the host writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            WriteKind::Conduct => "conduct",
            WriteKind::Domain => "domain",
        }
    }

    /// The other kind.
    pub fn other(self) -> WriteKind {
        match self {
            WriteKind::Conduct => WriteKind::Domain,
            WriteKind::Domain => WriteKind::Conduct,
        }
    }
}

impl From<RuleKind> for WriteKind {
    /// The kind to write for a rule of `kind`: a kind that Orda does not know is `conduct`.
    fn from(kind: RuleKind) -> WriteKind {
        match kind {
            RuleKind::Domain => WriteKind::Domain,
            RuleKind::Conduct | RuleKind::Unknown => WriteKind::Conduct,
        }
    }
}

/// A change of a rule that only the user makes, as the `action` of a `rule` request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum RuleChange {
    /// Make the open rule `id` decided.
    Decide { id: u64 },
    /// Make the rule `id` retired.
    Retire { id: u64 },
    /// Set the name, the kind and the value of the rule `id`.
    Edit {
        id: u64,
        name: String,
        kind: WriteKind,
        value: String,
    },
    /// Add a decided rule.
    Create {
        name: String,
        kind: WriteKind,
        value: String,
    },
    /// Remove the rule `id`.
    Delete { id: u64 },
}

/// A change of the store of the host, or a stop of an agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Approve or drop the held action with this ID.
    Held(u64, Decision),
    /// Mark the message out with this ID.
    Mark(u64, MessageMark),
    /// Change a rule.
    Rule(RuleChange),
    /// Set the work item `id` done or dropped.
    Item { id: u64, state: ItemEnd },
    /// Drop the parley `slug`.
    DropParley { slug: String },
    /// Stop the agent `target` as `cli`.
    Stop(Target),
    /// Add the person `name`.
    Person { name: String },
    /// Start a thread on `topic` with `persons`.
    Thread { topic: String, persons: Vec<u64> },
    /// Add the person `person` to the thread `id`.
    Join { id: u64, person: u64 },
    /// Make `changes` to the messages of the thread `thread`, in order.
    Messages { thread: u64, changes: Vec<Change> },
}

/// A change of a message of a thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Log `text` by `from` as a final message, at `at`, else now.
    Log {
        from: Author,
        at: Option<u64>,
        text: String,
    },
    /// Set the text of the message `message`, and its time and its author when they are given.
    Edit {
        message: u64,
        text: String,
        at: Option<u64>,
        from: Option<Author>,
    },
    /// Remove the message `message`.
    Delete { message: u64 },
}

/// The thread that a `thread add` of `project` started.
#[derive(Debug)]
pub struct AddedThread {
    pub project: String,
    pub thread: Thread,
}

/// The thread `thread` of `project`, whose messages changed.
#[derive(Debug)]
pub struct LoggedMessage {
    pub project: String,
    pub thread: u64,
}

/// Sends `request` to the host of `project`, and waits for its reply. An error goes to `sender` as a failed note. A
/// started thread goes to `sender` as an `AddedThread`, so that it opens, and another success sends nothing: the event
/// of the watch brings the change. The changes of messages each go, also after one fails, then their errors go as one
/// failed note, with ` · ` between them, and their thread as a `LoggedMessage`, so that it reads again.
pub fn send<M: From<Noted> + From<AddedThread> + From<LoggedMessage>>(
    env: &Env,
    project: String,
    request: Request,
    sender: &Sender<M>,
) {
    let error = match request {
        Request::Held(id, decision) => host::store::held(env, &project, id, decision).err(),
        Request::Mark(id, mark) => host::store::mark(env, &project, id, mark).err(),
        Request::Rule(change) => host::store::rule(env, &project, &change).err(),
        Request::Item { id, state } => host::store::set_item(env, &project, id, state).err(),
        Request::DropParley { slug } => host::store::drop_parley(env, &project, &slug).err(),
        Request::Stop(target) => host::stop(env, &project, host::CLI, &target).err(),
        Request::Person { name } => host::store::person_add(env, &project, &name).err(),
        Request::Thread { topic, persons } => {
            match host::store::thread_add(env, &project, &topic, &persons) {
                Ok(thread) => {
                    // The send fails only when the app ended, and then no one waits for the result.
                    let _ = sender.send(M::from(AddedThread { project, thread }));
                    return;
                }
                Err(error) => Some(error),
            }
        }
        Request::Join { id, person } => host::store::thread_join(env, &project, id, person).err(),
        Request::Messages { thread, changes } => {
            let errors: Vec<String> = changes
                .iter()
                .filter_map(|change| host::store::message(env, &project, thread, change).err())
                .map(|error| error.to_string())
                .collect();
            // The sends fail only when the app ended, and then no one waits for the result.
            if !errors.is_empty() {
                let _ = sender.send(M::from(Noted {
                    project: project.clone(),
                    note: Note::Failed(errors.join(" · ")),
                }));
            }
            let _ = sender.send(M::from(LoggedMessage { project, thread }));
            return;
        }
    };

    if let Some(error) = error {
        // The send fails only when the app ended, and then no one waits for the result.
        let _ = sender.send(M::from(Noted {
            project,
            note: Note::Failed(error.to_string()),
        }));
    }
}

/// The read of the thread `thread` of the project `project`: the thread and its messages, or the error of the read.
#[derive(Debug)]
pub struct ReadThread {
    pub project: String,
    pub thread: u64,
    pub read: Result<ThreadMessages, String>,
}

/// Reads the thread with the ID `id` of `project` on a thread of its own, and sends the read as a `ReadThread`, also
/// when it fails.
pub fn read<M: From<ReadThread> + Send + 'static>(
    env: Env,
    project: String,
    id: u64,
    sender: Sender<M>,
) {
    thread::spawn(move || {
        let read = host::read_thread(&env, &project, id).map_err(|error| error.to_string());
        // The send fails only when the app ended, and then no one waits for the result.
        let _ = sender.send(M::from(ReadThread {
            project,
            thread: id,
            read,
        }));
    });
}

/// The read of the done work items of the project `project`: the items, or the error of the read.
#[derive(Debug)]
pub struct ReadDone {
    pub project: String,
    pub read: Result<Vec<StoreItem>, String>,
}

/// Reads the done work items of `project` on a thread of its own, and sends the read as a `ReadDone`, also when it
/// fails. With no host, or a host that does not serve the store, there are none: home already shows it.
pub fn read_done<M: From<ReadDone> + Send + 'static>(env: Env, project: String, sender: Sender<M>) {
    thread::spawn(move || {
        let read = match host::store::done_items(&env, &project) {
            Err(Error::Absent | Error::Unserved(_)) => Ok(Vec::new()),
            read => read.map_err(|error| error.to_string()),
        };
        // The send fails only when the app ended, and then no one waits for the result.
        let _ = sender.send(M::from(ReadDone { project, read }));
    });
}
