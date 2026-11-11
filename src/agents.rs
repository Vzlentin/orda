//! The agents of home: khan and the parleys under the project agent, from the watch of the tree of the host, and the
//! thread that watches the tree, so that the watch blocks no key and no draw.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use crate::env::Env;
use crate::follow::{self, Handle, Post};
use crate::host::{self, Error, Kind, Node, PROJECT_AGENT, TodoState, Tree, TreeEvent, View};
use crate::model::agent::Target;
use crate::model::{Agent, AgentPlace, AgentState, Host, Role, Watch};
use crate::parley::{self, CONTRACT};
use crate::todos::{self, Sorter};

/// The name of the khan child.
pub const KHAN: &str = "khan";

/// The start of the name of a parley child, before its slug.
pub const PARLEY: &str = "parley: ";

/// The start of the ID of the node of a workflow run.
const RUN: &str = "task:wf:";

/// The time from the end of a watch to the next try.
const RETRY: Duration = Duration::from_secs(5);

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
/// the slug. It is at its first decision with no answer, else at its state. A parley whose file has the status
/// `contract`, and a closed parley, have no line.
pub fn parley(node: &Node, slug: &str, file: Option<&parley::File>) -> Option<Agent> {
    let state = state(node)?;

    if file.is_some_and(|file| file.status.as_deref() == Some(CONTRACT)) {
        return None;
    }

    let title = file
        .and_then(|file| file.title.clone())
        .unwrap_or_else(|| slug.to_owned());
    let place = file
        .and_then(|file| {
            let m = file.decisions.len();
            let at = file
                .decisions
                .iter()
                .position(|decision| decision.answer.is_none())?;

            Some(AgentPlace::Question { n: at + 1, m })
        })
        .unwrap_or(AgentPlace::State);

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

/// The slugs of the parley nodes under the project agent of `tree`, in any state.
fn parleys(tree: &Tree) -> Vec<String> {
    tree.nodes()
        .iter()
        .filter(|node| node.parent.as_deref() == Some(PROJECT_AGENT))
        .filter_map(|node| node.name.strip_prefix(PARLEY))
        .map(String::from)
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

/// An update of the watch of the `Watcher` with the ID `watcher`.
#[derive(Debug)]
pub struct Report {
    pub watcher: u64,
    pub update: Update,
}

/// The thread that watches the tree of one project, and tries again `RETRY` after a watch ends. It starts with no
/// host. It reports the agents, the open todos and the state of the classifier after each change of the tree, and no
/// host or an error only when it differs from the last state that it reported. It ends with its `Watcher`, and reports
/// nothing after the drop.
#[derive(Debug)]
pub struct Watcher {
    handle: Handle,
    /// Its drop ends the wait before the next try.
    _stop: Sender<()>,
}

impl Watcher {
    /// Starts the watch of `project`, which sends its reports to `reports`.
    pub fn start<M: From<Report> + Send + 'static>(
        env: Env,
        project: String,
        reports: Sender<M>,
    ) -> Watcher {
        let (handle, post) = follow::pair(reports);
        let (stop, stopped) = mpsc::channel();
        let mut outbox = Outbox {
            post,
            last: Host::Absent,
        };

        thread::spawn(move || watch(&env, &project, &stopped, &mut outbox));

        Watcher {
            handle,
            _stop: stop,
        }
    }

    /// The ID that its reports carry.
    pub fn id(&self) -> u64 {
        self.handle.id()
    }
}

/// Where the thread of a `Watcher` sends its reports, with the last state of the host that it sent.
struct Outbox<M> {
    post: Post<M>,
    last: Host,
}

impl<M: From<Report>> Outbox<M> {
    /// Sends `update`, except no host or an error equal to the last state of the host. It breaks after the drop of the
    /// `Watcher`, or when the app is gone.
    fn send(&mut self, update: Update) -> ControlFlow<()> {
        if let Update::Host(host) = &update {
            if *host == self.last && !matches!(host, Host::Watched(_)) {
                return ControlFlow::Continue(());
            }
            self.last = host.clone();
        }

        self.post.send(M::from(Report {
            watcher: self.post.id(),
            update,
        }))
    }
}

/// The state of the host after a watch that ended with `error`: no host when there is none or when it closed the
/// connection, else the error.
fn down(error: Error) -> Host {
    match error {
        Error::Absent | Error::Closed => Host::Absent,
        Error::Failed(error) => Host::Error(error),
    }
}

/// Watches the tree of `project` until the drop of the `Watcher`.
fn watch<M: From<Report>>(env: &Env, project: &str, stop: &Receiver<()>, outbox: &mut Outbox<M>) {
    let mut tasks = HashMap::new();

    loop {
        let ControlFlow::Continue(host) = follow(env, project, &mut tasks, outbox) else {
            return;
        };

        if outbox.send(Update::Host(host)).is_break() {
            return;
        }

        match stop.recv_timeout(RETRY) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// One watch of the tree: it reports the agents and the todos after the reply and after each event, and `Runs` after
/// an event of a run node. It watches each new khan once for its work item. It asks the classifier about the open
/// todos with no answer, and reports again after its reply. It gives the state of the host when the watch ends, and
/// breaks after the drop of the `Watcher`.
fn follow<M: From<Report>>(
    env: &Env,
    project: &str,
    tasks: &mut HashMap<String, Option<String>>,
    outbox: &mut Outbox<M>,
) -> ControlFlow<(), Host> {
    let (mut connection, mut tree) = match host::watch_tree(env, project) {
        Ok(opened) => opened,
        Err(error) => return ControlFlow::Continue(down(error)),
    };

    outbox.post.hold(connection.socket().ok())?;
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
            Update::Host(Host::Watched(Watch {
                agents: agents.clone(),
                todos: sorter.todos(&open),
                classifier: sorter.classifier(),
                parleys: parleys.clone(),
            }))
        };

        outbox.send(watched(&sorter))?;

        if sorter.ask(env, project, &open) {
            outbox.send(watched(&sorter))?;
        }

        let changed = match connection.event::<TreeEvent>() {
            Ok(event) => tree.apply(event),
            Err(error) => return ControlFlow::Continue(down(error)),
        };

        if changed.iter().any(|id| id.starts_with(RUN)) {
            outbox.send(Update::Runs)?;
        }
    }
}
