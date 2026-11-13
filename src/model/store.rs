//! The store of the project in the model: the state of its watch, the last thread that a read gave, and the lines of
//! home for the held actions and the waits, with the keys that act on them.

use std::borrow::Cow;

use super::{HomeKey, HomeLine, Mark, Model, View};
use crate::project::{
    Decision, Held, HeldState, Message, MessageMark, MessageState, Person, Request, Rule, Store,
    Thread, ThreadMessages,
};
use crate::watch::Link;

/// The watch of the store of the host, and the last thread that a read of the store gave, with its messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    link: Link<Store>,
    thread: Option<ThreadMessages>,
}

impl Default for Stored {
    fn default() -> Stored {
        Stored {
            link: Link::Absent,
            thread: None,
        }
    }
}

impl Stored {
    /// The error that ended the watch of the store.
    pub fn error(&self) -> Option<&str> {
        match &self.link {
            Link::Error(error) => Some(error),
            Link::Absent | Link::Watched(_) => None,
        }
    }
}

/// A message out that waits, with its thread and the persons of the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wait<'a> {
    pub message: &'a Message,
    pub thread: &'a Thread,
    pub persons: &'a [Person],
}

impl Wait<'_> {
    /// The names of the persons of its thread, joined with `, `, then ` · ` and its topic. A person that the store
    /// does not have is `person <id>`.
    pub fn title(&self) -> String {
        let names: Vec<Cow<str>> = self
            .thread
            .persons
            .iter()
            .map(|id| {
                self.persons
                    .iter()
                    .find(|person| person.id == *id)
                    .map_or_else(
                        || Cow::Owned(format!("person {id}")),
                        |person| Cow::Borrowed(person.name.as_str()),
                    )
            })
            .collect();

        format!("{} · {}", names.join(", "), self.thread.topic)
    }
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
}

/// A key that acts on a line of the store on home.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreKey {
    /// `y`: approve a held action, or mark a draft sent.
    Yes,
    /// `x`: drop a held action or a draft.
    Drop,
    /// `u`: mark a sent message as a draft again.
    Undo,
}

impl Model {
    /// The watch of the store of the host.
    pub fn store(&self) -> &Link<Store> {
        &self.stored.link
    }

    /// Takes the state of the watch of the store.
    pub fn set_store(&mut self, store: Link<Store>) {
        self.stored.link = store;
    }

    /// The last thread that a read gave, with its messages.
    pub fn thread(&self) -> Option<&ThreadMessages> {
        self.stored.thread.as_ref()
    }

    /// Takes the read of a thread of `project`. It ignores a read of another project, and gives whether it took it.
    pub fn read_thread(&mut self, project: &str, read: ThreadMessages) -> bool {
        if project != self.project().name {
            return false;
        }
        self.stored.thread = Some(read);

        true
    }

    /// The store, while it is watched.
    fn watched_store(&self) -> Option<&Store> {
        match &self.stored.link {
            Link::Watched(store) => Some(store),
            Link::Absent | Link::Error(_) => None,
        }
    }

    /// The lines of the held actions in the state `held`, in ID order.
    pub fn held_lines(&self) -> impl Iterator<Item = StoreLine<'_>> {
        self.watched_store().into_iter().flat_map(|store| {
            store
                .held
                .iter()
                .filter(|held| held.state == HeldState::Held)
                .map(|held| {
                    let rule = held
                        .rule
                        .and_then(|id| store.rules.iter().find(|rule| rule.id == id));
                    StoreLine::Held(held, rule)
                })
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

    /// The request of `key` on the line of the cursor of home: `y` approves a held action and marks a draft sent, `x`
    /// drops either, and `u` marks a sent message as a draft. It gives nothing on another line and outside home.
    pub fn store_key(&self, key: StoreKey) -> Option<Request> {
        let line = match &self.view {
            View::Home => match *self.home().get(self.home_cursor())? {
                HomeLine::Store(line) => line,
                HomeLine::Agent(_) | HomeLine::Run(_) | HomeLine::Todo(_) => return None,
            },
            View::Agent(_)
            | View::Library(_)
            | View::Map(_)
            | View::Parley(_)
            | View::New(_)
            | View::Preview(_) => return None,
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
            | (StoreLine::Sent(_), StoreKey::Yes | StoreKey::Drop) => None,
        }
    }
}
