//! The map before a run: the entries of `workflows outline`, the outline of a workflow as levels of boxes, the models of
//! the roles of its steps, and the command that `R` runs.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

use super::agent::Note;
use super::chain::{self, CHAIN, Link, Meta};
use super::edit::Changes;
use super::map::{self, Levels, Move};
use super::new::NewView;
use super::read::Read;
use super::runs::RunStart;
use super::{Model, Open, Serves, View};

/// An entry of `workflows outline --json`: a script with a checked meta, or a script whose meta is bad, with the error
/// that a run of it gives.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Script {
    Good(Outline),
    Bad { workflow: String, error: String },
}

impl Script {
    pub fn workflow(&self) -> &str {
        match self {
            Script::Good(outline) => &outline.workflow,
            Script::Bad { workflow, .. } => workflow,
        }
    }

    /// Its outline when its meta is good, else the error of its meta.
    pub fn outline(&self) -> Result<&Outline, &str> {
        match self {
            Script::Good(outline) => Ok(outline),
            Script::Bad { error, .. } => Err(error),
        }
    }
}

/// The outline of `workflow` in `scripts`, else the error of its meta, or the error that `outline` does not give it.
pub fn outline_of<'a>(scripts: &'a [Script], workflow: &str) -> Result<&'a Outline, String> {
    scripts
        .iter()
        .find(|script| script.workflow() == workflow)
        .ok_or_else(|| format!("{workflow}: not in workflows outline"))?
        .outline()
        .map_err(str::to_owned)
}

/// A script with a checked meta: its workflow, its meta and the steps of its outline.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Outline {
    pub workflow: String,
    #[serde(flatten)]
    pub meta: Meta,
    #[serde(rename = "outline")]
    pub steps: Vec<Step>,
}

impl Outline {
    /// The labels of its top-level steps, joined with ` ─ `.
    pub fn labels(&self) -> String {
        let labels: Vec<&str> = self.steps.iter().map(Step::label).collect();
        labels.join(" ─ ")
    }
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
    fn workflow(&self) -> Option<&str> {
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
    /// The positional argument.
    Positional,
    /// The option `--<name>`.
    Option(String),
}

/// What the command line of a workflow takes, from its meta.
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

/// The provider and the ID of the model `<provider>/<id>`, split on its first `/`, when both are not empty.
pub fn split(model: &str) -> Option<(&str, &str)> {
    model
        .split_once('/')
        .filter(|(provider, id)| !provider.is_empty() && !id.is_empty())
}

/// A table of the models of the roles, `agents.json`: the fields of each role name and of `"*"`.
pub type Table = BTreeMap<String, Fields>;

/// The key of the fields of every role in a table.
const EVERY: &str = "*";

/// The tables of the models of the roles: of the folder of the map, then of the user. The folder table comes first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roles {
    pub folder: Table,
    pub user: Table,
}

impl Roles {
    /// The field `get` of `role`: of its own entry, else of `"*"`, in the first table that gives it, the folder table
    /// first.
    fn field(&self, role: &str, get: fn(&Fields) -> &Option<String>) -> Option<&str> {
        [&self.folder, &self.user].into_iter().find_map(|table| {
            [role, EVERY]
                .iter()
                .find_map(|name| table.get(*name).and_then(|fields| get(fields).as_deref()))
        })
    }

    /// The model of `role` that a table gives, as `<provider>/<id>`.
    fn model(&self, role: &str) -> Option<&str> {
        self.field(role, |fields| &fields.model)
    }

    /// The provider and the ID of the model of `role` that a table gives, or the error of a model that is not
    /// `<provider>/<id>`.
    pub fn engine(&self, role: &str) -> Result<Option<(&str, &str)>, String> {
        self.model(role)
            .map(|model| {
                split(model).ok_or_else(|| {
                    format!("agents.json: {role}.model must be <provider>/<id>, not {model}")
                })
            })
            .transpose()
    }

    /// The thinking level of `role` that a table gives.
    pub fn thinking(&self, role: &str) -> Option<&str> {
        self.field(role, |fields| &fields.thinking)
    }

    /// The lines of `role` in a box: the role, its model ID without its provider, and its thinking level, when a table
    /// gives them.
    fn lines(&self, role: &str) -> Vec<String> {
        let model = self
            .model(role)
            .map(|model| model.rsplit('/').next().unwrap_or(model));
        let thinking = self.thinking(role);

        [Some(role), model, thinking]
            .into_iter()
            .flatten()
            .map(String::from)
            .collect()
    }

    /// The text of the draft line of `m` for `role`: `<model>:<thinking>`, with the fields that a table gives.
    pub fn text(&self, role: &str) -> String {
        let model = self.model(role).unwrap_or_default();

        match self.thinking(role) {
            Some(thinking) => format!("{model}:{thinking}"),
            None => model.to_owned(),
        }
    }

    /// Sets the entry of `role` in the table of the folder, and gives whether it changed.
    pub fn set(&mut self, role: &str, fields: Fields) -> bool {
        let table = &mut self.folder;

        if table.get(role) == Some(&fields) {
            return false;
        }
        table.insert(role.to_owned(), fields);

        true
    }
}

/// What the read of the map before a run gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The scripts of `outline` in the temporary folder, in its order.
    pub scripts: Vec<Script>,
    pub roles: Roles,
    /// The directory of the project, none for `main`.
    pub dir: Option<PathBuf>,
    /// The directory of the project as the user reads it, none for `main`.
    pub shown: Option<String>,
}

impl Plan {
    /// The meta of `workflow`, else the note of the error of its entry.
    fn meta(&self, workflow: &str) -> Result<&Meta, Note> {
        outline_of(&self.scripts, workflow)
            .map(|outline| &outline.meta)
            .map_err(Note::Failed)
    }

    /// The outline of `workflow`, when its meta is good.
    fn outline(&self, workflow: &str) -> Option<&Outline> {
        outline_of(&self.scripts, workflow).ok()
    }

    /// The role of `step`: of an agent, or of the one agent of the workflow of a run.
    fn role<'a>(&'a self, step: &'a Step) -> Option<&'a str> {
        match step {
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
        }
    }

    /// The box of `step`: its label, then the role, the model and the thinking level of its role.
    fn node(&self, step: &Step) -> Node {
        Node {
            label: step.label().to_owned(),
            about: None,
            role: self
                .role(step)
                .map(|role| self.roles.lines(role))
                .unwrap_or_default(),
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

/// A level under the chain: a workflow, or a loop of its outline, with its cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Level {
    workflow: String,
    /// The index of each loop down to the loop of the level, from the steps of the outline of the workflow. A level of
    /// the workflow itself has none.
    loops: Vec<usize>,
    cursor: usize,
}

impl Level {
    /// The level of `workflow` itself, on its first box.
    fn top(workflow: &str) -> Level {
        Level {
            workflow: workflow.to_owned(),
            loops: Vec::new(),
            cursor: 0,
        }
    }
}

/// The levels of a map before a run: the chain, then the workflows and the loops that `enter` went down into, with the
/// cursor of each one, and the list of the workflows that `+` opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chain {
    pub plan: Plan,
    /// The chain, one box for each workflow.
    workflows: Vec<String>,
    /// The cursor of the chain, then each level under it.
    cursor: usize,
    under: Vec<Level>,
    /// The cursor of the list of the workflows of `outline` that `+` opens, while it is open.
    adding: Option<usize>,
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
                    about: self.plan.outline(workflow).map(Outline::labels),
                    role: Vec::new(),
                })
                .collect(),
            Some(level) => self
                .steps(level)
                .iter()
                .map(|step| self.plan.node(step))
                .collect(),
        }
    }

    /// The steps of `level`: of its loop on a loop level, else of the outline of its workflow.
    fn steps(&self, level: &Level) -> &[Step] {
        match self.held(level) {
            Some(Step::Loop { steps, .. }) => steps,
            _ if level.loops.is_empty() => self
                .plan
                .outline(&level.workflow)
                .map_or(&[], |outline| &outline.steps),
            _ => &[],
        }
    }

    /// The loop of a loop level: the outline of its workflow, walked through each loop of `loops`. A level of the
    /// workflow itself has none.
    fn held(&self, level: &Level) -> Option<&Step> {
        let mut steps = &self.plan.outline(&level.workflow)?.steps[..];
        let mut held = None;

        for index in &level.loops {
            let step = steps.get(*index)?;
            let Step::Loop { steps: inner, .. } = step else {
                return None;
            };
            held = Some(step);
            steps = inner;
        }

        held
    }

    /// The box of the cursor on the level that shows.
    pub fn cursor(&self) -> usize {
        self.under.last().map_or(self.cursor, |level| level.cursor)
    }

    /// The names of the levels under the chain, in order: the label of a loop, else the workflow.
    pub fn path(&self) -> Vec<String> {
        self.under
            .iter()
            .map(|level| {
                self.held(level)
                    .map_or(&level.workflow[..], Step::label)
                    .to_owned()
            })
            .collect()
    }

    /// Whether the chain shows, and not a level under it.
    pub fn on_chain(&self) -> bool {
        self.under.is_empty()
    }

    /// The cursor of the list of `+`, while it is open.
    pub fn adding(&self) -> Option<usize> {
        self.adding
    }

    /// The step of the box of the cursor, on a level under the chain.
    fn step(&self) -> Option<&Step> {
        let level = self.under.last()?;

        self.steps(level).get(level.cursor)
    }

    /// The label of the box of the cursor, on a level under the chain.
    pub(super) fn label(&self) -> Option<&str> {
        self.step().map(Step::label)
    }

    /// The role of the box of the cursor, on a level under the chain, else the hint that it has none.
    pub(super) fn role(&self) -> Option<Result<&str, Note>> {
        let step = self.step()?;

        Some(
            self.plan
                .role(step)
                .ok_or_else(|| Note::Hint(format!("{} has no role", step.label()))),
        )
    }

    /// The workflow of the script that `e` opens: of the level under the chain, which holds the loop of a loop level,
    /// and on the chain, its one workflow, or the chain itself for two or more. An empty chain has none.
    pub(super) fn script(&self) -> Result<String, Note> {
        match (self.under.last(), &self.workflows[..]) {
            (Some(Level { workflow, .. }), _) | (None, [workflow]) => Ok(workflow.clone()),
            (None, []) => Err(Note::Hint(EMPTY.to_owned())),
            (None, _) => Ok(CHAIN.to_owned()),
        }
    }

    /// Takes the new entry of a workflow after a change of its script, for the workflow that the map has an entry for,
    /// and keeps each cursor on a box.
    pub(super) fn reread(&mut self, script: Script) {
        if let Some(old) = self
            .plan
            .scripts
            .iter_mut()
            .find(|old| old.workflow() == script.workflow())
        {
            *old = script;
        }
        let counts: Vec<usize> = self
            .under
            .iter()
            .map(|level| self.steps(level).len())
            .collect();

        for (level, count) in self.under.iter_mut().zip(counts) {
            level.cursor = level.cursor.min(count.saturating_sub(1));
        }
    }

    /// The usage of `workflow`, from its meta.
    fn usage(&self, workflow: &str) -> Result<Usage, Note> {
        self.plan.meta(workflow).map(Meta::usage)
    }

    /// The right part of the top line: the directory of the project, when the run takes it. The one workflow of a
    /// chain takes it with `--repo`, and a chain of two or more workflows always takes it.
    pub fn repo(&self) -> Option<&str> {
        let takes = match &self.workflows[..] {
            [] => false,
            [workflow] => self.usage(workflow).is_ok_and(|usage| usage.repo),
            _ => true,
        };

        self.plan.shown.as_deref().filter(|_| takes)
    }

    /// `←` and `→`: the box before or after the cursor, which stops at the ends. In the list of `+`, `↑` and `↓` select
    /// the workflow above or below.
    fn go(&mut self, to: Move) {
        if let Some(adding) = &mut self.adding {
            *adding = match to {
                Move::Up => adding.saturating_sub(1),
                Move::Down => (*adding + 1).min(self.plan.scripts.len().saturating_sub(1)),
                Move::Left | Move::Right => *adding,
            };
            return;
        }
        let count = self.level().len();
        let cursor = match self.under.last_mut() {
            Some(level) => &mut level.cursor,
            None => &mut self.cursor,
        };

        *cursor = match to {
            Move::Left => cursor.saturating_sub(1),
            Move::Right => (*cursor + 1).min(count.saturating_sub(1)),
            Move::Up | Move::Down => *cursor,
        };
    }

    /// The arrows on the map as a list, below 60 columns: `↑` and `↓` move as `←` and `→`, outside the list of `+`.
    fn go_list(&mut self, to: Move) {
        let to = match to {
            Move::Up if self.adding.is_none() => Move::Left,
            Move::Down if self.adding.is_none() => Move::Right,
            to => to,
        };

        self.go(to);
    }

    /// `enter`: goes down into the workflow of the box of the cursor, on its first box, when `outline` gives it, or
    /// into the steps of a loop of two or more steps, and gives whether it went down.
    fn down(&mut self) -> bool {
        self.below().map(|level| self.under.push(level)).is_some()
    }

    /// The level under the box of the cursor that `down` goes into, when `outline` gives its workflow.
    fn below(&self) -> Option<Level> {
        let cursor = self.cursor();
        let level = match self.under.last() {
            None => self
                .workflows
                .get(cursor)
                .map(|workflow| Level::top(workflow)),
            Some(level) => {
                self.steps(level)
                    .get(cursor)
                    .and_then(|step| match (step.workflow(), step) {
                        (Some(workflow), _) => Some(Level::top(workflow)),
                        (None, Step::Loop { steps, .. }) if !steps.is_empty() => Some(Level {
                            workflow: level.workflow.clone(),
                            loops: [&level.loops[..], &[cursor]].concat(),
                            cursor: 0,
                        }),
                        _ => None,
                    })
            }
        };

        level.filter(|level| self.plan.outline(&level.workflow).is_some())
    }

    /// `+`: opens the list of the workflows on its first one, on the chain.
    fn open_list(&mut self) {
        if self.on_chain() && self.adding.is_none() {
            self.adding = Some(0);
        }
    }

    /// Changes the chain to `workflows`, with the cursor on the box `cursor`, when they can run as a chain, and gives
    /// its script: `chain.js` for two or more workflows, none for fewer, which run the workflow itself. The workflow
    /// `added` needs a link, and with two or more workflows, each workflow needs one.
    fn change(
        &mut self,
        workflows: Vec<String>,
        cursor: usize,
        added: Option<&str>,
    ) -> Result<Option<String>, Note> {
        let chained = workflows.len() >= 2;
        let links = workflows
            .iter()
            .filter(|workflow| chained || Some(workflow.as_str()) == added)
            .map(|workflow| {
                self.plan
                    .meta(workflow)
                    .and_then(|meta| chain::link(workflow, meta))
            })
            .collect::<Result<Vec<Link>, Note>>()?;
        let script = chained.then(|| chain::script(&links));
        self.cursor = cursor.min(workflows.len().saturating_sub(1));
        self.workflows = workflows;

        Ok(script)
    }

    /// `enter` in the list of `+`: adds its workflow after the box of the cursor, or first in an empty chain, with the
    /// cursor on it, and closes the list. The workflow needs one work item and one status that exits 0.
    fn add(&mut self) -> Option<Result<Option<String>, Note>> {
        let workflow = self.plan.scripts.get(self.adding?)?.workflow().to_owned();
        let cursor = if self.workflows.is_empty() {
            0
        } else {
            self.cursor + 1
        };
        let mut workflows = self.workflows.clone();
        workflows.insert(cursor, workflow.clone());
        let changed = self.change(workflows, cursor, Some(&workflow));

        if changed.is_ok() {
            self.adding = None;
        }
        Some(changed)
    }

    /// `-`: removes the last workflow from the chain. The cursor stays at its place, or goes to the last box.
    fn remove(&mut self) -> Option<Result<Option<String>, Note>> {
        if !self.on_chain() || self.adding.is_some() || self.workflows.is_empty() {
            return None;
        }
        let mut workflows = self.workflows.clone();
        workflows.pop();

        Some(self.change(workflows, self.cursor, None))
    }
}

impl Levels for Chain {
    /// A box of the map before a run has no tries.
    fn one_box(&self) -> bool {
        self.level().len() == 1
    }

    /// It does not go down into a level that is already above it, so that the levels of an outline that runs itself end.
    fn enter(&mut self) -> bool {
        let below = self.below().filter(|new| {
            let same = |up: &Level| up.workflow == new.workflow && up.loops == new.loops;
            !self.under.iter().any(same)
        });
        below.map(|level| self.under.push(level)).is_some()
    }
}

/// The map before a run of a workflow, or of the empty chain of `custom`, on a work item of the new screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    /// What tells this map from the maps that opened before it.
    pub id: u64,
    /// The workflow that the map opened on, none for `custom`.
    pub workflow: Option<String>,
    /// What the work item is, which gives the run its title, its text and what it serves.
    pub work: Work,
    pub state: Read<Chain>,
    /// The new screen that `esc` goes back to.
    new: Box<NewView>,
    /// A start of `R` runs.
    pub(super) running: bool,
    /// What `m` and the editor changed in the folder, until `s` saves it.
    pub changes: Changes,
}

/// The work item of a map before a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    /// A typed text, which names nothing that the run builds.
    Typed(String),
    /// A todo of the host, which the run serves by its ID.
    Todo { id: u64, text: String },
    /// A contract of the store, which the run serves by its slug, and gets as the text of `harness parley show`.
    Contract { slug: String, title: String },
}

impl Work {
    /// The work item, as the top line shows it: the typed text, the text of a todo, or the title of a contract.
    pub fn title(&self) -> &str {
        match self {
            Work::Typed(text) | Work::Todo { text, .. } => text,
            Work::Contract { title, .. } => title,
        }
    }

    /// The work item, as the run gets it: the typed text or the text of a todo, and nothing for a contract, whose text
    /// the start reads.
    fn text(&self) -> Option<&str> {
        match self {
            Work::Typed(text) | Work::Todo { text, .. } => Some(text),
            Work::Contract { .. } => None,
        }
    }

    /// What the run serves: the todo by its ID, the contract by its slug, and nothing for a typed text.
    fn serves(&self) -> Option<Serves> {
        match self {
            Work::Todo { id, .. } => Some(Serves::Todo(*id)),
            Work::Contract { slug, .. } => Some(Serves::Parley(slug.clone())),
            Work::Typed(_) => None,
        }
    }
}

/// The hint of `R` and `e` on an empty chain.
const EMPTY: &str = "add a workflow with +";

/// The command of `R`: the arguments of `workflows`, for the map `id`, and the work item that comes last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub id: u64,
    pub args: Vec<String>,
    pub item: LaunchItem,
    /// How the workflow takes the work item.
    pub text: Text,
}

/// The work item of `R`: a text, or the contract with this slug, whose text the start reads with `harness parley show`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchItem {
    Text(String),
    Contract(String),
}

impl Launch {
    /// The arguments of `workflows`, with the work item `item` last as the workflow takes it.
    pub fn with(&self, item: &str) -> Vec<String> {
        let mut args = self.args.clone();
        match &self.text {
            Text::Positional => args.push(item.to_owned()),
            Text::Option(name) => args.extend([format!("--{name}"), item.to_owned()]),
        }
        args
    }
}

impl Model {
    /// Opens the map before a run of `workflow`, or the empty map of `custom`, on the work item `work`, from the new
    /// screen, and gives it to read.
    pub(super) fn open_preview(&mut self, workflow: Option<String>, work: Work) -> Option<Open> {
        let View::New(new) = std::mem::replace(&mut self.view, View::Home) else {
            return None;
        };
        self.previews += 1;
        let id = self.previews;
        self.view = View::Preview(Box::new(Preview {
            id,
            workflow: workflow.clone(),
            work,
            state: Read::Reading,
            new,
            running: false,
            changes: Changes::default(),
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
                workflows: preview.workflow.iter().cloned().collect(),
                cursor: 0,
                under: Vec::new(),
                adding: None,
            })
            .into();
        if let Some(chain) = self.chain_mut() {
            map::open_down(chain);
        }

        true
    }

    /// The arrows on a map before a run: `←` and `→` move the cursor, and `↑` and `↓` the cursor of the list of `+`.
    pub(super) fn move_preview(&mut self, to: Move) {
        if let Some(chain) = self.chain_mut() {
            chain.go(to);
        }
    }

    /// The arrows on a map before a run that shows as a list, as `Chain::go_list()` says.
    pub fn move_preview_list(&mut self, to: Move) {
        if let Some(chain) = self.chain_mut() {
            chain.go_list(to);
        }
    }

    /// `enter` on a map before a run: in the list of `+`, adds its workflow to the chain, and gives the change of the
    /// script of the chain. Else it goes down into the workflow of the box of the cursor.
    pub(super) fn descend_preview(&mut self) -> Option<Open> {
        let chain = self.chain_mut()?;

        if chain.adding.is_some() {
            let changed = chain.add()?;
            return self.changed(changed);
        }
        chain.down();

        None
    }

    /// `+` on the chain of a map before a run: opens the list of the workflows to add. It does nothing while a start of
    /// `R` runs.
    pub(super) fn open_adding(&mut self) {
        if let View::Preview(preview) = &mut self.view
            && !preview.running
            && let Some(chain) = preview.state.ready_mut()
        {
            chain.open_list();
        }
    }

    /// `-` on the chain of a map before a run: removes the last workflow, and gives the change of the script of the
    /// chain. It does nothing while the list of `+` is open, and while a start of `R` runs.
    pub fn remove_from_chain(&mut self) -> Option<Open> {
        let View::Preview(preview) = &mut self.view else {
            return None;
        };
        if preview.running {
            return None;
        }
        let changed = preview.state.ready_mut()?.remove()?;

        self.changed(changed)
    }

    /// The change of the chain of the map before a run that shows: the script that its folder gets, else the note that
    /// says why the chain did not change.
    fn changed(&mut self, changed: Result<Option<String>, Note>) -> Option<Open> {
        let id = self.preview_id()?;

        match changed {
            Ok(script) => Some(Open::Chain { id, script }),
            Err(note) => {
                self.note = Some(note);
                None
            }
        }
    }

    /// `esc` on a map before a run: closes the list of `+`, else goes up a level, and from the chain back to the new
    /// screen.
    pub(super) fn up_preview(&mut self) {
        if self
            .chain_mut()
            .is_some_and(|chain| chain.adding.take().is_some() || chain.under.pop().is_some())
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

    /// `R` on a map before a run: the command that runs its workflow, or the script of its chain of two or more
    /// workflows, on the work item, in the background, with `--serves <ID>` for a todo and `--serves <slug>` for a
    /// contract, which goes as the text of `harness parley show`. For an empty chain, in `main`, and for a workflow with no text argument, the key line says why it does not
    /// run. It gives nothing while a start of `R` runs, while the list of `+` is open, before the read, and for a work
    /// item with no letter or digit.
    pub fn run(&mut self) -> Option<Open> {
        let View::Preview(preview) = &mut self.view else {
            return None;
        };
        let chain = preview.state.ready()?;

        if preview.running || chain.adding.is_some() {
            return None;
        }
        if chain.workflows.is_empty() {
            self.note = Some(Note::Hint(EMPTY.to_owned()));
            return None;
        }
        let Some(dir) = &chain.plan.dir else {
            self.note = Some(Note::Hint("select a project".to_owned()));
            return None;
        };
        let checked = match &chain.workflows[..] {
            [workflow] => chain
                .usage(workflow)
                .map(|usage| (workflow.as_str(), usage)),
            _ => Ok((chain::CHAIN, chain::usage())),
        };
        let (workflow, usage) = match checked {
            Ok(checked) => checked,
            Err(note) => {
                self.note = Some(note);
                return None;
            }
        };
        let Some(text) = &usage.text else {
            self.note = Some(Note::Hint(format!("{workflow} takes no work item")));
            return None;
        };
        let item = match (&preview.work, preview.work.text()) {
            (_, Some(text)) => LaunchItem::Text(text.trim().to_owned()),
            (Work::Contract { slug, .. }, None) => LaunchItem::Contract(slug.clone()),
            (Work::Typed(_) | Work::Todo { .. }, None) => return None,
        };

        if matches!(&item, LaunchItem::Text(text) if !text.chars().any(char::is_alphanumeric)) {
            return None;
        }
        let mut args: Vec<String> = [workflow, "--background", "--json"]
            .map(String::from)
            .to_vec();

        match preview.work.serves() {
            Some(Serves::Todo(id)) => args.extend(["--serves".to_owned(), id.to_string()]),
            Some(Serves::Parley(slug)) => args.extend(["--serves".to_owned(), slug]),
            None => {}
        }

        if usage.repo {
            args.extend(["--repo".to_owned(), dir.display().to_string()]);
        }
        let text = text.clone();
        preview.running = true;
        let id = preview.id;
        // The newest start comes first.
        self.starts.insert(
            0,
            RunStart {
                preview: id,
                workflow: workflow.to_owned(),
                title: preview.work.title().to_owned(),
                run: None,
            },
        );

        Some(Open::Run(Launch {
            id,
            args,
            item,
            text,
        }))
    }

    /// Takes the end of the start of `R` of the map `id` of `project`, and gives whether it is of the selected project.
    /// A run that started, with its run ID, goes to home from the new screen and from a map before a run, where its line
    /// shows, until a read has the run, also the last read. Else the line goes, and the key line shows the error.
    pub fn ran(&mut self, project: &str, id: u64, started: Result<String, String>) -> bool {
        if project != self.project().name {
            return false;
        }

        if let View::Preview(preview) = &mut self.view
            && preview.id == id
        {
            preview.running = false;
        }

        match started {
            Ok(run) => {
                if let Some(start) = self.starts.iter_mut().find(|start| start.preview == id) {
                    start.run = Some(run);
                }
                self.end_starts();
                if matches!(self.view, View::Preview(_) | View::New(_)) {
                    self.view = View::Home;
                }
            }
            Err(error) => {
                self.starts.retain(|start| start.preview != id);
                self.note = Some(Note::Failed(error));
            }
        }

        true
    }
}
