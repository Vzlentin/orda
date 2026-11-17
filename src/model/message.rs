//! The messages that you log by hand in a thread: `t` for what you said, `r` for what a person of the thread said, the
//! field where you type it, and the read of the thread again once the host logged it.

use super::knowledge::StoreView;
use super::read::Read;
use super::reply::{Draft, To};
use super::thread::Purpose;
use super::{Model, Open};
use crate::project::Author;

/// The prompt of the field of a message that you said.
const YOU: &str = "you";

impl Model {
    /// Opens the field of a message of `from` in the thread `thread`, with `prompt`.
    pub(super) fn open_message(&mut self, thread: u64, from: Author, prompt: &str) {
        let to = To::Message { thread, from };
        self.draft = Some(Draft::new(to, prompt, String::new()));
    }

    /// `t` on the thread view: opens the field of a message that you said, with the prompt `you`. It does nothing
    /// elsewhere and while a list of persons is open.
    pub(super) fn said(&mut self) {
        if let Some(thread) = self.closed_thread().map(|view| view.thread) {
            self.open_message(thread, Author::User, YOU);
        }
    }

    /// `r` on the thread view: opens the field of a message that a person of the thread said, with his name as the
    /// prompt. A thread of several persons first opens the list of its persons to pick him, and a thread with no known
    /// person does nothing. It does nothing elsewhere and while a list of persons is open.
    pub fn reply(&mut self) {
        let Some(view) = self.closed_thread() else {
            return;
        };
        let thread = view.thread;
        let one = match self.persons_for(view, Purpose::Author).as_slice() {
            [] => return,
            [person] => Some((person.id, person.name.clone())),
            _ => None,
        };

        match one {
            Some((person, name)) => self.open_message(thread, Author::Person(person), &name),
            None => self.open_list(Purpose::Author),
        }
    }

    /// The end of the log of a message in the thread `thread` of `project`: while the thread view of that thread shows,
    /// it reads again, so that the message shows, and it gives that read.
    pub fn message_logged(&mut self, project: &str, thread: u64) -> Option<Open> {
        match self.shown_store(project)? {
            StoreView::Thread(view) if view.thread == thread => {
                view.read = Read::Reading;
                Some(Open::Thread(thread))
            }
            _ => None,
        }
    }
}
