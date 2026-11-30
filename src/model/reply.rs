//! The answers that Orda sends: to an agent with `input`, to a waiting run with `workflows resume`, or to an ask of the
//! store. The draft line where you type one, the model of a role of a map before a run, the edit field of a rule, of a
//! new person, of the topic of a new thread or of a message of a thread, and what `enter` on it gives: a reply, a write
//! into the store, an open, a change of the store, or a note of the vault.

use super::agent::Target;
use super::parley::{ParleyState, Sent, ViewSize};
use super::{Answers, Model, Open, Place, View};
use crate::host::{AskAnswer, AskRef};
use crate::project::{Author, Change, Request, WriteKind};

/// The prompt of the draft of an answer to khan.
const KHAN: &str = "khan";

/// The prompt of the draft of an answer to a waiting run with no question.
const ANSWER: &str = "answer";

/// Who takes an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Recipient {
    /// An agent, which takes it with `input`.
    Agent(Target),
    /// The waiting run with this ID, which takes it with `workflows resume`.
    Run(String),
}

/// An answer to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub to: Recipient,
    pub text: String,
}

/// What the draft line is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum To {
    /// An answer to this recipient.
    Answer(Recipient),
    /// An answer in own words to this ask of the parley view.
    Ask(AskRef),
    /// The model of `role` on the map before a run `id`.
    Role { id: u64, role: String },
    /// The edit field of the rule `id` of the kind `kind`, or of a new rule with no `id`.
    Rule { id: Option<u64>, kind: WriteKind },
    /// The edit field of the name of a new person.
    Person,
    /// The edit field of the topic of a new thread with the person `person`.
    Thread { person: u64 },
    /// The field of a message of `from` in the thread `thread`, which keeps the line breaks of a paste.
    Message { thread: u64, from: Author },
}

impl To {
    /// Whether the field of this recipient keeps the line breaks of its text: only the field of a message does.
    pub fn keeps_breaks(&self) -> bool {
        matches!(self, To::Message { .. })
    }
}

/// The draft line: what it is for, the prompt before it, and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub to: To,
    pub prompt: String,
    pub text: String,
}

impl Draft {
    pub(super) fn new(to: To, prompt: &str, text: String) -> Draft {
        Draft {
            to,
            prompt: prompt.to_owned(),
            text,
        }
    }

    /// The draft of the model of `role` on the map before a run `id`, with `role` as its prompt.
    pub(super) fn role(id: u64, role: &str, text: String) -> Draft {
        Draft {
            to: To::Role {
                id,
                role: role.to_owned(),
            },
            prompt: role.to_owned(),
            text,
        }
    }

    /// The edit field of the rule `id`, or of a new rule with no `id`, of the kind `kind`, with the kind as its prompt.
    pub(super) fn rule(id: Option<u64>, kind: WriteKind, text: String) -> Draft {
        Draft {
            to: To::Rule { id, kind },
            prompt: kind.as_str().to_owned(),
            text,
        }
    }
}

/// What `enter` on the draft line or `y` on a confirm gives: an answer to send, the answer of the user to an ask of the
/// store for the envoy `to`, what to open, such as the write of the model of a role or the land of a run, a change
/// of the store, or the note of the vault of a link of the parley view, by its name. `Requests` go in order on one job
/// of the queue, and each one goes only after the one before it succeeded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Submit {
    Reply(Reply),
    Answer { to: Recipient, answer: AskAnswer },
    Open(Open),
    Request(Request),
    Requests(Vec<Request>),
    Vault(String),
}

impl Model {
    /// The draft line, while it is open.
    pub fn draft(&self) -> Option<&Draft> {
        self.draft.as_ref()
    }

    /// `t` on home: on a waiting run, it opens a draft with its question as the prompt, and on an idle khan, a draft
    /// with the prompt `khan`. On a parley and on an ask, it opens as `enter` does. It does nothing on another line
    /// and while a draft is open. On the thread view, it opens the field of a message that you said (see `said`), and
    /// elsewhere it does nothing.
    pub fn answer(&mut self) -> Option<Open> {
        if self.draft.is_some() {
            return None;
        }
        if self.view != View::Home {
            self.said();
            return None;
        }

        let draft = match self.home().get(self.home_cursor())?.answers()? {
            Answers::Run(run) => {
                let prompt = match &run.place {
                    Place::Question(ask) => ask.line(),
                    Place::Steps(_) | Place::NotOnMain(_) | Place::ItemDone(_) | Place::Status => {
                        ANSWER
                    }
                };
                let to = To::Answer(Recipient::Run(run.id.clone()));
                Draft::new(to, prompt, String::new())
            }
            Answers::Khan(agent) => {
                let to = To::Answer(Recipient::Agent(Target::Handle(agent.id.clone())));
                Draft::new(to, KHAN, String::new())
            }
            Answers::Open => return self.open(),
        };
        self.draft = Some(draft);

        None
    }

    /// `enter` on the draft line: it closes the draft, and gives the answer to send. A draft of an answer, of a new
    /// person or of a message whose text is blank sends nothing and stays open, and in the parley view a draft sends
    /// only while the agent waits. The draft of a model closes, and gives the write of the model of its role (see
    /// `set_role`), the edit field of a rule gives its change (see `submit_rule`), the edit field of a new person its
    /// `person add`, and the edit field of a topic its `thread add` (see `submit_thread`), and the field of a message
    /// its `message log`. A draft in the parley view marks the answer as sent in your own words, and makes the agent
    /// busy: the draft of an ask gives its write (see `submit_own`), and another draft goes to the envoy, and ends
    /// with the line of `size`, the room of the view. With no draft, it is `enter` in the parley view (see
    /// `parley_enter`).
    pub fn submit(&mut self, size: ViewSize) -> Option<Submit> {
        let Some(draft) = self.draft.as_ref() else {
            return self.parley_enter();
        };
        let waits = match &self.view {
            View::Parley(view) => view.state == ParleyState::Idle,
            _ => true,
        };

        if matches!(
            draft.to,
            To::Answer(_) | To::Ask(_) | To::Person | To::Message { .. }
        ) && (draft.text.trim().is_empty() || !waits)
        {
            return None;
        }
        let draft = self.draft.take()?;

        match draft.to {
            To::Answer(to) => match &mut self.view {
                View::Parley(parley) => parley
                    .send(Sent::Own(draft.text.clone()), &draft.text, size)
                    .map(Submit::Reply),
                _ => Some(Submit::Reply(Reply {
                    to,
                    text: draft.text,
                })),
            },
            To::Ask(ask) => self.submit_own(ask, draft.text),
            To::Role { id, role } => self.set_role(id, role, &draft.text).map(Submit::Open),
            To::Rule { id, kind } => self.submit_rule(id, kind, &draft.text).map(Submit::Request),
            To::Person => Some(Submit::Request(Request::Person {
                name: draft.text.trim().to_owned(),
            })),
            To::Thread { person } => self.submit_thread(person, &draft.text).map(Submit::Request),
            To::Message { thread, from } => Some(Submit::Request(Request::Messages {
                thread,
                changes: vec![Change::Log {
                    from,
                    at: None,
                    text: draft.text.trim().to_owned(),
                }],
            })),
        }
    }
}
