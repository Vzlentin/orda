//! The store of the project in the model: the state of its watch, and the lines of home and of the page for the held
//! actions, the waits and the open rules, with the keys that act on them, on a contract of home and on a live agent,
//! the end of a contract that waits for the confirm, and the answer to the confirm.

use std::borrow::Cow;

use super::confirm::Confirming;
use super::page::PageLine;
use super::reply::Submit;
use super::{HomeKey, HomeLine, Mark, Model, View};
use crate::host::ParleyEnd;
use crate::project::{
    Author, Decision, Held, HeldState, Message, MessageMark, MessageState, Person, Request, Rule,
    RuleStatus, Store, Thread,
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

/// A key that acts on a line of the store on home and on the page, or on a contract of home.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreKey {
    /// `y`: approve a held action, or mark a draft sent.
    Yes,
    /// `d`: ask to end a contract as done.
    Done,
    /// `x`: drop a held action or a draft, or ask to end a contract as dropped.
    Drop,
    /// `u`: mark a sent message as a draft again.
    Undo,
}

impl Model {
    /// The watch of the store of the host.
    pub fn store(&self) -> &Link<Store> {
        &self.store
    }

    /// Takes the state of the watch of the store, with the cursor of home on its line, and gives the kurultais to stop, as
    /// `derive` says.
    pub fn set_store(&mut self, store: Link<Store>) -> Vec<String> {
        self.keep_cursor();
        self.store = store;
        self.derive()
    }

    /// The lines of the held actions in the state `held`, in ID order.
    pub fn held_lines(&self) -> impl Iterator<Item = StoreLine<'_>> {
        self.store.watched().into_iter().flat_map(|store| {
            store
                .held
                .iter()
                .filter(|held| held.state == HeldState::Held)
                .map(|held| StoreLine::Held(held, held.rule.and_then(|id| self.rule(id))))
        })
    }

    /// The open rules, in the order of the store, which is ID order.
    pub fn open_rules(&self) -> impl Iterator<Item = &Rule> {
        self.store.watched().into_iter().flat_map(|store| {
            store
                .rules
                .iter()
                .filter(|rule| rule.status == RuleStatus::Open)
        })
    }

    /// The waits in the state `state`, in thread ID order and oldest first in a thread.
    pub fn waits(&self, state: MessageState) -> impl Iterator<Item = Wait<'_>> {
        self.store.watched().into_iter().flat_map(move |store| {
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
        self.store
            .watched()?
            .rules
            .iter()
            .find(|rule| rule.id == id)
    }

    /// The persons of the store, while it is watched.
    pub fn persons(&self) -> &[Person] {
        self.store.watched().map_or(&[], |store| &store.persons)
    }

    /// The end of a contract, the land of a run or the stop of an agent that waits for `y`, while it waits.
    pub fn confirming(&self) -> Option<&Confirming> {
        self.confirming.as_ref()
    }

    /// The request of `key` on the line of the cursor of home or of the page: `y` approves a held action and marks a
    /// draft sent, `x` drops either, and `u` marks a sent message as a draft. On a contract of home, `d` and `x` make
    /// its end as done or as dropped wait for the confirm, and give no request. On the agent view and the map, `x` makes
    /// the stop of the live agent wait for the confirm, and gives no request. It gives nothing on another line, while
    /// a list of the page is open, and in another view.
    pub fn store_key(&mut self, key: StoreKey) -> Option<Request> {
        let line = match &self.view {
            View::Home => match *self.home().get(self.home_cursor())? {
                HomeLine::Store(line) => line,
                HomeLine::Contract(parley, _) => {
                    let end = match key {
                        StoreKey::Done => ParleyEnd::Done,
                        StoreKey::Drop => ParleyEnd::Dropped,
                        StoreKey::Yes | StoreKey::Undo => return None,
                    };
                    self.confirming = Some(Confirming::End(Ending {
                        slug: parley.slug.clone(),
                        title: parley.title.clone(),
                        end,
                    }));
                    return None;
                }
                HomeLine::Agent(_)
                | HomeLine::Run(_)
                | HomeLine::Starting(_)
                | HomeLine::Parley(_)
                | HomeLine::Ask(_)
                | HomeLine::Todo(_)
                | HomeLine::Rule(_)
                | HomeLine::Host(_) => return None,
            },
            View::Store(view) => match self.page_line(view.page()?)? {
                PageLine::Store(line) => line,
                PageLine::Rule(_) => return None,
            },
            View::Agent(_) | View::Map(_) => {
                if key == StoreKey::Drop {
                    self.confirming = self.stoppable().map(Confirming::Stop);
                }
                return None;
            }
            View::Library(_) | View::Log(_) | View::Parley(_) | View::New(_) | View::Preview(_) => {
                return None;
            }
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

    /// The answer to the confirm: on home, the agent view or the map, the end of the contract, the land of the run or
    /// the stop of the agent that waits, as `Confirming::answer` gives it when `yes`; else the delete of a rule that
    /// waits, as the request of `confirm_delete`. The end, the land, the stop or the delete no longer waits.
    pub fn confirm(&mut self, yes: bool) -> Option<Submit> {
        if matches!(self.view, View::Home | View::Agent(_) | View::Map(_))
            && let Some(confirming) = self.confirming.take()
        {
            return yes.then(|| confirming.answer());
        }

        self.confirm_delete(yes).map(Submit::Request)
    }
}

/// The end of a contract of home that waits for the confirm: its slug, its title, and the status that ends it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ending {
    pub slug: String,
    pub title: String,
    pub end: ParleyEnd,
}
