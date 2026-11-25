//! The store of the project in the model: the state of its watch, or why the host does not serve it, its open work
//! items, and the lines of home for the held actions, the waits and the open rules, with the keys that act on them, on
//! a card of the board, on a live agent and on a parley of home, and the answer to the confirm.

use std::borrow::Cow;

use super::confirm::Confirming;
use super::reply::Submit;
use super::{HomeKey, HomeLine, Mark, Model, View};
use crate::host::Unserved;
use crate::project::{
    Author, Decision, Held, HeldState, Message, MessageMark, MessageState, Person, Request, Rule,
    RuleStatus, Served, Store, StoreItem, Thread,
};
use crate::watch::Link;

/// A message out that waits, with its thread and the persons of the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wait<'a> {
    pub message: &'a Message,
    pub thread: &'a Thread,
    pub persons: &'a [Person],
}

impl Wait<'_> {
    /// The title of its thread, as `thread_title` gives it.
    pub fn title(&self) -> String {
        thread_title(self.thread, self.persons)
    }
}

/// The name of the person `id` of `persons`, or `person <id>` when `persons` does not have it.
pub fn person_name(id: u64, persons: &[Person]) -> Cow<'_, str> {
    persons.iter().find(|person| person.id == id).map_or_else(
        || Cow::Owned(format!("person {id}")),
        |person| Cow::Borrowed(person.name.as_str()),
    )
}

/// The name of `author`: `user`, or the name of a person as `person_name` gives it.
pub fn author_name(author: Author, persons: &[Person]) -> Cow<'_, str> {
    match author {
        Author::User => Cow::Borrowed("user"),
        Author::Person(id) => person_name(id, persons),
    }
}

/// The names of the persons of `thread`, joined with `, `, then ` · ` and its topic, such as `Sam · own brand`.
pub fn thread_title(thread: &Thread, persons: &[Person]) -> String {
    let names: Vec<Cow<str>> = thread
        .persons
        .iter()
        .map(|id| person_name(*id, persons))
        .collect();

    format!("{} · {}", names.join(", "), thread.topic)
}

/// A line of home from the store: a held action, a draft or a sent message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreLine<'a> {
    /// A held action in the state `held`, with the rule that it breaks when the store has it.
    Held(&'a Held, Option<&'a Rule>),
    Draft(Wait<'a>),
    Sent(Wait<'a>),
}

impl<'a> StoreLine<'a> {
    pub fn key(self) -> HomeKey {
        match self {
            StoreLine::Held(held, _) => HomeKey::Held(held.id),
            StoreLine::Draft(wait) | StoreLine::Sent(wait) => HomeKey::Message(wait.message.id),
        }
    }

    /// A held action and a draft need you. A sent message counts nowhere.
    pub fn mark(self) -> Mark {
        match self {
            StoreLine::Held(..) | StoreLine::Draft(_) => Mark::NeedsYou,
            StoreLine::Sent(_) => Mark::Stopped,
        }
    }

    pub fn what(self) -> &'static str {
        match self {
            StoreLine::Held(..) => "held",
            StoreLine::Draft(_) => "draft",
            StoreLine::Sent(_) => "sent",
        }
    }

    /// The command of a held action, or the persons and the topic of the thread of a wait.
    pub fn title(self) -> Cow<'a, str> {
        match self {
            StoreLine::Held(held, _) => Cow::Borrowed(&held.command),
            StoreLine::Draft(wait) | StoreLine::Sent(wait) => Cow::Owned(wait.title()),
        }
    }

    /// Since when it is, in epoch milliseconds: the time of a held action, or of the message of a draft or a sent
    /// message.
    pub fn since(self) -> Option<u64> {
        match self {
            StoreLine::Held(held, _) => Some(held.at),
            StoreLine::Draft(wait) | StoreLine::Sent(wait) => Some(wait.message.at),
        }
    }
}

/// A key that acts on a line of the store on home, or on a card of the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreKey {
    /// `y`: approve a held action, or mark a draft sent.
    Yes,
    /// `d`: ask to set a work item of the board done.
    Done,
    /// `x`: drop a held action or a draft, or ask to drop a work item of the board.
    Drop,
    /// `u`: mark a sent message as a draft again.
    Undo,
}

impl Model {
    /// The watch of the store of the host.
    pub fn store(&self) -> &Link<Served> {
        &self.store
    }

    /// The store, while it is watched and the host serves it.
    pub fn watched_store(&self) -> Option<&Store> {
        match self.store.watched()? {
            Served::Store(store) => Some(store),
            Served::Unserved(_) => None,
        }
    }

    /// Why the host does not serve the store, while the watch knows it.
    pub fn unserved(&self) -> Option<Unserved> {
        match self.store.watched()? {
            Served::Unserved(unserved) => Some(*unserved),
            Served::Store(_) => None,
        }
    }

    /// Takes the state of the watch of the store, with the cursor of home on its line, learns the titles of a watched
    /// store (see `Titles`), and gives the envoys to stop, as `derive` says.
    pub fn set_store(&mut self, store: Link<Served>) -> Vec<String> {
        self.keep_cursor();
        if let Some(Served::Store(watched)) = store.watched() {
            self.titles.learn(watched);
        }
        self.store = store;
        self.derive()
    }

    /// The lines of the held actions in the state `held`, in ID order.
    pub fn held_lines(&self) -> impl Iterator<Item = StoreLine<'_>> {
        self.watched_store().into_iter().flat_map(|store| {
            store
                .held
                .iter()
                .filter(|held| held.state == HeldState::Held)
                .map(|held| StoreLine::Held(held, held.rule.and_then(|id| self.rule(id))))
        })
    }

    /// The open rules, in the order of the store, which is ID order.
    pub fn open_rules(&self) -> impl Iterator<Item = &Rule> {
        self.watched_store().into_iter().flat_map(|store| {
            store
                .rules
                .iter()
                .filter(|rule| rule.status == RuleStatus::Open)
        })
    }

    /// The waits in the state `state`, in thread ID order and oldest first in a thread.
    pub fn waits(&self, state: MessageState) -> impl Iterator<Item = Wait<'_>> {
        self.watched_store().into_iter().flat_map(move |store| {
            store.threads.iter().flat_map(move |thread| {
                thread
                    .waits
                    .iter()
                    .filter(move |message| message.state == state)
                    .map(move |message| Wait {
                        message,
                        thread: &thread.thread,
                        persons: &store.persons,
                    })
            })
        })
    }

    /// The rule `id` of the store, while it is watched and has it.
    pub fn rule(&self, id: u64) -> Option<&Rule> {
        self.watched_store()?
            .rules
            .iter()
            .find(|rule| rule.id == id)
    }

    /// The open work items of the store, in ID order, while it is watched.
    pub fn store_items(&self) -> &[StoreItem] {
        self.watched_store().map_or(&[], |store| &store.items)
    }

    /// The persons of the store, while it is watched.
    pub fn persons(&self) -> &[Person] {
        self.watched_store().map_or(&[], |store| &store.persons)
    }

    /// The end of a work item, the land of a run, the stop of an agent, the drop of a parley or the delete of a rule
    /// that waits for `y`, while it waits.
    pub fn confirming(&self) -> Option<&Confirming> {
        self.confirming.as_ref()
    }

    /// The request of `key` on the line of the cursor of home: `y` approves a held action and marks a
    /// draft sent, `x` drops either, and `u` marks a sent message as a draft. On a card of the board, `d` and `x` make
    /// the end of its work item wait for the confirm, as `board_key` says, and give no request. On the agent view and
    /// the map, `x` makes the stop of the live agent wait for the confirm, and gives no request. On a parley of home that
    /// `droppable` gives, `x` makes its drop wait for the confirm, and gives no request. It gives nothing on another
    /// line and in another view.
    pub fn store_key(&mut self, key: StoreKey) -> Option<Request> {
        let line = match &self.view {
            View::Home => match *self.home().get(self.home_cursor())? {
                HomeLine::Store(line) => line,
                HomeLine::Agent(_) | HomeLine::Parley(_) => {
                    if key == StoreKey::Drop {
                        self.confirming = self.droppable().map(Confirming::Drop);
                    }
                    return None;
                }
                HomeLine::Run(_)
                | HomeLine::Starting(_)
                | HomeLine::Ask(_)
                | HomeLine::Item(_)
                | HomeLine::Rule(_)
                | HomeLine::Host(_)
                | HomeLine::Vault(_) => return None,
            },
            View::Agent(_) | View::Map(_) => {
                if key == StoreKey::Drop {
                    self.confirming = self.stoppable().map(Confirming::Stop);
                }
                return None;
            }
            View::Board(_) => {
                self.board_key(key);
                return None;
            }
            View::Library(_)
            | View::Log(_)
            | View::Parley(_)
            | View::New(_)
            | View::Preview(_)
            | View::Store(_) => return None,
        };

        match (line, key) {
            (StoreLine::Held(held, _), StoreKey::Yes) => {
                Some(Request::Held(held.id, Decision::Approve))
            }
            (StoreLine::Held(held, _), StoreKey::Drop) => {
                Some(Request::Held(held.id, Decision::Drop))
            }
            (StoreLine::Draft(wait), StoreKey::Yes) => {
                Some(Request::Mark(wait.message.id, MessageMark::Sent))
            }
            (StoreLine::Draft(wait), StoreKey::Drop) => {
                Some(Request::Mark(wait.message.id, MessageMark::Dropped))
            }
            (StoreLine::Sent(wait), StoreKey::Undo) => {
                Some(Request::Mark(wait.message.id, MessageMark::Draft))
            }
            (StoreLine::Held(..), StoreKey::Undo)
            | (StoreLine::Draft(_), StoreKey::Undo)
            | (StoreLine::Sent(_), StoreKey::Yes | StoreKey::Drop)
            | (_, StoreKey::Done) => None,
        }
    }

    /// The answer to the confirm: the end of the work item, the land of the run, the stop of the agent, the drop of the
    /// parley or the delete of the rule that waits, as `Confirming::answer` gives it when `yes`. It no longer waits.
    pub fn confirm(&mut self, yes: bool) -> Option<Submit> {
        let confirming = self.confirming.take()?;

        yes.then(|| confirming.answer())
    }
}
