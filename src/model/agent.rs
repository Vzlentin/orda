//! The agent view: an agent of a run at the last level of its map, or khan or an agent under a Pi session from home, with its name, its model, its
//! prompt, its todos and its answer, the rows of the view that show, and the reads of the agent while the view shows.
//! Also what `o` opens in Pi, and the note that it leaves on the key line.

use serde_json::Value;

use super::map::{Move, Try};
use super::scroll::Scroll;
use super::walk::Map;
use super::{Agent, HomeLine, Mark, Model, Open, Role, View};

/// The target of a `watch` and of `harness attach`: a child by handle, or a conversation by ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Handle(String),
    Conversation(String),
}

/// What `o` opens in Pi: an agent, or the agent of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Agent(Target),
    /// The run with this ID: its `agent` in `workflows show <run> --json`.
    Run(String),
}

/// A todo of an agent, with the mark of its state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: u64,
    pub mark: Mark,
    pub text: String,
}

/// The answer of an agent: a text, or a result of an `ask` that is JSON with no string `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Text(String),
    Json(Value),
}

/// An agent of a run, as workflows gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaf {
    pub conversation: String,
    /// The role of its session, such as `implementer`, else `conversation <id>`.
    pub role: String,
    /// The prompt of its last ask that has one.
    pub prompt: Option<String>,
    /// Its model, empty when workflows gives none.
    pub model: String,
    /// The answer of its last ask, if it has one.
    pub answer: Option<Answer>,
}

/// What the host says of an agent: its model, its todos, its last answer and whether it ended. The name of the view
/// stays the role of the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// `<provider>/<model> · <thinking>`.
    pub model: String,
    pub todos: Vec<Task>,
    /// The text of its last assistant message.
    pub answer: Option<Answer>,
    pub ended: bool,
}

/// The reads of the agent of the agent view on the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reads {
    /// A read runs.
    Reading,
    /// No read runs, and the next read of the runs or of the tree reads the agent again.
    Waiting,
    /// The last read saw that the agent ended, or failed: the agent is not read again.
    Over,
}

/// The view that `esc` goes back to from the agent view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Above {
    Home,
    Map(Box<Map>),
}

/// The agent view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentView {
    pub above: Above,
    pub target: Target,
    /// The words of the left part of the top line: the first in bold, the others after ` › `.
    pub path: Vec<String>,
    /// The mark of the right part of the top line.
    pub mark: Mark,
    /// The parts of the right part of the top line: the first after the mark, the others after ` · `.
    pub status: Vec<String>,
    pub name: String,
    /// Its model, empty when it is not known.
    pub model: String,
    /// Its prompt, or the work item of khan. An agent of a run whose asks have no prompt has none.
    pub prompt: Option<String>,
    pub todos: Vec<Task>,
    pub answer: Option<Answer>,
    /// Whether the answer is the result of an ask from workflows, which the reads of the host do not change.
    pub asked: bool,
    /// The rows of the view that show: the last rows follow the end of the view.
    pub scroll: Scroll,
    pub reads: Reads,
}

impl AgentView {
    /// The view of khan or of an agent under a Pi session from its line of home: khan has the name `khan` and its work
    /// item as its prompt, and an agent under a session has the name of its node and no prompt.
    pub(super) fn home(agent: &Agent) -> AgentView {
        let (name, prompt) = match agent.role {
            Role::Agent { .. } => (agent.title.clone(), None),
            Role::Khan | Role::Parley => (agent.role.name().to_owned(), Some(agent.title.clone())),
        };

        AgentView {
            above: Above::Home,
            target: Target::Handle(agent.id.clone()),
            path: vec![agent.role.name().to_owned()],
            mark: agent.state.mark(),
            status: vec![agent.state.as_str().to_owned()],
            name,
            model: String::new(),
            prompt,
            todos: agent.todos.clone(),
            answer: None,
            asked: false,
            scroll: Scroll::Row(0),
            reads: Reads::Reading,
        }
    }

    /// The view of the agent `leaf` under the try `attempt` of a map, at the place `path`: the mark, the duration and
    /// the diff of the try.
    pub(super) fn leaf(map: Box<Map>, path: Vec<String>, attempt: &Try, leaf: &Leaf) -> AgentView {
        AgentView {
            above: Above::Map(map),
            target: Target::Conversation(leaf.conversation.clone()),
            path,
            mark: attempt.mark,
            status: attempt
                .took
                .map(|took| took.long())
                .into_iter()
                .chain(attempt.diff.map(|diff| diff.long()))
                .collect(),
            name: leaf.role.clone(),
            model: leaf.model.clone(),
            prompt: leaf.prompt.clone(),
            todos: Vec::new(),
            answer: leaf.answer.clone(),
            asked: leaf.answer.is_some(),
            scroll: Scroll::Row(0),
            reads: Reads::Reading,
        }
    }

    /// Takes what the host says of the agent: its model, its todos (for khan always, for an agent of a map when the
    /// view has none), and its last answer when it has one and the answer of the view is not the result of an ask.
    fn see(&mut self, seen: Seen) {
        self.model = seen.model;

        if matches!(self.target, Target::Handle(_)) || self.todos.is_empty() {
            self.todos = seen.todos;
        }
        if !self.asked && seen.answer.is_some() {
            self.answer = seen.answer;
        }
    }
}

/// What `o`, an answer, the link of a parley, or the look at an agent leaves on the key line until the next key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    /// A text in the muted color: the command that opens the agent in Pi with no multiplexer, or the link of a parley.
    Hint(String),
    /// The error that kept it from opening, from sending, or from the look at the agent.
    Failed(String),
}

/// The note of the project `project`, from a thread.
#[derive(Debug)]
pub struct Noted {
    pub project: String,
    pub note: Note,
}

impl Model {
    /// Shows the agent view `view`, and gives the agent to look at.
    pub(super) fn show_agent(&mut self, view: AgentView) -> Open {
        let target = view.target.clone();
        self.view = View::Agent(Box::new(view));

        Open::Agent(target)
    }

    /// Goes back from the agent view to the view above it.
    pub(super) fn close_agent(&mut self) {
        let view = std::mem::replace(&mut self.view, View::Home);

        self.view = match view {
            View::Agent(agent) => match agent.above {
                Above::Home => View::Home,
                Above::Map(map) => View::Map(map),
            },
            view => view,
        };
    }

    /// `↑` or `↓` in the agent view: scrolls it by a row from `first`, the first row that shows, from the top to
    /// `overflow`, the rows that do not fit. When its last row shows, the view follows its end.
    pub fn scroll_agent(&mut self, to: Move, first: usize, overflow: usize) {
        if let View::Agent(view) = &mut self.view {
            view.scroll = Scroll::moved(to, first, overflow);
        }
    }

    /// At a read of the runs or of the tree, the agent of the agent view to read again: while it has not ended, and no
    /// read of it runs.
    pub fn reread_agent(&mut self) -> Option<Target> {
        let View::Agent(view) = &mut self.view else {
            return None;
        };

        if view.reads != Reads::Waiting {
            return None;
        }
        view.reads = Reads::Reading;

        Some(view.target.clone())
    }

    /// What `o` opens in Pi: the agent of the agent view, of the line of the cursor of home: khan, a parley, or the
    /// agent of a run, or of a building card of the board, as `board_pi` says. It gives nothing on a run that starts and a
    /// wait, in the library, on a map and on a log.
    pub fn pi(&self) -> Option<Pick> {
        match &self.view {
            View::Agent(agent) => Some(Pick::Agent(agent.target.clone())),
            View::Home => match self.home().get(self.home_cursor())? {
                HomeLine::Agent(agent) => Some(Pick::Agent(Target::Handle(agent.id.clone()))),
                HomeLine::Run(run) => Some(Pick::Run(run.id.clone())),
                HomeLine::Item(_)
                | HomeLine::Session(_)
                | HomeLine::Starting(_)
                | HomeLine::Parley(_)
                | HomeLine::Ask(_)
                | HomeLine::Store(_)
                | HomeLine::Rule(_)
                | HomeLine::Host(_)
                | HomeLine::Vault(_) => None,
            },
            View::Board(_) => self.board_pi(),
            View::Library(_)
            | View::Map(_)
            | View::Log(_)
            | View::Parley(_)
            | View::New(_)
            | View::Preview(_)
            | View::Store(_) => None,
        }
    }

    /// Takes what the host of `project` says of the agent `target`, nothing when no host listens, or the error of its
    /// watch as a note, while the agent view of `target` shows, and gives whether it took it. A read that sees that the
    /// agent ended, and a read that fails, are the last.
    pub fn looked(
        &mut self,
        project: &str,
        target: &Target,
        seen: Result<Option<Seen>, String>,
    ) -> bool {
        if project != self.selected_host().name {
            return false;
        }
        let View::Agent(agent) = &mut self.view else {
            return false;
        };

        if agent.target != *target {
            return false;
        }
        match seen {
            Ok(Some(seen)) => {
                agent.reads = if seen.ended {
                    Reads::Over
                } else {
                    Reads::Waiting
                };
                agent.see(seen);
            }
            Ok(None) => agent.reads = Reads::Waiting,
            Err(error) => {
                agent.reads = Reads::Over;
                self.note = Some(Note::Failed(error));
            }
        }

        true
    }

    /// Takes a note of `project`, and gives whether it took it.
    pub fn noted(&mut self, project: &str, note: Note) -> bool {
        if project != self.selected_host().name {
            return false;
        }
        self.note = Some(note);

        true
    }

    /// The last note, until the next key.
    pub fn note(&self) -> Option<&Note> {
        self.note.as_ref()
    }

    /// Clears the note.
    pub fn clear_note(&mut self) {
        self.note = None;
    }
}
