//! The store of the project in the model: the state of its watch, and the lines of home and of the page for the held
//! actions and the waits, with the keys that act on them.

use std::borrow::Cow;

use super::page::PageLine;
use super::{HomeKey, HomeLine, Mark, Model, View};
use crate::project::{
    Author, Decision, Held, HeldState, Message, MessageMark, MessageState, Person, Request, Rule,
    Store, Term, Thread,
};
use crate::watch::Link;

/// The watch of the store of the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    link: Link<Store>,
}

impl Default for Stored {
    fn default() -> Stored {
        Stored { link: Link::Absent }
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
}

/// A key that acts on a line of the store on home and on the page.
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

    /// The store, while it is watched.
    pub(super) fn watched_store(&self) -> Option<&Store> {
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
                .map(|held| StoreLine::Held(held, held.rule.and_then(|id| self.rule(id))))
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

    /// The lines of the store on the page: the held actions, the drafts, then the sent messages, each in their order.
    pub fn store_lines(&self) -> impl Iterator<Item = StoreLine<'_>> {
        self.held_lines()
            .chain(self.waits(MessageState::Draft).map(StoreLine::Draft))
            .chain(self.waits(MessageState::Sent).map(StoreLine::Sent))
    }

    /// The rule `id` of the store, while it is watched and has it.
    pub fn rule(&self, id: u64) -> Option<&Rule> {
        self.watched_store()?
            .rules
            .iter()
            .find(|rule| rule.id == id)
    }

    /// The term `id` of the store, while it is watched and has it.
    pub fn term(&self, id: u64) -> Option<&Term> {
        self.watched_store()?
            .terms
            .iter()
            .find(|term| term.id == id)
    }

    /// The persons of the store, while it is watched.
    pub fn persons(&self) -> &[Person] {
        self.watched_store().map_or(&[], |store| &store.persons)
    }

    /// The request of `key` on the line of the cursor of home or of the page: `y` approves a held action and marks a
    /// draft sent, `x` drops either, and `u` marks a sent message as a draft. It gives nothing on another line, while a
    /// list of the page is open, and in another view.
    pub fn store_key(&self, key: StoreKey) -> Option<Request> {
        let line = match &self.view {
            View::Home => match *self.home().get(self.home_cursor())? {
                HomeLine::Store(line) => line,
                HomeLine::Agent(_) | HomeLine::Run(_) | HomeLine::Todo(_) => return None,
            },
            View::Store(view) => match self.page_line(view.page()?)? {
                PageLine::Store(line) => line,
                PageLine::Rule(_) => return None,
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
