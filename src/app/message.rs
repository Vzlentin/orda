//! What the threads of the app send to it: the message of each read, watch, answer, create and end of a step.

use crate::agents::Update;
use crate::answer::{Heard, Unsent};
use crate::edit::Edited;
use crate::hosts::Created;
use crate::model::agent::Noted;
use crate::model::message::Pasted;
use crate::pi::Looked;
use crate::preview::{Outlined, Previewed, Ran};
use crate::project::{AddedThread, LoggedMessage, ReadDone, ReadThread, Served};
use crate::runs::{Logged, Opened, Read};
use crate::start::Started;
use crate::vault::{Checked, Tracked};
use crate::watch::{Link, Report};

/// What the threads of the app send to it.
#[derive(Debug)]
pub enum Message {
    /// A read of the runs.
    Read(Read),
    /// An update of the watch of the tree.
    Agents(Report<Update>),
    /// A state of the watch of the store.
    Store(Report<Link<Served>>),
    /// The read of a thread of the store.
    Thread(ReadThread),
    /// The read of the done work items of the board.
    Done(ReadDone),
    /// A read of the map of a run.
    Map(Opened),
    /// A read of a log of a run.
    Log(Logged),
    /// What the host says of the agent of the agent view.
    Look(Looked),
    /// A note for the key line, such as the error of an `o` or of an editor.
    Note(Noted),
    /// What the watch of the envoy of the parley view says.
    Heard(Heard),
    /// The failure of the send of an answer.
    Unsent(Unsent),
    /// The end of a start from the new screen.
    Started(Started),
    /// The workflows of the new screen.
    Outline(Outlined),
    /// The read of a map before a run.
    Preview(Previewed),
    /// The end of the start of a run from a map before the run.
    Ran(Ran),
    /// A change of a prompt or a script of a map before a run by the editor.
    Edited(Edited),
    /// The end of a Git step of the folder of a project.
    Git(Tracked),
    /// The end of a check of the structure of the vault of a project.
    Checked(Checked),
    /// A thread that a `thread add` started.
    Added(AddedThread),
    /// A thread where a `message log` added a message.
    Said(LoggedMessage),
    /// The end of the read of the clipboard of `ctrl-v`.
    Pasted(Pasted),
    /// The end of the create of the host of the current directory.
    Created(Result<Created, String>),
}

impl From<Result<Created, String>> for Message {
    fn from(created: Result<Created, String>) -> Message {
        Message::Created(created)
    }
}

impl From<Pasted> for Message {
    fn from(pasted: Pasted) -> Message {
        Message::Pasted(pasted)
    }
}

impl From<LoggedMessage> for Message {
    fn from(logged: LoggedMessage) -> Message {
        Message::Said(logged)
    }
}

impl From<AddedThread> for Message {
    fn from(added: AddedThread) -> Message {
        Message::Added(added)
    }
}

impl From<Checked> for Message {
    fn from(checked: Checked) -> Message {
        Message::Checked(checked)
    }
}

impl From<Tracked> for Message {
    fn from(tracked: Tracked) -> Message {
        Message::Git(tracked)
    }
}

impl From<Edited> for Message {
    fn from(edited: Edited) -> Message {
        Message::Edited(edited)
    }
}

impl From<Outlined> for Message {
    fn from(outlined: Outlined) -> Message {
        Message::Outline(outlined)
    }
}

impl From<Previewed> for Message {
    fn from(previewed: Previewed) -> Message {
        Message::Preview(previewed)
    }
}

impl From<Ran> for Message {
    fn from(ran: Ran) -> Message {
        Message::Ran(ran)
    }
}

impl From<Started> for Message {
    fn from(started: Started) -> Message {
        Message::Started(started)
    }
}

impl From<Looked> for Message {
    fn from(looked: Looked) -> Message {
        Message::Look(looked)
    }
}

impl From<Noted> for Message {
    fn from(noted: Noted) -> Message {
        Message::Note(noted)
    }
}

impl From<Heard> for Message {
    fn from(heard: Heard) -> Message {
        Message::Heard(heard)
    }
}

impl From<Unsent> for Message {
    fn from(unsent: Unsent) -> Message {
        Message::Unsent(unsent)
    }
}

impl From<Read> for Message {
    fn from(read: Read) -> Message {
        Message::Read(read)
    }
}

impl From<Logged> for Message {
    fn from(logged: Logged) -> Message {
        Message::Log(logged)
    }
}

impl From<Opened> for Message {
    fn from(opened: Opened) -> Message {
        Message::Map(opened)
    }
}

impl From<Report<Link<Served>>> for Message {
    fn from(report: Report<Link<Served>>) -> Message {
        Message::Store(report)
    }
}

impl From<ReadDone> for Message {
    fn from(read: ReadDone) -> Message {
        Message::Done(read)
    }
}

impl From<ReadThread> for Message {
    fn from(read: ReadThread) -> Message {
        Message::Thread(read)
    }
}

impl From<Report<Update>> for Message {
    fn from(report: Report<Update>) -> Message {
        Message::Agents(report)
    }
}
