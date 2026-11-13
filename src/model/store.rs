//! The store of the project in the model: the state of its watch, and the last thread that a read gave.

use super::Model;
use crate::project::{Store, ThreadMessages};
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
}
