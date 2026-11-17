//! The thread view, with the messages of a thread that a read gives, and the view of the source of a rule, with its
//! message from the read of the thread of the rule, each with the view that it goes back to.

use super::knowledge::{Knowledge, StoreView};
use super::note_walk::NoteView;
use super::read::Read;
use super::store::thread_title;
use super::{Model, Open, View};
use crate::project::{Message, Rule, Thread, ThreadMessages};

/// The view that the thread view goes back to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThreadAbove {
    Home,
    Knowledge(Knowledge),
    /// The walk on a person page, which shows the thread among the threads of its person.
    Note(Box<NoteView>),
}

/// The thread view: the thread `thread`, with its title from the store, and the read of its messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadView {
    pub above: ThreadAbove,
    pub thread: u64,
    pub title: String,
    pub read: Read<ThreadMessages>,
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
        })));

        Open::Thread(thread)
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
