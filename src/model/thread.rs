//! The thread view, with the messages of a thread that a read gives, the list of `+` of the persons to add to it, and
//! the open of a thread that a `thread add` started; and the view of the source of a rule, with its message from the
//! read of the thread of the rule, each with the view that it goes back to.

use super::agent::Note;
use super::knowledge::{Knowledge, StoreView};
use super::map::Move;
use super::note_walk::NoteView;
use super::read::Read;
use super::store::thread_title;
use super::{Model, Open, View, step};
use crate::project::{Message, Person, Rule, Thread, ThreadMessages};

/// The hint of `+` on a thread that has every person of the store.
const NO_PERSON: &str = "no person to add";

/// The view that the thread view goes back to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThreadAbove {
    Home,
    Knowledge(Knowledge),
    /// The walk on a person page, which shows the thread among the threads of its person.
    Note(Box<NoteView>),
}

/// The thread view: the thread `thread`, with its title from the store, the read of its messages, and the list of `+`
/// while it is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadView {
    pub above: ThreadAbove,
    pub thread: u64,
    pub title: String,
    pub read: Read<ThreadMessages>,
    pub joining: Option<Joining>,
}

/// The list of `+` of the thread view, with the ID of the person of its cursor: none until an arrow moves it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Joining {
    pub cursor: Option<u64>,
}

/// The view of the source `source` of the rule named `name`, with the knowledge screen that it goes back to, the thread of
/// the source when the rule has one, and the read of its message: the message, or none when the rule has no thread or
/// its thread does not have it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceView {
    pub knowledge: Knowledge,
    pub name: String,
    pub source: u64,
    pub thread: Option<u64>,
    pub read: Read<Option<Message>>,
}

impl Model {
    /// The title of `thread` with the persons of the store.
    pub(super) fn thread_title(&self, thread: &Thread) -> String {
        thread_title(thread, self.persons())
    }

    /// Opens the thread view of the thread `thread` with `title`, above `above`, and gives its read.
    pub(super) fn open_thread(&mut self, above: ThreadAbove, thread: u64, title: String) -> Open {
        self.view = View::Store(Box::new(StoreView::Thread(ThreadView {
            above,
            thread,
            title,
            read: Read::Reading,
            joining: None,
        })));

        Open::Thread(thread)
    }

    /// Opens the thread view of `thread`, which a `thread add` of `project` started, and gives its read. It opens it
    /// only while the knowledge screen or the walk of that project shows with no draft and no confirm, above that view.
    pub fn added_thread(&mut self, project: &str, thread: &Thread) -> Option<Open> {
        if self.draft.is_some() || self.confirming.is_some() {
            return None;
        }
        let above = match self.shown_store(project)? {
            StoreView::Knowledge(knowledge) => ThreadAbove::Knowledge(knowledge.clone()),
            StoreView::Note(walk) => ThreadAbove::Note(Box::new(walk.clone())),
            StoreView::Thread(_) | StoreView::Source(_) | StoreView::Breaks(_) => return None,
        };
        let title = self.thread_title(thread);

        Some(self.open_thread(above, thread.id, title))
    }

    /// `+`: on the chain of a map before a run, opens the list of the workflows to add, as `open_adding` says, and on
    /// the thread view, the list of the persons to add, as `open_join` says. It does nothing elsewhere.
    pub fn add(&mut self) {
        match &self.view {
            View::Preview(_) => self.open_adding(),
            View::Store(_) => self.open_join(),
            _ => {}
        }
    }

    /// The thread view, while it is the view.
    fn thread_view(&self) -> Option<&ThreadView> {
        match &self.view {
            View::Store(view) => view.thread(),
            _ => None,
        }
    }

    fn thread_view_mut(&mut self) -> Option<&mut ThreadView> {
        match &mut self.view {
            View::Store(view) => view.thread_mut(),
            _ => None,
        }
    }

    /// The persons of the store that the thread of `view` does not have, in the order of the people. The persons of the
    /// thread are those of the store, else those of its read, before the store has the thread.
    fn joinable(&self, view: &ThreadView) -> Vec<&Person> {
        let stored = self.store.watched().and_then(|store| {
            store
                .threads
                .iter()
                .find(|thread| thread.thread.id == view.thread)
                .map(|thread| &thread.thread.persons)
        });
        let read = match &view.read {
            Read::Ready(read) => Some(&read.thread.persons),
            Read::Reading | Read::Failed(_) => None,
        };
        let persons = stored.or(read);

        self.people()
            .map(|line| line.person)
            .filter(|person| persons.is_none_or(|persons| !persons.contains(&person.id)))
            .collect()
    }

    /// The list of `+` of `view` while it is open: the persons to add, and the index of its cursor among them, on the
    /// first one when its person is not in the list.
    pub fn join_list(&self, view: &ThreadView) -> Option<(Vec<&Person>, usize)> {
        let cursor = view.joining.as_ref()?.cursor;
        let persons = self.joinable(view);
        let at = persons
            .iter()
            .position(|person| Some(person.id) == cursor)
            .unwrap_or(0);

        Some((persons, at))
    }

    /// `+` on the thread view: opens the list of the persons to add to its thread, with the cursor on the first one. A
    /// thread that has every person gives a hint. It does nothing elsewhere and while the list is open.
    fn open_join(&mut self) {
        let Some(view) = self.thread_view().filter(|view| view.joining.is_none()) else {
            return;
        };

        if self.joinable(view).is_empty() {
            self.note = Some(Note::Hint(NO_PERSON.to_owned()));
        } else if let Some(view) = self.thread_view_mut() {
            view.joining = Some(Joining::default());
        }
    }

    /// The arrows on the thread view: move the cursor of the list of `+` to the person above or below, if there is one.
    pub(super) fn move_join(&mut self, to: Move) {
        let Some(person) = self
            .thread_view()
            .and_then(|view| self.join_list(view))
            .and_then(|(persons, at)| {
                step(at, to)
                    .and_then(|at| persons.get(at))
                    .map(|person| person.id)
            })
        else {
            return;
        };

        if let Some(joining) = self
            .thread_view_mut()
            .and_then(|view| view.joining.as_mut())
        {
            joining.cursor = Some(person);
        }
    }

    /// `enter` on the thread view: closes the list of `+`, and gives the add of the person of its cursor to the thread.
    /// The event of the store brings the change. It gives nothing while the list is closed.
    pub(super) fn join(&mut self) -> Option<Open> {
        let (persons, at) = self.join_list(self.thread_view()?)?;
        let person = persons.get(at).map(|person| person.id);
        let view = self.thread_view_mut()?;
        view.joining = None;

        Some(Open::Join {
            id: view.thread,
            person: person?,
        })
    }

    /// Opens the view of the source of `rule` above `knowledge`, and gives the read of the thread of the rule. A rule with a
    /// source and no thread opens the view with no message and gives nothing, and a rule with no source opens nothing.
    pub(super) fn open_source(&mut self, knowledge: Knowledge, rule: &Rule) -> Option<Open> {
        let source = rule.source?;
        let read = match rule.thread {
            Some(_) => Read::Reading,
            None => Read::Ready(Box::new(None)),
        };

        self.view = View::Store(Box::new(StoreView::Source(SourceView {
            knowledge,
            name: rule.name.clone(),
            source,
            thread: rule.thread,
            read,
        })));
        rule.thread.map(Open::Thread)
    }

    /// The view of the store that shows, while `project` is the selected project.
    fn shown_store(&mut self, project: &str) -> Option<&mut StoreView> {
        if project != self.project().name {
            return None;
        }
        let View::Store(view) = &mut self.view else {
            return None;
        };

        Some(view.as_mut())
    }

    /// Takes the read of the thread `thread` of `project`: its messages, or its error. It takes it only while the
    /// thread view of that thread, or the view of a source in that thread, shows and reads, and gives whether it took
    /// it. The view of a source keeps only its message.
    pub fn read_thread(
        &mut self,
        project: &str,
        thread: u64,
        read: Result<ThreadMessages, String>,
    ) -> bool {
        match self.shown_store(project) {
            Some(StoreView::Thread(view))
                if view.thread == thread && view.read == Read::Reading =>
            {
                view.read = Read::from(read);
            }
            Some(StoreView::Source(view))
                if view.thread == Some(thread) && view.read == Read::Reading =>
            {
                let source = view.source;
                view.read = Read::from(read.map(|read| {
                    read.messages
                        .into_iter()
                        .find(|message| message.id == source)
                }));
            }
            _ => return false,
        }

        true
    }
}
