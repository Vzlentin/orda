//! The store of the project that the host keeps: its persons, rules, terms, threads, parts and held actions, from the
//! `watch-project` of the host, and the thread that watches it, so that the watch blocks no key and no draw. Also the
//! requests that change the store or read a thread, and the search of the source of a rule, each on a thread of its own.

use std::fmt;
use std::ops::ControlFlow;
use std::sync::mpsc::Sender;
use std::thread;

use serde::{Deserialize, Serialize};

use crate::env::Env;
use crate::host::{self, Connection, Error};
use crate::model::agent::{Note, Noted};
use crate::watch::{Link, Outbox, Report, Watcher};

/// Who said or wrote something: a person, or the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "AuthorLine")]
pub enum Author {
    Person(u64),
    User,
}

/// An author as the host writes it: the ID of a person, or `"user"`.
#[derive(Deserialize)]
#[serde(untagged)]
enum AuthorLine {
    Id(u64),
    Text(String),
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleStatus {
    Open,
    Decided,
    Retired,
}

/// A rule of the project, with who said it and the message that is its source.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: u64,
    pub name: String,
    pub kind: RuleKind,
    pub value: String,
    pub status: RuleStatus,
    pub said_by: Author,
    pub source: u64,
    #[serde(default)]
    pub replaces: Option<u64>,
    pub at: u64,
    pub by: String,
}

/// The group of a rule that is not retired, in the order of the list of the rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuleGroup {
    DecidedConduct,
    DecidedDomain,
    Open,
}

impl Rule {
    /// Its group: the decided conduct rules, the decided domain rules, then the open rules. A retired rule has none.
    pub fn group(&self) -> Option<RuleGroup> {
        match (self.status, self.kind) {
            (RuleStatus::Decided, RuleKind::Conduct) => Some(RuleGroup::DecidedConduct),
            (RuleStatus::Decided, RuleKind::Domain) => Some(RuleGroup::DecidedDomain),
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

/// A day of the civil calendar in UTC. It shows as `YYYY-MM-DD`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    pub year: u64,
    /// From 1 for January to 12 for December.
    pub month: u64,
    pub day: u64,
}

impl Day {
    /// The day in UTC of the epoch milliseconds `at`.
    pub fn of(at: u64) -> Day {
        // The civil date of a count of days since 1970-01-01, in eras of 400 years that start on 1 March.
        let shifted = at / 86_400_000 + 719_468;
        let era = shifted / 146_097;
        let of_era = shifted % 146_097;
        let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let from_march = (5 * of_year + 2) / 153;
        let day = of_year - (153 * from_march + 2) / 5 + 1;
        let month = (from_march + 2) % 12 + 1;
        let year = era * 400 + year_of_era + u64::from(month <= 2);

        Day { year, month, day }
    }
}

impl fmt::Display for Day {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(
            formatter,
            "{:04}-{:02}-{:02}",
            self.year, self.month, self.day
        )
    }
}

/// A term of the project, its meaning and the words not to use for it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Term {
    pub id: u64,
    pub name: String,
    pub meaning: String,
    pub avoid: Vec<String>,
    pub said_by: Author,
    pub source: u64,
    pub at: u64,
    pub by: String,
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
    In,
    Out,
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
pub enum PartKind {
    Diagram,
    Table,
    Example,
    Widget,
}

/// A part of the vault that explains rules and terms.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Part {
    pub id: u64,
    pub kind: PartKind,
    pub path: String,
    pub rules: Vec<u64>,
    pub terms: Vec<u64>,
    pub checked: u64,
    pub stale: bool,
    pub by: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HeldState {
    Held,
    Approved,
    Dropped,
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

impl Keyed for Term {
    fn id(&self) -> u64 {
        self.id
    }
}

impl Keyed for ProjectThread {
    fn id(&self) -> u64 {
        self.thread.id
    }
}

impl Keyed for Part {
    fn id(&self) -> u64 {
        self.id
    }
}

impl Keyed for Held {
    fn id(&self) -> u64 {
        self.id
    }
}

/// The store of the project, each list in ID order: the reply of `watch-project`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Store {
    pub persons: Vec<Person>,
    pub rules: Vec<Rule>,
    pub terms: Vec<Term>,
    pub threads: Vec<ProjectThread>,
    pub parts: Vec<Part>,
    pub held: Vec<Held>,
}

/// The IDs of the objects of each kind that went.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Removed {
    pub persons: Vec<u64>,
    pub rules: Vec<u64>,
    pub terms: Vec<u64>,
    pub threads: Vec<u64>,
    pub parts: Vec<u64>,
    pub held: Vec<u64>,
}

/// An event of `watch-project`: the objects of each kind that are new or changed, and the IDs of each kind that went.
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
    /// kinds share the IDs 1, 2, 3.
    pub fn apply(&mut self, event: Event) {
        let Event { changed, removed } = event;

        merge(&mut self.persons, changed.persons, &removed.persons);
        merge(&mut self.rules, changed.rules, &removed.rules);
        merge(&mut self.terms, changed.terms, &removed.terms);
        merge(&mut self.threads, changed.threads, &removed.threads);
        merge(&mut self.parts, changed.parts, &removed.parts);
        merge(&mut self.held, changed.held, &removed.held);
    }
}

/// Starts the watch of the store of `project`, which sends its reports to `reports`. It reports the store after the
/// reply and after each event, and no host or an error only when it differs from the last state that it reported.
pub fn watch<M: From<Report<Link<Store>>> + Send + 'static>(
    env: Env,
    project: String,
    reports: Sender<M>,
) -> Watcher {
    Watcher::start(env, project, reports, host::watch_project, follow)
}

/// One watch of the store: it reports the store after the reply and after each event. It gives the error that ends
/// the watch, and breaks after the drop of the `Watcher`.
fn follow<M: From<Report<Link<Store>>>>(
    _: &Env,
    _: &str,
    mut connection: Connection,
    mut store: Store,
    outbox: &mut Outbox<M, Link<Store>>,
) -> ControlFlow<(), Error> {
    loop {
        outbox.send(Link::Watched(store.clone()))?;

        match connection.event::<Event>() {
            Ok(event) => store.apply(event),
            Err(error) => return ControlFlow::Continue(error),
        }
    }
}

/// A change of the store of the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// Approve or drop the held action with this ID.
    Held(u64, Decision),
    /// Mark the message out with this ID.
    Mark(u64, MessageMark),
}

/// Sends `request` to the host of `project` on a thread of its own. An error goes back as a failed note, and a success
/// sends nothing: the event of the watch brings the change.
pub fn send<M: From<Noted> + Send + 'static>(
    env: Env,
    project: String,
    request: Request,
    sender: Sender<M>,
) {
    thread::spawn(move || {
        let error = match request {
            Request::Held(id, decision) => host::held(&env, &project, id, decision).err(),
            Request::Mark(id, mark) => host::mark(&env, &project, id, mark).err(),
        };

        if let Some(error) = error {
            // The send fails only when the app ended, and then no one waits for the result.
            let _ = sender.send(M::from(Noted {
                project,
                note: Note::Failed(error.to_string()),
            }));
        }
    });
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

/// The source of a rule: the message, and the thread that has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub thread: Thread,
    pub message: Message,
}

/// The end of the search of the source of the rule `rule` of the project `project`: the message and its thread, none
/// when no thread has the message, or the error of a read.
#[derive(Debug)]
pub struct Search {
    pub project: String,
    pub rule: u64,
    pub found: Result<Option<Found>, String>,
}

/// Searches the message `message`, the source of the rule `rule`, in the threads `threads` of `project`, on a thread of
/// its own: it reads them one at a time, in their order, and stops at the first one that has the message, or at the
/// first read that fails. It sends the end as a `Search`.
pub fn find<M: From<Search> + Send + 'static>(
    env: Env,
    project: String,
    rule: u64,
    message: u64,
    threads: Vec<u64>,
    sender: Sender<M>,
) {
    thread::spawn(move || {
        let found = search(&env, &project, message, &threads);
        // The send fails only when the app ended, and then no one waits for the result.
        let _ = sender.send(M::from(Search {
            project,
            rule,
            found,
        }));
    });
}

/// The message `message` and its thread, from the first of `threads` of `project` whose read has it.
fn search(
    env: &Env,
    project: &str,
    message: u64,
    threads: &[u64],
) -> Result<Option<Found>, String> {
    for id in threads {
        let read = host::read_thread(env, project, *id).map_err(|error| error.to_string())?;

        if let Some(found) = read.messages.into_iter().find(|item| item.id == message) {
            return Ok(Some(Found {
                thread: read.thread,
                message: found,
            }));
        }
    }

    Ok(None)
}
