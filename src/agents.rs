//! The agents of home: the lines of khan, each with the work item of its conversation and the labels of its node, the other agent nodes under
//! the host agent, with the parley of the label of each, and each Pi session with the agents under it, from the watch of the tree of the host; the count of its live agents; the read of the runs that a
//! change of a run node asks for; and the thread that watches the tree and starts the host when none listens, so that the watch blocks no key and no draw.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::mpsc::Sender;

use crate::env::Env;
use crate::host::{
    self, Connection, Entry, Error, HOST_AGENT, Kind, Node, SessionState, TodoState, Tree,
    TreeEvent, View,
};
use crate::model::agent::Target;
use crate::model::{Agent, AgentPlace, AgentState, ChildNode, Host, Label, Role, Session, Watch};
use crate::watch::{self, Outbox, Report, Watcher};

/// The name of the khan child.
pub const KHAN: &str = "khan";

/// The start of the name of an envoy child that Orda spawns, before the slug of its parley.
pub const ENVOY: &str = "envoy: ";

/// The name that harness gives a Pi session that has no name of its own.
const UNNAMED: &str = "Pi session";

/// The start of the ID of the node of a workflow run.
const RUN: &str = "task:wf:";

/// The kind of the entry of a user message.
const USER: &str = "pi.user";

/// The line that comes before the prompts in the first message of a spawn.
const TASK: &str = "Task:";

/// The state of `node` as an agent of home, or nothing for a run node, a session node and an ended agent.
fn state(node: &Node) -> Option<AgentState> {
    match &node.kind {
        Kind::Agent { state } => state.agent(),
        Kind::Session { .. } | Kind::Run => None,
    }
}

/// Whether each of `todos` is `done` or `dropped`.
fn settled(todos: &[host::Todo]) -> bool {
    todos
        .iter()
        .all(|todo| matches!(todo.state, TodoState::Done | TodoState::Dropped))
}

/// The line of khan of `node`, whose work item is the title of `work` when its view gave one, else its first todo,
/// else `khan`, and which works on it since the time of `work`, in the conversation of `work`. It is where its `doing`
/// todo is, else at its state. An idle khan whose todos are all `done` or `dropped`, and a ended khan, have no line. An
/// idle khan with no todo has a line, because it waits for the user.
pub fn khan(node: &Node, work: Option<&Work>) -> Option<Agent> {
    let state = state(node)?;
    let done = !node.todos.is_empty() && settled(&node.todos);

    if state == AgentState::Idle && done {
        return None;
    }

    let title = work
        .and_then(|work| work.title.as_deref())
        .or_else(|| node.todos.first().map(|todo| todo.text.as_str()))
        .unwrap_or(KHAN)
        .to_owned();

    Some(Agent {
        id: node.id.clone(),
        role: Role::Khan,
        title,
        state,
        place: place(node),
        todos: node.todos.iter().map(host::Todo::task).collect(),
        since: work.and_then(|work| work.since),
        conversation: work.and_then(|work| work.conversation.clone()),
        labels: node.labels.clone(),
    })
}

/// Where the agent of `node` is: at its `doing` todo, else at its state.
fn place(node: &Node) -> AgentPlace {
    node.todos
        .iter()
        .find(|todo| todo.state == TodoState::Doing)
        .map_or(AgentPlace::State, |todo| {
            AgentPlace::Doing(todo.text.clone())
        })
}

/// The Pi sessions of `tree`, in tree order: each with its name, or its folder when its name is `Pi session`, whether
/// it is busy, and the agents under it.
pub fn sessions(tree: &Tree) -> Vec<Session> {
    tree.nodes()
        .iter()
        .filter_map(|node| match &node.kind {
            Kind::Session { state, cwd } => {
                let mut agents = Vec::new();
                descend(tree, &node.id, 1, &mut agents);
                Some(Session {
                    id: node.id.clone(),
                    title: if node.name == UNNAMED {
                        cwd.clone()
                    } else {
                        node.name.clone()
                    },
                    busy: *state == SessionState::Busy,
                    agents,
                })
            }
            Kind::Agent { .. } | Kind::Run => None,
        })
        .collect()
}

/// Adds to `agents` the line of each agent node under `parent` at `depth`, depth first in tree order, each followed by
/// the agents under it. An ended agent has no line, but the agents under it do.
fn descend(tree: &Tree, parent: &str, depth: usize, agents: &mut Vec<Agent>) {
    for node in tree.nodes() {
        if node.parent.as_deref() != Some(parent) || !matches!(node.kind, Kind::Agent { .. }) {
            continue;
        }
        if let Some(state) = state(node) {
            agents.push(Agent {
                id: node.id.clone(),
                role: Role::Agent { depth },
                title: node.name.clone(),
                state,
                place: place(node),
                todos: node.todos.iter().map(host::Todo::task).collect(),
                since: None,
                conversation: None,
                labels: node.labels.clone(),
            });
        }
        descend(tree, &node.id, depth + 1, agents);
    }
}

/// The work item of a spawn and the time it started, from the view of its conversation, and the ID of that
/// conversation.
#[derive(Clone, Debug, Default)]
pub struct Work {
    pub title: Option<String>,
    pub since: Option<u64>,
    pub conversation: Option<String>,
}

impl Work {
    /// The work of the view of a conversation: the first line that is not blank after the line `Task:` of its first
    /// user message, the time of that message in epoch milliseconds, and the ID of the conversation. No title and no
    /// time when the window of the view does not start the transcript.
    pub fn of(view: &View) -> Work {
        let first = first_user(view);

        Work {
            title: first.and_then(Entry::text).and_then(|text| task(&text)),
            since: first.and_then(Entry::timestamp),
            conversation: Some(view.conversation.id.text()),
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
/// the host agent, but the host agent, which the host keeps for as long as it runs. A node in an unknown state
/// reads idle.
pub fn live(nodes: &[Node]) -> usize {
    nodes
        .iter()
        .filter(|node| node.id != HOST_AGENT)
        .filter(|node| match state(node) {
            Some(AgentState::Busy) => true,
            Some(AgentState::Idle) => under_host_agent(node),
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

/// Whether `node` is a direct child of the host agent.
fn under_host_agent(node: &Node) -> bool {
    node.parent.as_deref() == Some(HOST_AGENT)
}

/// Whether `node` is khan under the host agent.
fn is_khan(node: &Node) -> bool {
    under_host_agent(node) && node.name == KHAN
}

/// The slug of the parley of the first label `parley:<slug>` of `node`.
fn served_slug(node: &Node) -> Option<String> {
    node.labels.iter().find_map(|label| match label {
        Label::Parley(slug) => Some(slug.clone()),
        _ => None,
    })
}

/// The lines of khan of `tree`, in tree order, with the work items and their starts of `tasks` by node ID. The model
/// makes the lines of the envoys from their nodes and the store.
pub fn lines(tree: &Tree, tasks: &HashMap<String, Work>) -> Vec<Agent> {
    tree.nodes()
        .iter()
        .filter(|node| is_khan(node))
        .filter_map(|node| khan(node, tasks.get(&node.id)))
        .collect()
}

/// Every agent node under the host agent of `tree` but khan, in any state, each with the slug of the parley that it
/// serves, none when it serves another thing, its state and its todos. The model finds the envoys among them.
pub fn children(tree: &Tree) -> Vec<ChildNode> {
    tree.nodes()
        .iter()
        .filter(|node| under_host_agent(node) && !is_khan(node))
        .filter(|node| matches!(node.kind, Kind::Agent { .. }))
        .map(|node| ChildNode {
            id: node.id.clone(),
            slug: served_slug(node),
            state: state(node),
            settled: settled(&node.todos),
            todos: node.todos.iter().map(host::Todo::task).collect(),
        })
        .collect()
}

/// What the watch of the tree of a project gives.
#[derive(Debug)]
pub enum Update {
    /// The state of the watch: its agents while it runs, else no host, the error of its start of the host, or the
    /// error that ended it.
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

/// Starts the watch of the tree of `project`, which sends its reports to `reports`, and starts the host when none
/// listens. It reports the agents after each change of the tree, and no host, a start that failed or an error only when
/// it differs from the last state that it reported.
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

/// One watch of the tree: it reports the agents after the reply and after each event, `Runs` after an event of a run
/// node of workflows or of a node under one. It watches each new khan once for its work item. It gives the error that
/// ends the watch, and breaks after the drop of the `Watcher`.
fn follow<M: From<Report<Update>>>(
    env: &Env,
    project: &str,
    tasks: &mut HashMap<String, Work>,
    mut connection: Connection,
    mut tree: Tree,
    outbox: &mut Outbox<M, Update>,
) -> ControlFlow<(), Error> {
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

        outbox.send(Host::Watched(Watch {
            agents: lines(&tree, tasks),
            children: children(&tree),
            version,
            live: live(tree.nodes()),
            sessions: sessions(&tree),
        }))?;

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
/// else nothing. A removed node is tested in the tree before the event, and a changed node after it.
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

    removed.or_else(|| touched(tree, &changed))
}

/// The read that the nodes `ids` of `tree` need: `Runs` when one is a run node or under one, else nothing.
fn touched(tree: &Tree, ids: &[String]) -> Option<Update> {
    ids.iter()
        .any(|id| tree.under(id, RUN))
        .then_some(Update::Runs)
}
