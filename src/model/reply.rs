//! The answers that Orda sends: to an agent with `input`, or to a waiting run with `workflows resume`, and the draft
//! line where you type one.

use super::agent::Target;
use super::parley::ParleyState;
use super::{AgentState, HomeLine, Model, Open, Place, Role, Status, View};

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

/// The draft line of an answer: who takes it, the prompt before it, and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub to: Recipient,
    pub prompt: String,
    pub text: String,
}

impl Draft {
    pub(super) fn new(to: Recipient, prompt: &str, text: String) -> Draft {
        Draft {
            to,
            prompt: prompt.to_owned(),
            text,
        }
    }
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

        let draft = match self.home().get(self.home_cursor())? {
            HomeLine::Run(run) if run.status == Status::Waiting => {
                let prompt = match &run.place {
                    Place::Question(question) => question.as_str(),
                    Place::Steps(_) | Place::NotOnMain(_) | Place::Status => ANSWER,
                };
                Draft::new(Recipient::Run(run.id.clone()), prompt, String::new())
            }
            HomeLine::Agent(agent)
                if agent.role == Role::Khan && agent.state == AgentState::Idle =>
            {
                let to = Recipient::Agent(Target::Handle(agent.id.clone()));
                Draft::new(to, KHAN, String::new())
            }
            HomeLine::Agent(agent) if agent.role == Role::Parley => return self.open(),
            HomeLine::Agent(_) | HomeLine::Run(_) | HomeLine::Todo(_) => return None,
        };
        self.draft = Some(draft);

        None
    }

    /// `enter` on the draft line: it closes the draft, and gives the answer to send. A draft whose text is blank sends
    /// nothing, and in the parley view a draft sends only while the agent waits.
    pub fn submit(&mut self) -> Option<Reply> {
        let draft = self.draft.as_ref()?;

        if draft.text.trim().is_empty() {
            return None;
        }
        if let View::Parley(view) = &self.view
            && view.state != ParleyState::Idle
        {
            return None;
        }

        self.draft.take().map(|draft| Reply {
            to: draft.to,
            text: draft.text,
        })
    }
}
