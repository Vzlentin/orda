//! The agents of home: khan and the parleys under the project agent, from the watch of the tree of the host, the count
//! of its live agents, and the thread that watches the tree, so that the watch blocks no key and no draw.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::mpsc::Sender;

use crate::env::Env;
use crate::host::{
    self, Connection, Entry, Error, Kind, Node, PROJECT_AGENT, TodoState, Tree, TreeEvent, View,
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

/// The state of `node` as an agent of home, or nothing for a run node and an ended agent.
fn state(node: &Node) -> Option<AgentState> {
    match node.kind {
        Kind::Agent { state } => state.agent(),
        Kind::Run => None,
    }
}

/// The line of khan of `node`, whose work item is the title of `work` when its view gave one, else its first todo,
/// else `khan`, and which works on it since the time of `work`. It is where its `doing` todo is, else at its state. An
/// idle khan whose todos are all `done` or `dropped`, and a ended khan, have no line. An idle khan with no todo has a
/// line, because it waits for the user.
pub fn khan(node: &Node, work: Option<&Work>) -> Option<Agent> {
    let state = state(node)?;
    let done = !node.todos.is_empty()
        && node
            .todos
            .iter()
            .all(|todo| matches!(todo.state, TodoState::Done | TodoState::Dropped));

    if state == AgentState::Idle && done {
        return None;
    }

    let title = work
        .and_then(|work| work.title.as_deref())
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
        since: work.and_then(|work| work.since),
    })
}

/// The line of the parley `slug` of `node`, with its parley file `file`. Its work item is the title of the file, else
/// the slug. It is at its first decision with no answer, at the read-back when the file is open and each decision has
/// an answer, else at its state. A parley whose file has the status `contract`, and an ended parley, have no line.
pub fn parley(node: &Node, slug: &str, file: Option<&parley::File>) -> Option<Agent> {
    let state = state(node)?;

    let place = match Stage::of(file) {
        Stage::Contract => return None,
        Stage::ReadBack => AgentPlace::ReadBack,
        Stage::Question { at: Some((n, m)) } => AgentPlace::Question { n, m },
        Stage::Question { at: None } => AgentPlace::State,
    };
    let title = parley::title_or(file, slug).to_owned();

    Some(Agent {
        id: node.id.clone(),
        role: Role::Parley,
        title,
        state,
        place,
        todos: node.todos.iter().map(host::Todo::task).collect(),
        since: None,
    })
}

/// The work item of a spawn and the time it started, from the view of its conversation.
#[derive(Clone, Debug, Default)]
pub struct Work {
    pub title: Option<String>,
    pub since: Option<u64>,
}

impl Work {
    /// The work of the view of a conversation: the first line that is not blank after the line `Task:` of its first
    /// user message, and the time of that message in epoch milliseconds. Nothing when the window of the view does not
    /// start the transcript.
    pub fn of(view: &View) -> Work {
        let Some(first) = first_user(view) else {
            return Work::default();
        };

        Work {
            title: first.text().and_then(|text| task(&text)),
            since: first.timestamp(),
        }
    }
}

/// The first user message of the view of a conversation. Nothing when the window of the view does not start the
/// transcript.
fn first_user(view: &View) -> Option<&Entry> {
    if view.before.is_some() {
        return None;
    }

    view.entries.iter().find(|entry| entry.kind == USER)
}

/// The number of live agents of `nodes`: the agent nodes that are busy in any place of the tree, or idle as a child of
/// the project agent, but the project agent, which the host keeps for as long as it runs. A node in an unknown state
/// reads idle.
pub fn live(nodes: &[Node]) -> usize {
    nodes
        .iter()
        .filter(|node| node.id != PROJECT_AGENT)
        .filter(|node| match state(node) {
            Some(AgentState::Busy) => true,
            Some(AgentState::Idle) => under_project_agent(node),
            _ => false,
        })
        .count()
}

/// The work item in the text of a user message: the first line that is not blank after the line `Task:`.
fn task(text: &str) -> Option<String> {
    let mut lines = text.lines().skip_while(|line| *line != TASK).skip(1);

    lines
        .find(|line| !line.trim().is_empty())
        .map(|line| line.trim().to_owned())
}

/// Whether `node` is a direct child of the project agent.
fn under_project_agent(node: &Node) -> bool {
    node.parent.as_deref() == Some(PROJECT_AGENT)
}

/// Whether `node` is khan under the project agent.
fn is_khan(node: &Node) -> bool {
    under_project_agent(node) && node.name == KHAN
}

/// The slug of `node` when it is a parley under the project agent.
fn parley_slug(node: &Node) -> Option<&str> {
    if !under_project_agent(node) {
        return None;
    }

    node.name.strip_prefix(PARLEY)
}

/// The lines of the agents of `tree`, in tree order: khan, with the work items and their starts of `tasks` by node ID,
/// and each parley, with its parley file.
pub fn lines(env: &Env, tree: &Tree, tasks: &HashMap<String, Work>) -> Vec<Agent> {
    tree.nodes()
        .iter()
        .filter_map(|node| {
            if is_khan(node) {
                return khan(node, tasks.get(&node.id));
            }

            let slug = parley_slug(node)?;

            parley(node, slug, parley::read(env, slug).as_ref())
        })
        .collect()
}

/// The parley nodes under the project agent of `tree`, in any state.
fn parleys(tree: &Tree) -> Vec<ParleyNode> {
    tree.nodes()
        .iter()
        .filter_map(|node| {
            let slug = parley_slug(node)?;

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
    /// A parley node came, changed or went, and no run node: the parley folder needs a read.
    Parleys,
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

/// One watch of the tree: it reports the agents and the todos after the reply and after each event, `Runs` after an
/// event of a run node of workflows or of a node under one, and else `Parleys` after an event of a parley node. It
/// watches each new khan once for its work item. It asks the classifier about the open todos with no answer, and
/// reports again after its reply. It gives the error that ends the watch, and breaks after the drop of the `Watcher`.
fn follow<M: From<Report<Update>>>(
    env: &Env,
    project: &str,
    tasks: &mut HashMap<String, Work>,
    mut connection: Connection,
    mut tree: Tree,
    outbox: &mut Outbox<M, Update>,
) -> ControlFlow<(), Error> {
    let mut sorter = Sorter::default();
    let version = connection.version();
    let mut runs = Vec::new();

    loop {
        for node in tree.nodes() {
            if is_khan(node) && state(node).is_some() && !tasks.contains_key(&node.id) {
                let view = host::watch(env, project, &Target::Handle(node.id.clone())).ok();
                let view = view.as_ref().map(|watched| &watched.view);
                tasks.insert(node.id.clone(), view.map(Work::of).unwrap_or_default());
            }
        }

        let agents = lines(env, &tree, tasks);
        let open = todos::open(&tree);
        let parleys = parleys(&tree);
        let live = live(tree.nodes());
        let watched = |sorter: &Sorter| {
            Host::Watched(Watch {
                agents: agents.clone(),
                todos: sorter.todos(&open),
                classifier: sorter.classifier(),
                parleys: parleys.clone(),
                version,
                live,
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
        if let Some(update) = apply(&mut tree, event, &mut runs) {
            outbox.post(update)?;
        }
    }
}

/// Applies `event` to `tree`, and gives the read that it needs: `Runs` when a touched node is a run node or under one,
/// else `Parleys` when a touched node is a parley node, else nothing. `Runs` wins, because a read of the runs also
/// reads the parley folder. A removed node is tested in the tree before the event, and a changed node after it.
/// `runs` has the run nodes that the event just before changed, and after the call those that `event` changed. A
/// removed node under one of them needs no read: the host sends the changed nodes, then the removed nodes, of one pass,
/// so the read for the run node covers the removal.
fn apply(tree: &mut Tree, event: TreeEvent, runs: &mut Vec<String>) -> Option<Update> {
    let removed = match &event {
        TreeEvent::Removed { removed } => {
            let removed: Vec<String> = removed
                .iter()
                .filter(|id| {
                    !tree
                        .ancestors(id)
                        .skip(1)
                        .any(|ancestor| runs.iter().any(|run| run == ancestor))
                })
                .cloned()
                .collect();
            touched(tree, &removed)
        }
        TreeEvent::Nodes { .. } => None,
    };
    let changed = tree.apply(event);
    *runs = changed
        .iter()
        .filter(|id| id.starts_with(RUN))
        .cloned()
        .collect();
    let changed = touched(tree, &changed);

    match (removed, changed) {
        (Some(Update::Runs), _) | (_, Some(Update::Runs)) => Some(Update::Runs),
        (removed, changed) => removed.or(changed),
    }
}

/// The read that the nodes `ids` of `tree` need: `Runs` when one is a run node or under one, else `Parleys` when one is
/// a parley node, else nothing.
fn touched(tree: &Tree, ids: &[String]) -> Option<Update> {
    if ids.iter().any(|id| tree.under(id, RUN)) {
        return Some(Update::Runs);
    }

    tree.nodes()
        .iter()
        .any(|node| ids.contains(&node.id) && parley_slug(node).is_some())
        .then_some(Update::Parleys)
}
