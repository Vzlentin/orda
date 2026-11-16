//! The answers that Orda sends: to an agent with `input`, or to a waiting run with `workflows resume`, and the draft
//! line where you type one, or the model of a role of a map before a run.

use super::agent::Target;
use super::parley::{ParleyState, Sent, ViewSize};
use super::{Answers, Model, Open, Place, View};
use crate::project::{Request, WriteKind};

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
    /// The model of `role` on the map before a run `id`.
    Role { id: u64, role: String },
    /// The edit field of the rule `id` of the kind `kind`, or of a new rule with no `id`.
    Rule { id: Option<u64>, kind: WriteKind },
}

/// The draft line: what it is for, the prompt before it, and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub to: To,
    pub prompt: String,
    pub text: String,
}

impl Draft {
    pub(super) fn new(to: Recipient, prompt: &str, text: String) -> Draft {
        Draft {
            to: To::Answer(to),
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

/// What `enter` on the draft line gives: an answer to send, what to open, such as the write of the model of a role, or
/// a change of the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Submit {
    Reply(Reply),
    Open(Open),
    Request(Request),
}

impl Model {
    /// The draft line, while it is open.
    pub fn draft(&self) -> Option<&Draft> {
        self.draft.as_ref()
    }

    /// `t` on home: on a waiting run, it opens a draft with its question as the prompt, and on an idle khan, a draft
    /// with the prompt `khan`. On a parley, it opens the parley view, and gives the parley to watch. It does nothing on
    /// another line, outside home, and while a draft is open.
    pub fn answer(&mut self) -> Option<Open> {
        if self.draft.is_some() || self.view != View::Home {
            return None;
        }

        let draft = match self.home().get(self.home_cursor())?.answers()? {
            Answers::Run(run) => {
                let prompt = match &run.place {
                    Place::Question(ask) => ask.line(),
                    Place::Steps(_) | Place::NotOnMain(_) | Place::Status => ANSWER,
                };
                Draft::new(Recipient::Run(run.id.clone()), prompt, String::new())
            }
            Answers::Khan(agent) => {
                let to = Recipient::Agent(Target::Handle(agent.id.clone()));
                Draft::new(to, KHAN, String::new())
            }
            Answers::Parley => return self.open(),
        };
        self.draft = Some(draft);

        None
    }

    /// `enter` on the draft line: it closes the draft, and gives the answer to send. A draft whose text is blank sends
    /// nothing, and in the parley view a draft sends only while the agent waits. The draft of a model closes, and gives
    /// the write of the model of its role (see `set_role`), and the edit field of a rule gives its change (see
    /// `submit_rule`). A draft in the parley view marks the answer as sent in your
    /// own words, makes the agent busy, and ends with the line of `size`, the room of the view. With no draft, it is
    /// `enter` in the parley view (see `parley_enter`).
    pub fn submit(&mut self, size: ViewSize) -> Option<Submit> {
        let Some(draft) = self.draft.as_ref() else {
            return self.parley_enter(size);
        };
        let waits = match &self.view {
            View::Parley(view) => view.state == ParleyState::Idle,
            _ => true,
        };

        if matches!(draft.to, To::Answer(_)) && (draft.text.trim().is_empty() || !waits) {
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
            To::Role { id, role } => self.set_role(id, role, &draft.text).map(Submit::Open),
            To::Rule { id, kind } => self.submit_rule(id, kind, &draft.text).map(Submit::Request),
        }
    }
}
