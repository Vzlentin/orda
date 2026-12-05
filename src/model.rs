//! The state of the app.

pub mod agent;
pub mod ask;
pub mod board;
pub mod chain;
pub mod confirm;
pub mod contract;
pub mod edit;
pub mod field;
pub mod home;
pub mod knowledge;
pub mod land;
pub mod library;
pub mod log;
pub mod lone;
pub mod map;
pub mod message;
pub mod new;
pub mod note_walk;
pub mod parley;
pub mod people;
pub mod preview;
pub mod read;
pub mod reply;
pub mod rules;
pub mod runs;
pub mod scroll;
pub mod stack;
pub mod stop;
pub mod store;
pub mod thread;
pub mod walk;
pub mod wiki;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use ask::Ask;

use agent::{AgentView, Note, Target, Task};
use board::Board;
use contract::{Parley, Stage};
use edit::{Changes, Part};
use home::{Answers, Opens, Vault};
pub use home::{HomeKey, HomeLine};
use library::Library;
use log::{LogRead, LogView};
use lone::LoneAsk;
use map::Move;
use new::{NewView, Start};
use parley::{ParleyState, ParleyView, ViewStage};
use preview::{Fields, Launch, Preview};
use reply::Draft;
use runs::{Kept, RunStart, Titles};
use stack::Stack;
use walk::{Map, Origin};

use crate::day::Zone;
use crate::hosts::Created;
use crate::project::Served;
use crate::watch::Link;

/// A harness host: a name of `hosts.json`, or `main`, with its directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HarnessHost {
    pub name: String,
    pub dir: PathBuf,
}

/// The status of a run, as `workflows list` and `workflows show` give it: its state, and the result of a run that is
/// `done` or `waiting`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Status {
    pub state: State,
    #[serde(default)]
    pub result: Option<RunResult>,
}

/// What a spawned child serves, in its spawn request: a parley by slug, or a work item of the store by ID. The host
/// turns it into a label of the child.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Serves {
    Parley(String),
    Item(u64),
}

/// A label of an agent node or of a run, which its start gave with `--serves`: `item:<id>` or a bare `<id>` names a
/// work item, `parley:<slug>` names a parley, and another label is text that names nothing.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(from = "String")]
pub enum Label {
    Item(u64),
    Parley(String),
    Text(String),
}

impl From<String> for Label {
    fn from(label: String) -> Label {
        if let Some(slug) = label.strip_prefix("parley:") {
            return Label::Parley(slug.to_owned());
        }

        match label.strip_prefix("item:").unwrap_or(&label).parse() {
            Ok(id) => Label::Item(id),
            Err(_) => Label::Text(label),
        }
    }
}

impl From<&str> for Label {
    fn from(label: &str) -> Label {
        Label::from(label.to_owned())
    }
}

/// The state of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Running,
    EarlierVersion,
    LaterVersion,
    Waiting,
    Done,
    Failed,
    Aborted,
    Orphaned,
}

impl State {
    /// The state as workflows writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            State::Running => "running",
            State::EarlierVersion => "earlier-version",
            State::LaterVersion => "later-version",
            State::Waiting => "waiting",
            State::Done => "done",
            State::Failed => "failed",
            State::Aborted => "aborted",
            State::Orphaned => "orphaned",
        }
    }
}

/// The result of a run that is `done` or `waiting`: the status that its script returned, if any, its exit code, and the
/// score of its last judge, if any.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RunResult {
    #[serde(default)]
    pub status: Option<String>,
    pub code: i64,
    #[serde(default)]
    pub score: Option<Score>,
}

/// A judge score, as a JSON number gives it, so never NaN.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Score(pub f64);

impl Eq for Score {}

impl RunResult {
    /// The score with two decimals, such as `0.83`.
    pub fn score(&self) -> Option<String> {
        self.score.map(|Score(score)| format!("{score:.2}"))
    }
}

impl Status {
    /// The status of a run: the status of its result, else its state.
    pub fn as_str(&self) -> &str {
        self.result
            .as_ref()
            .and_then(|result| result.status.as_deref())
            .unwrap_or(self.state.as_str())
    }

    /// The mark of a run with this status: a `done` run with the status `blocked` stopped, whatever its exit code, and
    /// another `done` run ended well when its result exits 0 or it has no result.
    pub fn mark(&self) -> Mark {
        match self.state {
            State::Running => Mark::AtWork,
            State::Waiting => Mark::NeedsYou,
            State::Done if self.as_str() == "blocked" => Mark::Stopped,
            State::Done if self.result.as_ref().is_none_or(|result| result.code == 0) => {
                Mark::EndedWell
            }
            State::Done
            | State::Failed
            | State::Aborted
            | State::Orphaned
            | State::EarlierVersion
            | State::LaterVersion => Mark::Failed,
        }
    }

    /// Whether the run ended: it is done, failed, or was aborted or orphaned. A waiting run has not ended.
    pub fn ended(&self) -> bool {
        matches!(
            self.state,
            State::Done | State::Failed | State::Aborted | State::Orphaned
        )
    }

    /// Whether another version of workflows saved the run, earlier or later.
    pub fn other_version(&self) -> bool {
        matches!(self.state, State::EarlierVersion | State::LaterVersion)
    }

    /// Whether the run ended, and its result has an exit code that is not 0.
    pub fn exited_non_zero(&self) -> bool {
        self.ended() && self.result.as_ref().is_some_and(|result| result.code != 0)
    }

    /// The judge score of its result, with two decimals.
    pub fn score(&self) -> Option<String> {
        self.result.as_ref().and_then(RunResult::score)
    }
}

/// The mark of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum Mark {
    AtWork,
    NeedsYou,
    EndedWell,
    Failed,
    Open,
    /// A step of a run that was stopped, a run that ended blocked, or a sent message that waits for an answer.
    Stopped,
}

/// Every mark.
const ALL: [Mark; 6] = [
    Mark::AtWork,
    Mark::NeedsYou,
    Mark::EndedWell,
    Mark::Failed,
    Mark::Open,
    Mark::Stopped,
];

impl Mark {
    pub fn symbol(self) -> &'static str {
        match self {
            Mark::AtWork => "◉",
            Mark::NeedsYou => "?",
            Mark::EndedWell => "✓",
            Mark::Failed => "✗",
            Mark::Open => "○",
            Mark::Stopped => "·",
        }
    }

    /// The mark of `symbol`.
    pub fn from_symbol(symbol: &str) -> Option<Mark> {
        ALL.into_iter().find(|mark| mark.symbol() == symbol)
    }
}

impl TryFrom<String> for Mark {
    type Error = String;

    fn try_from(symbol: String) -> Result<Mark, String> {
        Mark::from_symbol(&symbol).ok_or_else(|| format!("not a mark: {symbol}"))
    }
}

/// A line of home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub id: String,
    /// What runs it: the name of its workflow.
    pub workflow: String,
    /// Its work item: the title of the work item or of the parley that a label names, else a label of text, else the
    /// title that workflows gives.
    pub title: String,
    pub status: Status,
    pub place: Place,
    /// When it started, in epoch milliseconds, if workflows gives it.
    pub started: Option<u64>,
    /// Its labels, such as `item:<id>`, which its start gave with `--serves`.
    pub labels: Vec<Label>,
    /// Its branch, when workflows gives one.
    pub branch: Option<String>,
}

/// A line of the library: a run that ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    pub id: String,
    /// When it started, as `MM-DD HH:MM` in the time zone, if workflows gives its start.
    pub when: Option<String>,
    /// What ran it: the name of its workflow. A script from stdin has the workflow `stdin`.
    pub workflow: String,
    /// Its work item.
    pub title: String,
    /// Its result, or how it failed.
    pub status: Status,
    /// The name of the folder of its repository, if it has one.
    pub folder: Option<String>,
    /// Its labels, such as `item:<id>`, which its start gave with `--serves`.
    pub labels: Vec<Label>,
}

impl Ended {
    /// The texts of its line: when, workflow, result, in and title. A missing when or folder is empty.
    pub fn texts(&self) -> [&str; 5] {
        [
            self.when.as_deref().unwrap_or_default(),
            &self.workflow,
            self.status.as_str(),
            self.folder.as_deref().unwrap_or_default(),
            &self.title,
        ]
    }
}

/// The workflow of a run of a script from stdin, which has no line in the library.
const STDIN: &str = "stdin";

/// The runs of `ended` that have a line in the library: all except those of a script from stdin.
fn library(ended: &[Ended]) -> impl Iterator<Item = &Ended> {
    ended.iter().filter(|run| run.workflow != STDIN)
}

/// The runs of one read: the lines of home, and the runs that ended for the library, the newest first. Each run of the
/// list that is not unstarted is on home, or ended, or both.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Runs {
    pub home: Vec<Run>,
    pub ended: Vec<Ended>,
}

/// The view that the frame shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum View {
    Home,
    /// The board of the work items.
    Board(Board),
    Library(Library),
    Map(Box<Map>),
    /// The log of the step of a box of a map, or of a call of that step.
    Log(Box<LogView>),
    Agent(Box<AgentView>),
    Parley(Box<ParleyView>),
    New(Box<NewView>),
    /// The map before a run of a workflow, from the new screen.
    Preview(Box<Preview>),
    /// The views of the store: the knowledge screen, a note, a thread, the source of a rule or the breaks of the vault.
    Store(Box<Stack>),
}

/// What `enter` opens, for the app to read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Open {
    /// The map of the run with this ID.
    Map(String),
    /// The view of this agent.
    Agent(Target),
    /// The parley view of the agent with this handle, an envoy or the khan of an ask, which watches it.
    Parley(String),
    /// The new screen on the contract with this slug.
    Contract(String),
    /// The new screen on the open work item with this ID, from the board.
    Item(u64),
    /// The spawn of an agent on a work item of the new screen.
    Start(Start),
    /// The read of the map before a run of a workflow, or of the empty map of `custom`.
    Preview { id: u64, workflow: Option<String> },
    /// The script of the chain of the map before a run `id`, which its folder gets, or none to remove it.
    Chain { id: u64, script: Option<String> },
    /// The start of a run from a map before the run.
    Run(Launch),
    /// The resume of the run with this ID from its map.
    Resume(String),
    /// The land of the run with this ID on `main` from home.
    Land(String),
    /// The read of a log of a run, for the log view.
    Log(LogRead),
    /// The write of the model of `role` in the table of the folder of the map before a run `id`.
    Role {
        id: u64,
        role: String,
        fields: Fields,
    },
    /// The open of `part` of the folder of the map before a run `id` in the editor.
    Edit { id: u64, part: Part },
    /// The save of the changes of the map before a run `id`.
    Save { id: u64, changes: Changes },
    /// The read of the thread with this ID.
    Thread(u64),
    /// The add of the person `person` to the thread `id`, from the list of `+` of the thread view.
    Join { id: u64, person: u64 },
    /// The read of the names of the notes of the vault and of its index, for the knowledge screen.
    Notes,
    /// The read of the note of the vault with this name.
    Note(String),
    /// The read of the note of the person page that shows, which the vault may not have.
    Person,
    /// The open of the note `name` in the editor, made with `text` when the vault does not have it.
    EditNote { name: String, text: String },
    /// The open of the thread as one file in the editor.
    ThreadFile(Box<message::file::ThreadFile>),
}

/// What the keys do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Each key is a command.
    Commands,
    /// A line where a character types: the open filter line of the library, or the work item line of the new screen.
    Line,
    /// The draft line is open: a character types in it, and `enter` sends it.
    Draft,
    /// The parley view with no draft: a character answers the parley, and `enter` confirms the read-back or opens the
    /// new screen on the contract.
    Letters,
    /// The rules of the knowledge screen with no draft: `y`, `x`, `t`, `c` and `d` decide, retire, edit, create and delete a rule,
    /// and the other keys are commands.
    Rules,
    /// The end of a work item, the land of a run, the stop of an agent or the delete of a rule waits: `y` does it, and
    /// another key does not.
    Confirm,
}

/// The way of `tab`, to the next item, and of `shift tab`, to the item before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Next,
    Back,
}

/// The index after `index` for `↓`, the index before it for `↑`, if there is one. `←` and `→` give none.
fn step(index: usize, to: Move) -> Option<usize> {
    match to {
        Move::Down => index.checked_add(1),
        Move::Up => index.checked_sub(1),
        Move::Left | Move::Right => None,
    }
}

/// A change of the open line: the draft line, or the filter line of the library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Type this character in the open line.
    Type(char),
    /// Erase the last character of the open line.
    Erase,
}

/// Where a run of home is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// The texts of the steps that run, outermost first. It has at least one text.
    Steps(Vec<String>),
    /// The ask of a waiting run, whose first line is not blank.
    Question(Ask),
    /// A run that ended with a repository and that workflows did not sweep, with the judge score of its result, such as
    /// `judge 1.00`, when Orda does not know its work item as done.
    NotOnMain(Option<String>),
    /// A run at `NotOnMain` whose work item Orda knows as done (see `Titles::done`), with the judge score of its result.
    ItemDone(Option<String>),
    /// Its status: a running run with no step that runs and no steps from an earlier read while it runs, a waiting run
    /// with no question, or a run that another version saved.
    Status,
}

/// Where a run of `status` is, from its `question`, its `steps` and its result, or nothing when it is not on home: a
/// run that ended and is not `unswept`. A run is unswept when it has a repository and workflows did not sweep it.
pub fn place(
    status: &Status,
    question: Option<&str>,
    steps: &[String],
    unswept: bool,
) -> Option<Place> {
    match status.state {
        State::Running => {
            let chain = chain(steps);
            Some(if chain.is_empty() {
                Place::Status
            } else {
                Place::Steps(chain)
            })
        }
        State::Waiting => Some(
            question
                .map(Ask::new)
                .filter(|ask| !ask.line().trim().is_empty())
                .map_or(Place::Status, Place::Question),
        ),
        State::EarlierVersion | State::LaterVersion => Some(Place::Status),
        State::Done | State::Failed | State::Aborted | State::Orphaned => {
            unswept.then(|| Place::NotOnMain(status.score().map(|score| format!("judge {score}"))))
        }
    }
}

/// The texts of the steps that run (`◉`), outermost first, from the step lines of a run.
pub fn chain(steps: &[String]) -> Vec<String> {
    steps
        .iter()
        .filter_map(|line| line.trim_start_matches(' ').strip_prefix("◉ "))
        .map(String::from)
        .collect()
}

/// What an agent of home is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Khan,
    Parley,
    /// An agent under a Pi session, `depth` levels below it: 1 for a child of the session.
    Agent {
        depth: usize,
    },
}

impl Role {
    /// What runs the line of the agent.
    pub fn name(self) -> &'static str {
        match self {
            Role::Khan => "khan",
            Role::Parley => "parley",
            Role::Agent { .. } => "agent",
        }
    }

    /// The name of the agent of the role: its row in the tables of the models of the roles, and its error when it
    /// stops at its start.
    pub fn agent(self) -> &'static str {
        match self {
            Role::Khan => "khan",
            Role::Parley => "envoy",
            Role::Agent { .. } => "agent",
        }
    }
}

/// The state of an agent of home. A closed agent is not on home.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentState {
    Busy,
    Idle,
    Error,
}

impl AgentState {
    /// The state as the host writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            AgentState::Busy => "busy",
            AgentState::Idle => "idle",
            AgentState::Error => "error",
        }
    }

    /// The mark of an agent in this state: an idle agent waits for you.
    pub fn mark(self) -> Mark {
        match self {
            AgentState::Busy => Mark::AtWork,
            AgentState::Idle => Mark::NeedsYou,
            AgentState::Error => Mark::Failed,
        }
    }
}

/// Where an agent of home is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentPlace {
    /// The text of the `doing` todo of khan.
    Doing(String),
    /// The first open ask with options of a parley: the number `n`, of the highest number `m` of its asks with
    /// options.
    Question { n: u64, m: u64 },
    /// A parley whose read-back, its ask with no options, is open: it reads the terms back.
    ReadBack,
    /// Its state.
    State,
}

/// A line of home for an agent: khan or an envoy under the host agent, or an agent under a Pi session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agent {
    /// The ID of its node in the tree.
    pub id: String,
    pub role: Role,
    /// Its work item.
    pub title: String,
    pub state: AgentState,
    pub place: AgentPlace,
    /// Its todos, in ID order.
    pub todos: Vec<Task>,
    /// Since when it works on its work item, in epoch milliseconds: for khan, the time of the first user message of its
    /// conversation. Nothing for an envoy, for an agent under a Pi session, and for a khan whose view does not start its transcript.
    pub since: Option<u64>,
    /// The ID of the conversation of khan, which asks its asks of the store: nothing for an envoy, for an agent under a Pi session, and for a khan
    /// whose watch failed.
    pub conversation: Option<String>,
    /// The labels of its node, such as `item:<id>` for khan.
    pub labels: Vec<Label>,
}

/// What a watch of the tree gives home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Watch {
    /// The agents, in tree order.
    pub agents: Vec<Agent>,
    /// Every agent node under the host agent but khan, in any state. The model finds the envoys among them.
    pub children: Vec<ChildNode>,
    /// The protocol number of the host, from the `hello` of the watch.
    pub version: u64,
    /// The number of live agents of the tree: its agent nodes that are busy, or idle as a child of the host agent.
    pub live: usize,
    /// The Pi sessions of the tree, in tree order.
    pub sessions: Vec<Session>,
}

/// A Pi session of the tree: its node ID, its name or its folder, whether it is busy, and the agents under it that
/// have not ended, in tree order, each with its depth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub busy: bool,
    pub agents: Vec<Agent>,
}

/// An agent node under the host agent but khan, which the model can find to be an envoy: its ID in the tree, the slug of the parley that it
/// serves, none when it serves another thing, its state as an agent of home, none once it ended, whether each of its
/// todos is done or dropped, and its todos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChildNode {
    pub id: String,
    pub slug: Option<String>,
    pub state: Option<AgentState>,
    pub settled: bool,
    pub todos: Vec<Task>,
}

/// The watch of the tree of the host, with the agents of home while it runs.
pub type Host = Link<Watch>;

/// The state that the views draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    hosts: Vec<HarnessHost>,
    current: usize,
    branch: Option<String>,
    /// The current directory while no host but `main` has it, until the create of its host.
    unhosted: Option<PathBuf>,
    /// The runs of each project whose first read ended.
    kept: Kept,
    /// The runs that `R` started, the newest first, until a read has them.
    starts: Vec<RunStart>,
    /// The kept runs of the selected project, with the titles of what they serve.
    titled: Runs,
    /// The last titles of the work items and the parleys of the store of the selected project.
    titles: Titles,
    /// The open parleys and the contracts of the store.
    parleys: Vec<Parley>,
    /// The agents of home, from the watch of the tree with the parleys of the store.
    agents: Vec<Agent>,
    /// The open asks of the store with no parley that no run asks.
    asks: Vec<LoneAsk>,
    /// The envoys that Orda stopped at their contract.
    stopped: Vec<String>,
    /// The end of a work item, the land of a run, the stop of an agent, the drop of a parley of home or the delete of a
    /// rule that waits for the confirm.
    confirming: Option<confirm::Confirming>,
    error: Option<String>,
    host: Host,
    /// The watch of the store of the host, or why the host does not serve it.
    store: Link<Served>,
    /// The Git error and the notes that break the structure of the vault of the project.
    vault: Vault,
    view: View,
    /// The line of the cursor of home, until it moves.
    cursor: Option<HomeKey>,
    /// The new lines of home that need you, which the cursor of home has not reached.
    fresh: Vec<HomeKey>,
    note: Option<Note>,
    draft: Option<Draft>,
    /// What the start that runs spawns, until it ends.
    starting: Option<Start>,
    /// The number of maps before a run that opened.
    previews: u64,
    /// Whether the index beside a note unfolds: folded at the start, and kept across notes, views and projects.
    index_open: bool,
    /// The time zone that shows the times.
    zone: Zone,
    /// The time now in epoch milliseconds, from which home shows the age of its lines.
    now: u64,
}

impl Model {
    /// The model with the host at `current` selected, with `branch`, on home, that shows the times in `zone` and the
    /// ages at `now`. It has no run until its first read, and no host until a watch of the tree.
    ///
    /// # Panics
    ///
    /// When `current` is not an index of `hosts`.
    pub fn new(
        hosts: Vec<HarnessHost>,
        current: usize,
        branch: Option<String>,
        zone: Zone,
        now: u64,
    ) -> Model {
        assert!(current < hosts.len(), "no host at {current}");

        Model {
            hosts,
            current,
            branch,
            unhosted: None,
            kept: Kept::default(),
            starts: Vec::new(),
            titled: Runs::default(),
            titles: Titles::default(),
            parleys: Vec::new(),
            agents: Vec::new(),
            asks: Vec::new(),
            stopped: Vec::new(),
            confirming: None,
            error: None,
            host: Link::default(),
            store: Link::default(),
            vault: Vault::default(),
            view: View::Home,
            cursor: None,
            fresh: Vec::new(),
            note: None,
            draft: None,
            starting: None,
            previews: 0,
            index_open: false,
            zone,
            now,
        }
    }

    /// The time zone that shows the times.
    pub fn zone(&self) -> Zone {
        self.zone
    }

    /// The time now in epoch milliseconds.
    pub fn now(&self) -> u64 {
        self.now
    }

    /// Sets the time now to `now`, in epoch milliseconds.
    pub fn set_now(&mut self, now: u64) {
        self.now = now;
    }

    /// The number of live agents of the tree of the host, or 0 with no watch of the tree.
    pub fn live(&self) -> usize {
        self.host.watched().map_or(0, |watch| watch.live)
    }

    /// The hosts, in the order of their digits.
    pub fn hosts(&self) -> &[HarnessHost] {
        &self.hosts
    }

    /// Sets the current directory that no host but `main` has, which home shows while `main` is selected.
    pub fn set_unhosted(&mut self, unhosted: Option<PathBuf>) {
        self.unhosted = unhosted;
    }

    /// The selected host.
    pub fn selected_host(&self) -> &HarnessHost {
        &self.hosts[self.current]
    }

    /// The branch of the selected host, if it has one.
    pub fn branch(&self) -> Option<&str> {
        self.branch.as_deref()
    }

    /// The agents of home, in tree order.
    pub fn agents(&self) -> &[Agent] {
        &self.agents
    }

    /// The Pi sessions of the tree, in tree order, none with no watch of the tree.
    pub fn sessions(&self) -> &[Session] {
        self.host
            .watched()
            .map_or(&[], |watch| watch.sessions.as_slice())
    }

    /// The watch of the tree of the host.
    pub fn host(&self) -> &Host {
        &self.host
    }

    /// The view that the frame shows.
    pub fn view(&self) -> &View {
        &self.view
    }

    /// The runs that have a line in the library, with no filter: the runs that ended, except those of a script from
    /// stdin.
    pub fn library(&self) -> impl Iterator<Item = &Ended> {
        library(self.ended())
    }

    /// What the keys do: the draft line first, then the end of a work item, the land of a run, the stop of an agent, the
    /// drop of a parley or the delete of a rule that waits on the board, home, the agent view, the map or the rules,
    /// then the filter line and the new screen, then the parley view, then the rules of the knowledge screen.
    pub fn mode(&self) -> Mode {
        match &self.view {
            _ if self.draft.is_some() => Mode::Draft,
            View::Home | View::Board(_) | View::Map(_) | View::Agent(_) | View::Store(_)
                if self.confirming.is_some() =>
            {
                Mode::Confirm
            }
            View::Store(_) if self.rules_shown().is_some() => Mode::Rules,
            View::Library(library) if library.filter().is_some() => Mode::Line,
            View::New(_) => Mode::Line,
            View::Parley(_) => Mode::Letters,
            View::Home
            | View::Board(_)
            | View::Library(_)
            | View::Map(_)
            | View::Log(_)
            | View::Agent(_)
            | View::Preview(_)
            | View::Store(_) => Mode::Commands,
        }
    }

    /// `tab` with `Turn::Next`, `shift tab` with `Turn::Back`: opens the library on its first line with no filter, or
    /// goes back to home from the library. On the new screen, it moves the focus to the other section. On the draft
    /// line, it sets the other kind of the edit field of a rule, and does nothing on another draft. On a parley and a
    /// note, it selects the next link, or the link before. On the knowledge screen, it shows the next section, or the
    /// section before. It does nothing on the board, on a map, on an agent, on a thread and on a source.
    pub fn tab(&mut self, turn: Turn) {
        if self.draft.is_some() {
            self.switch_kind();
            return;
        }

        match &mut self.view {
            View::Home => self.view = View::Library(Library::default()),
            View::Library(_) => self.view = View::Home,
            View::New(view) => view.switch(),
            View::Parley(view) => view.tab(turn),
            View::Store(_) => self.tab_store(turn),
            View::Board(_) | View::Map(_) | View::Log(_) | View::Agent(_) | View::Preview(_) => {}
        }
    }

    /// Opens the empty filter line of the library, or keeps the open one. It does nothing in another view.
    pub fn open_filter(&mut self) {
        if let View::Library(library) = &mut self.view {
            library.open_filter();
        }
    }

    /// Applies `edit` to the draft line while it is open, else to the filter line of the library, or to the work item
    /// line of the new screen. It does nothing in another view.
    pub fn edit(&mut self, edit: Edit) {
        if let Some(draft) = &mut self.draft {
            edit.apply(&mut draft.text);
            return;
        }

        match &mut self.view {
            View::Library(library) => library.edit(edit),
            View::New(view) => view.edit(edit),
            View::Home
            | View::Board(_)
            | View::Map(_)
            | View::Log(_)
            | View::Agent(_)
            | View::Parley(_)
            | View::Preview(_)
            | View::Store(_) => {}
        }
    }

    /// Moves the cursor of the view: of home, the library, the new screen and the knowledge screen with `↑` and `↓`, and
    /// of the map and of the columns of the board with the four arrows.
    pub fn move_cursor(&mut self, to: Move) {
        match &mut self.view {
            View::Agent(_) | View::Parley(_) | View::Log(_) => {}
            View::Store(_) => self.move_store(to),
            View::New(_) => self.move_new(to),
            View::Preview(_) => self.move_preview(to),
            View::Map(map) => {
                if let Some(walk) = map.walk.state.ready_mut() {
                    walk.go(to);
                }
            }
            View::Library(_) => self.move_library(to),
            View::Board(_) => self.move_board(to),
            View::Home => {
                if let Some(key) = self.home_step(to) {
                    self.fresh.retain(|fresh| *fresh != key);
                    self.cursor = Some(key);
                }
            }
        }
    }

    /// Opens the map of the run of the cursor of home or of the library, the view of khan or the parley view on home, and
    /// gives what to read for it. On home, an agent under a Pi session opens its view as khan does. On a map, it goes down to the level under the selected try, or opens the agent under
    /// it. On the new screen, it gives the start of the work item, or the read of the map before a run. On a map before
    /// a run, it goes down into the workflow of the box of the cursor, or adds the workflow of the list of `+` to the
    /// chain and gives the change of its script. An open parley of home with no agent gives the start of an envoy that
    /// takes it. An ask of home opens the ask view, and gives its khan to watch. A draft and a sent message of home open the thread view, an open rule of
    /// home the rules of the knowledge screen on it with the read of the notes, the vault line the list of the notes
    /// that break the structure, and in a view of the store, `enter` acts as `open_store` says. On the board, `enter`
    /// acts as `board_open` says. It gives nothing on a work item of home, on an agent, on a parley, on a thread and on a source.
    pub fn open(&mut self) -> Option<Open> {
        match &self.view {
            View::Home => match self.home().get(self.home_cursor())?.opens()? {
                Opens::Run(run) => {
                    let run = run.clone();
                    Some(self.open_map(Origin::Home, run.id, run.workflow, run.title))
                }
                Opens::Agent(agent) => Some(match agent.role {
                    Role::Khan | Role::Agent { .. } => self.show_agent(AgentView::home(agent)),
                    Role::Parley => self.show_envoy(agent.id.clone(), agent.title.clone()),
                }),
                Opens::Parley(parley) => {
                    let parley = parley.clone();
                    self.open_parley(parley)
                }
                Opens::Ask(ask) => {
                    let ask = ask.clone();
                    self.show_ask(ask)
                }
                Opens::Wait(wait) => {
                    let (thread, title) = (wait.thread.id, wait.title());
                    Some(self.open_thread(thread, title))
                }
                Opens::Rule(rule) => Some(self.show_rule(rule.id)),
                Opens::Vault => self.open_breaks(),
            },
            View::Library(library) => {
                let origin = Origin::Library(library.clone());
                let lines = library.lines(self.ended());
                let run = (*lines.get(library.cursor(&lines))?).clone();
                Some(self.open_map(origin, run.id, run.workflow, run.title))
            }
            View::Board(_) => self.board_open(),
            View::Map(_) => self.descend(),
            View::Log(_) => self.open_call(),
            View::New(_) => self.start(),
            View::Preview(_) => self.descend_preview(),
            View::Store(_) => self.open_store(),
            View::Agent(_) | View::Parley(_) => None,
        }
    }

    /// Opens the map of the run `id`, with its workflow and its title, from `origin`, and gives its read.
    fn open_map(&mut self, origin: Origin, id: String, workflow: String, title: String) -> Open {
        self.view = View::Map(Box::new(Map::open(origin, id.clone(), workflow, title)));

        Open::Map(id)
    }

    /// Goes back: it closes the draft line first. In the library, it clears the filter and closes its line when the
    /// line is open, else it goes back to home. On a map, it goes up a level, and from the root level back to the view
    /// that opened the map. From an agent, it goes back to the view above it, and from a parley and the new screen to
    /// home, but on a parley with a selected link, it clears the selection. From the board, it goes back to home. On a map before a run, it closes the list
    /// of `+`, else goes up a level, and from the chain back to the new screen. In a view of the store, it goes back as
    /// `back_store` says. It does nothing on home.
    pub fn back(&mut self) {
        if self.draft.take().is_some() {
            return;
        }

        match &mut self.view {
            View::Home => {}
            View::Board(_) | View::New(_) => self.view = View::Home,
            View::Preview(_) => self.up_preview(),
            View::Agent(_) => self.close_agent(),
            View::Log(_) => self.close_log(),
            View::Parley(view) if view.link.is_some() => view.link = None,
            View::Parley(_) => self.close_parley(),
            View::Store(_) => self.back_store(),
            View::Library(library) if library.filter().is_some() => library.clear_filter(),
            View::Library(_) => self.view = View::Home,
            View::Map(map) => {
                if !map.walk.state.ready_mut().is_some_and(|walk| walk.up()) {
                    self.close_map();
                }
            }
        }
    }

    /// The error of the last read, until a read succeeds.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The alert of the view: on a map, on a map before a run, on a thread and on a source, the error of its read first,
    /// and on a parley, the error that ended its watch, except on a contract, whose parley stops.
    /// Then the error of the last read of the runs, else on the knowledge screen the error that ended the watch of the
    /// store. Home shows the errors of its watches as lines.
    pub fn alert(&self) -> Option<&str> {
        let map = match &self.view {
            View::Map(map) => map.walk.state.error(),
            View::Log(view) => view.lines().error(),
            View::Parley(view) => match &view.state {
                ParleyState::Ended(_) if view.stage() == ViewStage::Parley(Stage::Contract) => None,
                ParleyState::Ended(error) => Some(error.as_str()),
                ParleyState::Opening | ParleyState::Idle | ParleyState::Busy => None,
            },
            View::Preview(preview) => preview.state.error(),
            View::Store(stack) => stack.top().error(),
            View::Home | View::Board(_) | View::Library(_) | View::Agent(_) | View::New(_) => None,
        };

        let knowledge = self.knowledge().and_then(|_| self.store.error());

        map.or(self.error()).or(knowledge)
    }

    /// Selects the host at `index`, with `branch`, and gives whether the host changed. A change shows the runs of
    /// the last read of that host, or `reading…` until its first read, empties the starts of `R`, the error, the Git
    /// error and the breaks of the vault, which are of the other host, has no host and no store until the watches
    /// start again, closes the draft line, and goes back from an agent and from a map to the view that opened the map,
    /// or to home from khan, from a parley, from a map before a run and from the views of the store. The board stays,
    /// on its first card and with no done items read. It does nothing when no host is there.
    pub fn select(&mut self, index: usize, branch: Option<String>) -> bool {
        if index >= self.hosts.len() {
            return false;
        }
        self.branch = branch;
        let changed = index != self.current;

        if changed {
            self.current = index;
            self.leave_host();
        }

        changed
    }

    /// Takes the hosts after the create of the host of the current directory, and selects the new host, with `branch`,
    /// as a change of `select` does. Home no longer shows the line of the current directory.
    pub fn created(&mut self, created: Created, branch: Option<String>) {
        self.hosts = created.hosts;
        self.current = created.index;
        self.branch = branch;
        self.unhosted = None;
        self.leave_host();
    }

    /// Forgets what is of the host that was selected before the host at `current`, as `select` says.
    fn leave_host(&mut self) {
        self.forget_starts();
        self.error = None;
        self.host = Link::default();
        self.store = Link::default();
        self.forget_titles();
        self.derive();
        self.vault = Vault::default();
        self.fresh.clear();
        self.draft = None;
        self.close_parley();
        self.close_agent();
        self.leave_log();
        self.close_map();
        self.close_preview();
        self.reset_board();
        if let View::Store(_) = self.view {
            self.view = View::Home;
        }
    }

    /// Takes the state of the watch of the tree, with the cursor of home on its line, and gives the envoys to stop, as
    /// `derive` says.
    pub fn set_host(&mut self, host: Host) -> Vec<String> {
        self.change_home(matches!(self.host, Link::Watched(_)), |model| {
            model.host = host;
            model.derive()
        })
    }
}
