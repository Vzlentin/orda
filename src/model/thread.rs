//! The thread view, with the messages of a thread that a read gives, and the view of the source of a rule, with the
//! message that a search of the threads gives.

use super::page::{Page, StoreView};
use super::read::Read;
use super::store::thread_title;
use super::{Model, Open, View};
use crate::project::{Message, Rule, Thread, ThreadMessages};

/// The view that the thread view goes back to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThreadAbove {
    Home,
    Page(Page),
}

/// The thread view: the thread `thread`, with its title from the store, and the read of its messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadView {
    pub above: ThreadAbove,
    pub thread: u64,
    pub title: String,
    pub read: Read<ThreadMessages>,
}

/// The view of the source `source` of the rule `rule` named `name`, with the page that it goes back to, and the search
/// of its message: the message, or none when no thread has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceView {
    pub page: Page,
    pub rule: u64,
    pub name: String,
    pub source: u64,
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

    /// Opens the view of the source of `rule` above `page`, and gives its search: the threads of the store that have a
    /// last message, the newest first. It opens nothing for a rule with no source.
    pub(super) fn open_source(&mut self, page: Page, rule: &Rule) -> Option<Open> {
        let source = rule.source?;
        let threads = self
            .threads()
            .into_iter()
            .filter(|thread| thread.thread.last.is_some())
            .map(|thread| thread.thread.id)
            .collect();
        let open = Open::Source {
            rule: rule.id,
            message: source,
            threads,
        };

        self.view = View::Store(Box::new(StoreView::Source(SourceView {
            page,
            rule: rule.id,
            name: rule.name.clone(),
            source,
            read: Read::Reading,
        })));
        Some(open)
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
    /// thread view of that thread shows and reads, and gives whether it took it.
    pub fn read_thread(
        &mut self,
        project: &str,
        thread: u64,
        read: Result<ThreadMessages, String>,
    ) -> bool {
        let Some(StoreView::Thread(view)) = self.shown_store(project) else {
            return false;
        };
        if view.thread != thread || view.read != Read::Reading {
            return false;
        }

        view.read = Read::from(read);
        true
    }

    /// Takes the end of the search of the source of the rule `rule` of `project`. It takes it only while the view of
    /// the source of that rule shows and searches, and gives whether it took it.
    pub fn found(
        &mut self,
        project: &str,
        rule: u64,
        found: Result<Option<Message>, String>,
    ) -> bool {
        let Some(StoreView::Source(view)) = self.shown_store(project) else {
            return false;
        };
        if view.rule != rule || view.read != Read::Reading {
            return false;
        }

        view.read = Read::from(found);
        true
    }
}
