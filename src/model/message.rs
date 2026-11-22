//! The messages that you log by hand in a thread: `t` for what you said, `r` for what a person of the thread said, the
//! field where you type it, the whole thread as one file for the editor with `e`, and the read of the thread again once
//! the host changed its messages. Also the link to the image of the clipboard that `ctrl-v` pastes into the field.

pub mod file;

use file::ThreadFile;

use super::agent::Note;
use super::knowledge::StoreView;
use super::read::Read;
use super::reply::{Draft, To};
use super::thread::Purpose;
use super::{Model, Open};
use crate::project::{Author, Request};

/// The prompt of the field of a message that you said.
const YOU: &str = "you";

/// The hint of `ctrl-v` when the clipboard has no image.
const NO_IMAGE: &str = "no clipboard image";

/// The end of the read of the clipboard of `ctrl-v` in the field of a message of the thread `thread` of `project`: the
/// path in the vault of the image that it saved, such as `attachments/2026-11-13-134240.png`, none when the clipboard
/// has no image, or the error of a file.
#[derive(Debug)]
pub struct Pasted {
    pub project: String,
    pub thread: u64,
    pub result: Result<Option<String>, String>,
}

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

    /// `e` on the thread view, and `ctrl-e` in the field of a message: gives the thread as one file to open in the
    /// editor, with the text of the field as its last block. It gives nothing before the read of the thread came, while
    /// a list of persons is open, in another field and elsewhere.
    pub(super) fn thread_file(&mut self) -> Option<Open> {
        let typed = match &self.draft {
            Some(Draft {
                to: To::Message { from, .. },
                text,
                ..
            }) => Some((*from, text.clone())),
            Some(_) => return None,
            None => None,
        };
        let view = self.closed_thread()?;
        let read = view.read.ready()?;
        let file = ThreadFile::new(
            view.thread,
            &view.title,
            read,
            self.persons(),
            self.zone,
            typed,
        );

        Some(Open::ThreadFile(Box::new(file)))
    }

    /// The thread of the open field of a message, where `ctrl-v` pastes the image of the clipboard. Another field
    /// gives none.
    pub fn image_thread(&self) -> Option<u64> {
        match &self.draft {
            Some(Draft {
                to: To::Message { thread, .. },
                ..
            }) => Some(*thread),
            _ => None,
        }
    }

    /// Takes `pasted` while `project` is selected and the field of a message of its thread is open, and gives whether
    /// it took it: the link `[[<path>]]` to the saved image types at the end of the field, after a space when the text
    /// does not end with a space or a line break; no image gives the hint `no clipboard image`, and an error shows as
    /// a failure.
    pub fn pasted(&mut self, pasted: &Pasted) -> bool {
        if pasted.project != self.selected_host().name || self.image_thread() != Some(pasted.thread)
        {
            return false;
        }

        match &pasted.result {
            Ok(Some(path)) => {
                let text = self.draft.as_ref().map_or("", |draft| draft.text.as_str());
                let space = text
                    .chars()
                    .last()
                    .is_some_and(|last| !last.is_whitespace());
                let link = format!("{}[[{path}]]", if space { " " } else { "" });
                self.paste(&link);
            }
            Ok(None) => self.note = Some(Note::Hint(NO_IMAGE.to_owned())),
            Err(error) => self.note = Some(Note::Failed(error.clone())),
        }
        true
    }

    /// The end of the editor of `file`, with the saved text `saved` or the error of its editor or its read: once the
    /// file parses, the field of a message whose text it took closes, and it gives the changes of the messages, when
    /// there are any; else the error shows as a failure.
    pub fn thread_saved(
        &mut self,
        file: &ThreadFile,
        saved: Result<String, String>,
    ) -> Option<Request> {
        match saved.and_then(|saved| file.changes(&saved)) {
            Ok(changes) => {
                if matches!(
                    self.draft,
                    Some(Draft {
                        to: To::Message { .. },
                        ..
                    })
                ) {
                    self.draft = None;
                }
                let thread = file.thread;
                (!changes.is_empty()).then_some(Request::Messages { thread, changes })
            }
            Err(error) => {
                self.note = Some(Note::Failed(error));
                None
            }
        }
    }

    /// The end of the changes of the messages of the thread `thread` of `project`: while the thread view of that thread
    /// shows, it reads again, so that the changes show, and it gives that read.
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
