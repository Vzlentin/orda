//! The map before a run: the outline of a workflow as levels of boxes, the models of the roles of its steps, and the
//! command that `R` runs.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

use super::agent::Note;
use super::map::Move;
use super::new::NewView;
use super::read::Read;
use super::{Model, Open, View};

/// A workflow of `workflows outline --json`, with the steps of its script.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Outline {
    pub workflow: String,
    pub steps: Vec<Step>,
}

/// A step of an outline.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Step {
    /// An agent of a role.
    Agent { role: String, label: String },
    /// A run of another workflow.
    Run { workflow: String, label: String },
    /// Steps that run again, such as for each item or in rounds.
    Loop { label: String, steps: Vec<Step> },
}

impl Step {
    pub fn label(&self) -> &str {
        match self {
            Step::Agent { label, .. } | Step::Run { label, .. } | Step::Loop { label, .. } => label,
        }
    }

    /// The roles of the agent steps of `steps` and of the steps under them, in order.
    fn roles(steps: &[Step]) -> Vec<&str> {
        steps
            .iter()
            .flat_map(|step| match step {
                Step::Agent { role, .. } => vec![role.as_str()],
                Step::Run { .. } => Vec::new(),
                Step::Loop { steps, .. } => Step::roles(steps),
            })
            .collect()
    }

    /// The workflow that `enter` goes down into: that of a run, or of a loop whose only step is a run.
    fn under(&self) -> Option<&str> {
        match self {
            Step::Run { workflow, .. } => Some(workflow),
            Step::Loop { steps, .. } => match &steps[..] {
                [Step::Run { workflow, .. }] => Some(workflow),
                _ => None,
            },
            Step::Agent { .. } => None,
        }
    }
}

/// The text argument of a workflow, which takes the work item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Text {
    /// The positional argument, such as `[<item.md> | <text>]`.
    Positional,
    /// The option `--<name>`, such as `[--item <item.md | text>]`.
    Option(String),
}

/// What Orda reads in the usage line of a workflow.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// The workflow takes `--repo`.
    pub repo: bool,
    pub text: Option<Text>,
}

/// The fields of a role, or of `"*"`, in a table of the models of the roles.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Fields {
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub thinking: Option<String>,
}

/// A table of the models of the roles, `agents.json`: the fields of each role name and of `"*"`.
pub type Table = BTreeMap<String, Fields>;

/// The key of the fields of every role in a table.
const EVERY: &str = "*";

/// The tables of the models of the roles, the first one first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roles(pub Vec<Table>);

impl Roles {
    /// The field `get` of `role`: of its own entry, else of `"*"`, in the first table that gives it.
    fn field(&self, role: &str, get: fn(&Fields) -> &Option<String>) -> Option<&str> {
        self.0.iter().find_map(|table| {
            [role, EVERY]
                .iter()
                .find_map(|name| table.get(*name).and_then(|fields| get(fields).as_deref()))
        })
    }

    /// The lines of `role` in a box: the role, its model ID without its provider, and its thinking level, when a table
    /// gives them.
    fn lines(&self, role: &str) -> Vec<String> {
        let model = self
            .field(role, |fields| &fields.model)
            .map(|model| model.rsplit('/').next().unwrap_or(model));
        let thinking = self.field(role, |fields| &fields.thinking);

        [Some(role), model, thinking]
            .into_iter()
            .flatten()
            .map(String::from)
            .collect()
    }
}

/// What the read of the map before a run gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The workflows of `outline` in the temporary folder.
    pub outlines: Vec<Outline>,
    /// The usage of the workflow of the map.
    pub usage: Usage,
    pub roles: Roles,
    /// The directory of the project, none for `main`.
    pub dir: Option<PathBuf>,
    /// The right part of the top line: the directory of the project as the user reads it, when the run takes it.
    pub repo: Option<String>,
}

impl Plan {
    fn outline(&self, workflow: &str) -> Option<&Outline> {
        self.outlines
            .iter()
            .find(|outline| outline.workflow == workflow)
    }

    /// The box of `step`: its label, then the role, the model and the thinking level of an agent, or of the one agent of
    /// the workflow of a run.
    fn node(&self, step: &Step) -> Node {
        let role = match step {
            Step::Agent { role, .. } => Some(role.as_str()),
            Step::Run { workflow, .. } => match self
                .outline(workflow)
                .map(|outline| Step::roles(&outline.steps))
                .as_deref()
            {
                Some([role]) => Some(*role),
                _ => None,
            },
            Step::Loop { .. } => None,
        };

        Node {
            label: step.label().to_owned(),
            about: None,
            role: role.map(|role| self.roles.lines(role)).unwrap_or_default(),
        }
    }
}

/// A box of the map before a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub label: String,
    /// The line of the box after its label that is its own.
    pub about: Option<String>,
    /// The role, the model and the thinking level of the box. Each box of the level is at least as wide as these lines.
    pub role: Vec<String>,
}

impl Node {
    /// Its lines, in order.
    pub fn lines(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.label.as_str())
            .chain(self.about.as_deref())
            .chain(self.role.iter().map(String::as_str))
    }
}

/// The levels of a map before a run: the chain, then the workflows that `enter` went down into, with the cursor of
/// each one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chain {
    pub plan: Plan,
    /// The chain, one box for each workflow.
    workflows: Vec<String>,
    /// The cursor of the chain, then the workflow and the cursor of each level under it.
    cursor: usize,
    under: Vec<(String, usize)>,
}

impl Chain {
    /// The boxes of the level that shows.
    pub fn level(&self) -> Vec<Node> {
        match self.under.last() {
            None => self
                .workflows
                .iter()
                .map(|workflow| Node {
                    label: workflow.clone(),
                    about: self.plan.outline(workflow).map(|outline| {
                        let labels: Vec<&str> = outline.steps.iter().map(Step::label).collect();
                        labels.join(" ─ ")
                    }),
                    role: Vec::new(),
                })
                .collect(),
            Some((workflow, _)) => self
                .steps(workflow)
                .iter()
                .map(|step| self.plan.node(step))
                .collect(),
        }
    }

    fn steps(&self, workflow: &str) -> &[Step] {
        self.plan
            .outline(workflow)
            .map_or(&[], |outline| &outline.steps)
    }

    /// The box of the cursor on the level that shows.
    pub fn cursor(&self) -> usize {
        self.under.last().map_or(self.cursor, |(_, cursor)| *cursor)
    }

    /// The workflows of the levels under the chain, in order.
    pub fn path(&self) -> Vec<String> {
        self.under
            .iter()
            .map(|(workflow, _)| workflow.clone())
            .collect()
    }

    /// `←` and `→`: the box before or after the cursor, which stops at the ends.
    fn go(&mut self, to: Move) {
        let count = self.level().len();
        let cursor = match self.under.last_mut() {
            Some((_, cursor)) => cursor,
            None => &mut self.cursor,
        };

        *cursor = match to {
            Move::Left => cursor.saturating_sub(1),
            Move::Right => (*cursor + 1).min(count.saturating_sub(1)),
            Move::Up | Move::Down => *cursor,
        };
    }

    /// `enter`: goes down into the workflow of the box of the cursor, on its first box, when `outline` gives it.
    fn down(&mut self) {
        let cursor = self.cursor();
        let workflow = match self.under.last() {
            None => self.workflows.get(cursor).cloned(),
            Some((workflow, _)) => self
                .steps(workflow)
                .get(cursor)
                .and_then(Step::under)
                .map(String::from),
        };

        if let Some(workflow) = workflow.filter(|workflow| self.plan.outline(workflow).is_some()) {
            self.under.push((workflow, 0));
        }
    }
}

/// The map before a run of a workflow, on a work item of the new screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    /// What tells this map from the maps that opened before it.
    pub id: u64,
    pub workflow: String,
    /// The work item, as the top line shows it.
    pub title: String,
    /// The work item, as the run gets it: the typed text, the text of a todo, or the path of a contract.
    item: String,
    pub state: Read<Chain>,
    /// The new screen that `esc` goes back to.
    new: Box<NewView>,
    /// A start of `R` runs.
    running: bool,
}

/// The command of `R`: the arguments of `workflows`, for the map `id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub id: u64,
    pub args: Vec<String>,
}

impl Model {
    /// Opens the map before a run of `workflow` on the work item `item`, shown as `title`, from the new screen, and gives
    /// it to read.
    pub(super) fn open_preview(
        &mut self,
        workflow: String,
        title: String,
        item: String,
    ) -> Option<Open> {
        let View::New(new) = std::mem::replace(&mut self.view, View::Home) else {
            return None;
        };
        self.previews += 1;
        let id = self.previews;
        self.view = View::Preview(Box::new(Preview {
            id,
            workflow: workflow.clone(),
            title,
            item,
            state: Read::Reading,
            new,
            running: false,
        }));

        Some(Open::Preview { id, workflow })
    }

    /// The ID of the map before a run that shows.
    pub fn preview_id(&self) -> Option<u64> {
        match &self.view {
            View::Preview(preview) => Some(preview.id),
            _ => None,
        }
    }

    /// The levels of the map before a run that shows, once it read them.
    fn chain_mut(&mut self) -> Option<&mut Chain> {
        match &mut self.view {
            View::Preview(preview) => preview.state.ready_mut(),
            _ => None,
        }
    }

    /// Takes the read of the map before a run `id` of `project`, while it shows and reads, and gives whether it took it.
    pub fn previewed(&mut self, project: &str, id: u64, plan: Result<Plan, String>) -> bool {
        if project != self.project().name {
            return false;
        }
        let View::Preview(preview) = &mut self.view else {
            return false;
        };

        if preview.id != id || preview.state != Read::Reading {
            return false;
        }

        preview.state = plan
            .map(|plan| Chain {
                plan,
                workflows: vec![preview.workflow.clone()],
                cursor: 0,
                under: Vec::new(),
            })
            .into();

        true
    }

    /// The arrows on a map before a run: `←` and `→` move the cursor.
    pub(super) fn move_preview(&mut self, to: Move) {
        if let Some(chain) = self.chain_mut() {
            chain.go(to);
        }
    }

    /// `enter` on a map before a run: goes down into the workflow of the box of the cursor.
    pub(super) fn descend_preview(&mut self) {
        if let Some(chain) = self.chain_mut() {
            chain.down();
        }
    }

    /// `esc` on a map before a run: goes up a level, and from the chain back to the new screen.
    pub(super) fn up_preview(&mut self) {
        if self
            .chain_mut()
            .is_some_and(|chain| chain.under.pop().is_some())
        {
            return;
        }

        self.view = match std::mem::replace(&mut self.view, View::Home) {
            View::Preview(preview) => View::New(preview.new),
            view => view,
        };
    }

    /// Goes back from a map before a run to home, such as after a project change.
    pub(super) fn close_preview(&mut self) {
        if matches!(self.view, View::Preview(_)) {
            self.view = View::Home;
        }
    }

    /// `R` on a map before a run: the command that runs its workflow on the work item, in the background. In `main`,
    /// and for a workflow with no text argument, the key line says why it does not run. It gives nothing while a start
    /// of `R` runs, before the read, and for a work item with no letter or digit.
    pub fn run(&mut self) -> Option<Open> {
        let View::Preview(preview) = &mut self.view else {
            return None;
        };
        let chain = preview.state.ready()?;

        if preview.running {
            return None;
        }
        let Some(dir) = &chain.plan.dir else {
            self.note = Some(Note::Hint("select a project".to_owned()));
            return None;
        };
        let Some(text) = &chain.plan.usage.text else {
            self.note = Some(Note::Hint(format!(
                "{} takes no work item",
                preview.workflow
            )));
            return None;
        };
        let item = preview.item.trim();

        if !item.chars().any(char::is_alphanumeric) {
            return None;
        }
        let mut args: Vec<String> = [preview.workflow.as_str(), "--background", "--json"]
            .map(String::from)
            .to_vec();

        if chain.plan.usage.repo {
            args.extend(["--repo".to_owned(), dir.display().to_string()]);
        }
        match text {
            Text::Positional => args.push(item.to_owned()),
            Text::Option(name) => args.extend([format!("--{name}"), item.to_owned()]),
        }
        preview.running = true;

        Some(Open::Run(Launch {
            id: preview.id,
            args,
        }))
    }

    /// Takes the end of the start of `R` of the map `id` of `project`, and gives whether it is of the selected project.
    /// A run that started goes to home from the new screen and from a map before a run, where it shows. Else the key
    /// line shows the error.
    pub fn ran(&mut self, project: &str, id: u64, started: Result<(), String>) -> bool {
        if project != self.project().name {
            return false;
        }

        if let View::Preview(preview) = &mut self.view
            && preview.id == id
        {
            preview.running = false;
        }

        match started {
            Ok(()) if matches!(self.view, View::Preview(_) | View::New(_)) => {
                self.view = View::Home
            }
            Ok(()) => {}
            Err(error) => self.note = Some(Note::Failed(error)),
        }

        true
    }
}
