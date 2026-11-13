//! The agents of home: khan and the parleys under the project agent, from the watch of the tree of the host, and the
//! thread that watches the tree, so that the watch blocks no key and no draw.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::mpsc::Sender;

use crate::env::Env;
use crate::host::{
    self, Connection, Error, Kind, Node, PROJECT_AGENT, TodoState, Tree, TreeEvent, View,
};
use crate::model::agent::Target;
use crate::model::{Agent, AgentPlace, AgentState, Host, ParleyNode, Role, Watch};
use crate::parley::{self, Stage};
use crate::todos::{self, Sorter};
use crate::watch::{self, Outbox, Report, Watcher};

/// The name of the khan child.
pub const KHAN: &str = "khan";

/// The start of the name of a parley child, before its slug.
pub const PARLEY: &str = "parley: ";

/// The start of the ID of the node of a workflow run.
const RUN: &str = "task:wf:";

/// The kind of the entry of a user message.
const USER: &str = "pi.user";

/// The line that comes before the prompts in the first message of a spawn.
const TASK: &str = "Task:";

/// The state of `node` as an agent of home, or nothing for a run node and a closed agent.
fn state(node: &Node) -> Option<AgentState> {
    match node.kind {
        Kind::Agent { state } => state.agent(),
        Kind::Run { .. } => None,
    }
}

/// The line of khan of `node`, whose work item is `task` when its view gave one, else its first todo, else `khan`. It
/// is where its `doing` todo is, else at its state. An idle khan whose todos are all `done` or `dropped`, and a
/// closed khan, have no line. An idle khan with no todo has a line, because it waits for the user.
pub fn khan(node: &Node, task: Option<&str>) -> Option<Agent> {
    let state = state(node)?;
    let done = !node.todos.is_empty()
        && node
            .todos
            .iter()
            .all(|todo| matches!(todo.state, TodoState::Done | TodoState::Dropped));

    if state == AgentState::Idle && done {
        return None;
    }

    let title = task
        .or_else(|| node.todos.first().map(|todo| todo.text.as_str()))
        .unwrap_or(KHAN)
        .to_owned();
    let place = node
        .todos
        .iter()
        .find(|todo| todo.state == TodoState::Doing)
        .map_or(AgentPlace::State, |todo| {
            AgentPlace::Doing(todo.text.clone())
        });

    Some(Agent {
        id: node.id.clone(),
        role: Role::Khan,
        title,
        state,
        place,
        todos: node.todos.iter().map(host::Todo::task).collect(),
    })
}

/// The line of the parley `slug` of `node`, with its parley file `file`. Its work item is the title of the file, else
/// the slug. It is at its first decision with no answer, at the read-back when the file is open and each decision has
/// an answer, else at its state. A parley whose file has the status `contract`, and a closed parley, have no line.
pub fn parley(node: &Node, slug: &str, file: Option<&parley::File>) -> Option<Agent> {
    let state = state(node)?;

    let place = match Stage::of(file) {
        Stage::Contract => return None,
        Stage::ReadBack => AgentPlace::ReadBack,
        Stage::Question { at: Some((n, m)) } => AgentPlace::Question { n, m },
        Stage::Question { at: None } => AgentPlace::State,
    };
    let title = file
        .and_then(|file| file.title.clone())
        .unwrap_or_else(|| slug.to_owned());

    Some(Agent {
        id: node.id.clone(),
        role: Role::Parley,
        title,
        state,
        place,
        todos: node.todos.iter().map(host::Todo::task).collect(),
    })
}

/// The work item of a spawn from the view of its conversation: the first line that is not blank after the line `Task:`
/// of its first user message. Nothing when the window of the view does not start the transcript.
pub fn task(view: &View) -> Option<String> {
    if view.before.is_some() {
        return None;
    }

    let text = view
        .entries
        .iter()
        .find(|entry| entry.kind == USER)?
        .text()?;
    let mut lines = text.lines().skip_while(|line| *line != TASK).skip(1);

    lines
        .find(|line| !line.trim().is_empty())
        .map(|line| line.trim().to_owned())
}

/// Whether `node` is khan under the project agent.
fn is_khan(node: &Node) -> bool {
    node.parent.as_deref() == Some(PROJECT_AGENT) && node.name == KHAN
}

/// The lines of the agents of `tree`, in tree order: khan, with the work items of `tasks` by node ID, and each parley,
/// with its parley file.
pub fn lines(env: &Env, tree: &Tree, tasks: &HashMap<String, Option<String>>) -> Vec<Agent> {
    tree.nodes()
        .iter()
        .filter(|node| node.parent.as_deref() == Some(PROJECT_AGENT))
        .filter_map(|node| {
            if is_khan(node) {
                return khan(node, tasks.get(&node.id).and_then(Option::as_deref));
            }

            let slug = node.name.strip_prefix(PARLEY)?;

            parley(node, slug, parley::read(env, slug).as_ref())
        })
        .collect()
}

/// The parley nodes under the project agent of `tree`, in any state.
fn parleys(tree: &Tree) -> Vec<ParleyNode> {
    tree.nodes()
        .iter()
        .filter(|node| node.parent.as_deref() == Some(PROJECT_AGENT))
        .filter_map(|node| {
            let slug = node.name.strip_prefix(PARLEY)?;

            Some(ParleyNode {
                id: node.id.clone(),
                slug: slug.to_owned(),
            })
        })
        .collect()
}

/// What the watch of the tree of a project gives.
#[derive(Debug)]
pub enum Update {
    /// The state of the watch: its agents, its open todos and the state of the classifier while it runs, else no host
    /// or the error that ended it.
    Host(Host),
    /// A run node came, changed or went: the runs need a read.
    Runs,
}

impl From<Host> for Update {
    fn from(host: Host) -> Update {
        Update::Host(host)
    }
}

impl watch::Update for Update {
    type Value = Watch;
}

/// Starts the watch of the tree of `project`, which sends its reports to `reports`. It reports the agents, the open
/// todos and the state of the classifier after each change of the tree, and no host or an error only when it differs
/// from the last state that it reported.
pub fn watch<M: From<Report<Update>> + Send + 'static>(
    env: Env,
    project: String,
    reports: Sender<M>,
) -> Watcher {
    let mut tasks = HashMap::new();

    Watcher::start(
        env,
        project,
        reports,
        host::watch_tree,
        move |env, project, connection, tree, outbox| {
            follow(env, project, &mut tasks, connection, tree, outbox)
        },
    )
}

/// One watch of the tree: it reports the agents and the todos after the reply and after each event, and `Runs` after
/// an event of a run node of workflows or of a node under one. It watches each new khan once for its work item. It
/// asks the classifier about the open todos with no answer, and reports again after its reply. It gives the error that
/// ends the watch, and breaks after the drop of the `Watcher`.
fn follow<M: From<Report<Update>>>(
    env: &Env,
    project: &str,
    tasks: &mut HashMap<String, Option<String>>,
    mut connection: Connection,
    mut tree: Tree,
    outbox: &mut Outbox<M, Update>,
) -> ControlFlow<(), Error> {
    let mut sorter = Sorter::default();

    loop {
        for node in tree.nodes() {
            if is_khan(node) && state(node).is_some() && !tasks.contains_key(&node.id) {
                let view = host::watch(env, project, &Target::Handle(node.id.clone()));
                tasks.insert(
                    node.id.clone(),
                    view.ok().and_then(|watched| task(&watched.view)),
                );
            }
        }

        let agents = lines(env, &tree, tasks);
        let open = todos::open(&tree);
        let parleys = parleys(&tree);
        let watched = |sorter: &Sorter| {
            Host::Watched(Watch {
                agents: agents.clone(),
                todos: sorter.todos(&open),
                classifier: sorter.classifier(),
                parleys: parleys.clone(),
            })
        };

        outbox.send(watched(&sorter))?;

        if sorter.ask(env, project, &open) {
            outbox.send(watched(&sorter))?;
        }

        let event = match connection.event::<TreeEvent>() {
            Ok(event) => event,
            Err(error) => return ControlFlow::Continue(error),
        };
        let gone = match &event {
            TreeEvent::Removed { removed } => removed.iter().any(|id| tree.under(id, RUN)),
            TreeEvent::Nodes { .. } => false,
        };
        let changed = tree.apply(event);

        if gone || changed.iter().any(|id| tree.under(id, RUN)) {
            outbox.post(Update::Runs)?;
        }
    }
}
