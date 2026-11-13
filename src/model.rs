//! The state of the app.

pub mod agent;
pub mod chain;
pub mod edit;
pub mod library;
pub mod map;
pub mod new;
pub mod page;
pub mod parley;
pub mod preview;
pub mod read;
pub mod reply;
pub mod store;
pub mod thread;
pub mod todo;

use std::borrow::Cow;
use std::path::PathBuf;

use serde::Deserialize;

use agent::{AgentView, Note, Target, Task};
use edit::{Changes, Part};
use library::Library;
use map::{Map, Move, Origin};
use new::{NewView, Start};
use page::StoreView;
use parley::{ParleyState, ParleyView};
use preview::{Fields, Launch, Preview};
use read::Read;
use reply::Draft;
use store::StoreLine;
use thread::ThreadAbove;
use todo::{Classifier, Todo, sort};

use crate::parley::Stage;
use crate::project::{MessageState, Store};
use crate::watch::Link;

/// A harness project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub name: String,
    pub dir: PathBuf,
}

/// The status of a run, as `workflows list` and `workflows show` give it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(from = "String")]
pub enum Status {
    Running,
    Waiting,
    Failed,
    Aborted,
    Orphaned,
    EarlierVersion,
    LaterVersion,
    Unstarted,
    /// A finished run, with the `status` of its result, such as `shipped`, `done` or `blocked`.
    Finished(String),
}

/// The result statuses for which the scripts of the package workflows exit 1.
const FAILED_RESULTS: [&str; 3] = ["blocked", "stopped", "unjudged"];

impl From<String> for Status {
    fn from(status: String) -> Status {
        match status.as_str() {
            "running" => Status::Running,
            "waiting" => Status::Waiting,
            "failed" => Status::Failed,
            "aborted" => Status::Aborted,
            "orphaned" => Status::Orphaned,
            "earlier-version" => Status::EarlierVersion,
            "later-version" => Status::LaterVersion,
            "unstarted" => Status::Unstarted,
            _ => Status::Finished(status),
        }
    }
}

impl Status {
    /// The status as workflows writes it.
    pub fn as_str(&self) -> &str {
        match self {
            Status::Running => "running",
            Status::Waiting => "waiting",
            Status::Failed => "failed",
            Status::Aborted => "aborted",
            Status::Orphaned => "orphaned",
            Status::EarlierVersion => "earlier-version",
            Status::LaterVersion => "later-version",
            Status::Unstarted => "unstarted",
            Status::Finished(result) => result,
        }
    }

    /// The mark of a run with this status.
    pub fn mark(&self) -> Mark {
        match self {
            Status::Running => Mark::AtWork,
            Status::Waiting => Mark::NeedsYou,
            Status::Unstarted => Mark::Open,
            Status::Failed
            | Status::Aborted
            | Status::Orphaned
            | Status::EarlierVersion
            | Status::LaterVersion => Mark::Failed,
            Status::Finished(result) if FAILED_RESULTS.contains(&result.as_str()) => Mark::Failed,
            Status::Finished(_) => Mark::EndedWell,
        }
    }

    /// Whether the run ended: it finished, failed, or was aborted or orphaned. A waiting run has not ended.
    pub fn ended(&self) -> bool {
        matches!(
            self,
            Status::Failed | Status::Aborted | Status::Orphaned | Status::Finished(_)
        )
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
    /// A step of a run that was stopped, or a sent message that waits for an answer.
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
    /// Its work item.
    pub title: String,
    pub status: Status,
    pub place: Place,
}

/// A line of the library: a run that ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    pub id: String,
    /// When it started, as `when` gives it from its run ID, if the run ID has the form that `when` reads.
    pub when: Option<String>,
    /// What ran it: the name of its workflow. A script from stdin has the workflow `stdin`.
    pub workflow: String,
    /// Its work item.
    pub title: String,
    /// Its result, or how it failed.
    pub status: Status,
    /// The name of the folder of its repository, if it has one.
    pub folder: Option<String>,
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

/// The runs of one read: the lines of home, and the runs that ended for the library, the newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Runs {
    pub home: Vec<Run>,
    pub ended: Vec<Ended>,
}

/// The view that the frame shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum View {
    Home,
    Library(Library),
    Map(Box<Map>),
    Agent(Box<AgentView>),
    Parley(Box<ParleyView>),
    New(Box<NewView>),
    /// The map before a run of a workflow, from the new screen.
    Preview(Box<Preview>),
    /// The page of the project, a thread or the source of a rule.
    Store(Box<StoreView>),
}

/// What `enter` opens, for the app to read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Open {
    /// The map of the run with this ID.
    Map(String),
    /// The view of this agent.
    Agent(Target),
    /// The parley view of the parley with this handle, and the read of the parley file of its slug.
    Parley { handle: String, slug: String },
    /// The new screen on the contract with this slug.
    Contract(String),
    /// The spawn of an agent on a work item of the new screen.
    Start(Start),
    /// The read of the map before a run of a workflow, or of the empty map of `custom`.
    Preview { id: u64, workflow: Option<String> },
    /// The script of the chain of the map before a run `id`, which its folder gets, or none to remove it.
    Chain { id: u64, script: Option<String> },
    /// The start of a run from a map before the run.
    Run(Launch),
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
    /// The search of the message `message`, the source of the rule `rule`, in the threads `threads`, in their order.
    Source {
        rule: u64,
        message: u64,
        threads: Vec<u64>,
    },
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

/// When a run started, as `MM-DD HH:MM`, from its run ID `YYYYMMDDTHHMMSS-<hex>`.
pub fn when(id: &str) -> Option<String> {
    let date = id.get(..8)?;
    let time = id.get(8..)?.strip_prefix('T')?.get(..4)?;

    date.bytes()
        .chain(time.bytes())
        .all(|byte| byte.is_ascii_digit())
        .then(|| {
            format!(
                "{}-{} {}:{}",
                &date[4..6],
                &date[6..8],
                &time[..2],
                &time[2..]
            )
        })
}

/// Where a run of home is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// The texts of the steps that run, outermost first. It has at least one text.
    Steps(Vec<String>),
    /// The first line of the question of a waiting run.
    Question(String),
    /// A run that ended and is not on main, with the judge score of its report, such as `judge 1.00`.
    NotOnMain(Option<String>),
    /// Its status: a running run with no step that runs, a waiting run with no question, or a run that another version
    /// saved.
    Status,
}

/// Where a run of `status` is, from the `report` and the `steps` of its show, or nothing when it is not on home: an
/// unstarted run, or a run that ended and is on main. Only a run that ended calls `on_main`.
pub fn place(
    status: &Status,
    report: &[String],
    steps: &[String],
    on_main: impl FnOnce() -> bool,
) -> Option<Place> {
    match status {
        Status::Unstarted => None,
        Status::Running => {
            let chain = chain(steps);
            Some(if chain.is_empty() {
                Place::Status
            } else {
                Place::Steps(chain)
            })
        }
        Status::Waiting => Some(question(report).map_or(Place::Status, Place::Question)),
        Status::EarlierVersion | Status::LaterVersion => Some(Place::Status),
        Status::Failed | Status::Aborted | Status::Orphaned | Status::Finished(_) => {
            (!on_main()).then(|| Place::NotOnMain(judge(report)))
        }
    }
}

/// Whether `place` reads the show of a run of `status`, with a repository when `repository`: a run that runs or waits,
/// and a run that ended with a repository. A run that ended without one is on main, and the place of the other runs
/// is their status or nothing.
pub fn needs_show(status: &Status, repository: bool) -> bool {
    match status {
        Status::Running | Status::Waiting => true,
        Status::Failed | Status::Aborted | Status::Orphaned | Status::Finished(_) => repository,
        Status::EarlierVersion | Status::LaterVersion | Status::Unstarted => false,
    }
}

/// The texts of the steps that run (`◉`), outermost first, from the step lines of a show.
pub fn chain(steps: &[String]) -> Vec<String> {
    steps
        .iter()
        .filter_map(|line| line.trim_start_matches(' ').strip_prefix("◉ "))
        .map(String::from)
        .collect()
}

/// The first line of the question of a waiting run, which is its report.
pub fn question(report: &[String]) -> Option<String> {
    report
        .first()?
        .lines()
        .next()
        .filter(|line| !line.trim().is_empty())
        .map(String::from)
}

/// The first judge score of a report: `judge`, a space, digits, a dot and digits, such as `judge 1.00`.
pub fn judge(report: &[String]) -> Option<String> {
    report.iter().find_map(|line| {
        line.match_indices("judge ").find_map(|(at, word)| {
            let alone = !line[..at].ends_with(|c: char| c.is_alphanumeric());
            let rest = &line[at + word.len()..];
            let whole = rest.bytes().take_while(u8::is_ascii_digit).count();
            let fraction = rest[whole..]
                .strip_prefix('.')?
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();

            (alone && whole > 0 && fraction > 0)
                .then(|| line[at..at + word.len() + whole + 1 + fraction].to_owned())
        })
    })
}

/// The branch of a run: the last report line that is exactly `branch <name>`, with a name of one word, else
/// `<workflow>/<run-id>`.
pub fn branch(report: &[String], workflow: &str, id: &str) -> String {
    report
        .iter()
        .rev()
        .find_map(|line| {
            let name = line.strip_prefix("branch ")?;
            (!name.is_empty() && !name.contains(char::is_whitespace)).then(|| name.to_owned())
        })
        .unwrap_or_else(|| format!("{workflow}/{id}"))
}

/// What an agent of home is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Khan,
    Parley,
}

impl Role {
    /// What runs the line of the agent.
    pub fn name(self) -> &'static str {
        match self {
            Role::Khan => "khan",
            Role::Parley => "parley",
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
    /// The first decision of a parley with no answer: the `n`th of `m`.
    Question { n: usize, m: usize },
    /// A parley whose decisions all have an answer, before its contract: it reads the terms back.
    ReadBack,
    /// Its state.
    State,
}

/// A line of home for an agent under the project agent: khan or a parley.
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
}

/// What a watch of the tree gives home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Watch {
    /// The agents, in tree order.
    pub agents: Vec<Agent>,
    /// The open todos of the list of the project, in ID order.
    pub todos: Vec<Todo>,
    pub classifier: Classifier,
    /// The parley nodes under the project agent, in any state.
    pub parleys: Vec<ParleyNode>,
}

/// A parley node under the project agent: its ID in the tree, and the slug of its parley.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParleyNode {
    pub id: String,
    pub slug: String,
}

/// The watch of the tree of the host, with the agents and the todos of home while it runs.
pub type Host = Link<Watch>;

/// A line of home: an agent, a run, a todo, or a held action or a wait of the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeLine<'a> {
    Agent(&'a Agent),
    Run(&'a Run),
    Todo(&'a Todo),
    Store(StoreLine<'a>),
}

/// What a line of home is about, which the cursor of home keeps across reads: the node ID of an agent, the run ID of a
/// run, the ID of a todo, of a held action, or of the message of a wait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeKey {
    Agent(String),
    Run(String),
    Todo(u64),
    Held(u64),
    Message(u64),
}

impl HomeLine<'_> {
    pub fn key(self) -> HomeKey {
        match self {
            HomeLine::Agent(agent) => HomeKey::Agent(agent.id.clone()),
            HomeLine::Run(run) => HomeKey::Run(run.id.clone()),
            HomeLine::Todo(todo) => HomeKey::Todo(todo.id),
            HomeLine::Store(line) => line.key(),
        }
    }

    pub fn mark(self) -> Mark {
        match self {
            HomeLine::Agent(agent) => agent.state.mark(),
            HomeLine::Run(run) => run.status.mark(),
            HomeLine::Todo(todo) => todo.mark(),
            HomeLine::Store(line) => line.mark(),
        }
    }

    /// What runs it: the workflow of a run, the role of an agent, `todo`, `held`, `draft` or `sent`.
    pub fn what(&self) -> &str {
        match self {
            HomeLine::Agent(agent) => agent.role.name(),
            HomeLine::Run(run) => &run.workflow,
            HomeLine::Todo(_) => "todo",
            HomeLine::Store(line) => line.what(),
        }
    }

    /// Its work item: the text of a todo, the command of a held action, or the persons and the topic of a wait.
    pub fn title(&self) -> Cow<'_, str> {
        match self {
            HomeLine::Agent(agent) => Cow::Borrowed(&agent.title),
            HomeLine::Run(run) => Cow::Borrowed(&run.title),
            HomeLine::Todo(todo) => Cow::Borrowed(&todo.text),
            HomeLine::Store(line) => line.title(),
        }
    }
}

/// The state that the views draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    projects: Vec<Project>,
    current: usize,
    branch: Option<String>,
    runs: Runs,
    error: Option<String>,
    host: Host,
    /// The watch of the store of the host.
    store: Link<Store>,
    view: View,
    /// The line of the cursor of home, until it moves.
    cursor: Option<HomeKey>,
    note: Option<Note>,
    draft: Option<Draft>,
    /// What the start that runs spawns, until it ends.
    starting: Option<Start>,
    /// The number of maps before a run that opened.
    previews: u64,
}

impl Model {
    /// The model with the project at `current` selected, with `branch`, on home. It has no run until its first read,
    /// and no host until a watch of the tree.
    ///
    /// # Panics
    ///
    /// When `current` is not an index of `projects`.
    pub fn new(projects: Vec<Project>, current: usize, branch: Option<String>) -> Model {
        assert!(current < projects.len(), "no project at {current}");

        Model {
            projects,
            current,
            branch,
            runs: Runs::default(),
            error: None,
            host: Link::default(),
            store: Link::default(),
            view: View::Home,
            cursor: None,
            note: None,
            draft: None,
            starting: None,
            previews: 0,
        }
    }

    /// The projects, in the order of their digits.
    pub fn projects(&self) -> &[Project] {
        &self.projects
    }

    /// The selected project.
    pub fn project(&self) -> &Project {
        &self.projects[self.current]
    }

    /// The branch of the selected project, if it has one.
    pub fn branch(&self) -> Option<&str> {
        self.branch.as_deref()
    }

    /// The runs of home, in their order.
    pub fn runs(&self) -> &[Run] {
        &self.runs.home
    }

    /// The agents of home, in tree order.
    pub fn agents(&self) -> &[Agent] {
        self.host.watched().map_or(&[], |watch| &watch.agents)
    }

    /// The open todos of the list of the project, in ID order.
    pub fn todos(&self) -> &[Todo] {
        self.host.watched().map_or(&[], |watch| &watch.todos)
    }

    /// The watch of the tree of the host.
    pub fn host(&self) -> &Host {
        &self.host
    }

    /// The lines of home: what needs you first, then the held actions, the drafts, the agents, the runs, the sent
    /// messages and the todos, each in their order.
    pub fn home(&self) -> Vec<HomeLine<'_>> {
        let mut lines: Vec<HomeLine> = self
            .held_lines()
            .chain(self.waits(MessageState::Draft).map(StoreLine::Draft))
            .map(HomeLine::Store)
            .chain(self.agents().iter().map(HomeLine::Agent))
            .chain(self.runs.home.iter().map(HomeLine::Run))
            .chain(
                self.waits(MessageState::Sent)
                    .map(StoreLine::Sent)
                    .map(HomeLine::Store),
            )
            .chain(sort(self.todos()).into_iter().map(HomeLine::Todo))
            .collect();

        lines.sort_by_key(|line| line.mark() != Mark::NeedsYou);
        lines
    }

    /// The runs that ended, the newest first, also those of a script from stdin.
    pub fn ended(&self) -> &[Ended] {
        &self.runs.ended
    }

    /// The view that the frame shows.
    pub fn view(&self) -> &View {
        &self.view
    }

    /// The runs that have a line in the library, with no filter: the runs that ended, except those of a script from
    /// stdin.
    pub fn library(&self) -> impl Iterator<Item = &Ended> {
        library(&self.runs.ended)
    }

    /// What the keys do: the draft line first, then the filter line and the new screen, then the parley view.
    pub fn mode(&self) -> Mode {
        match &self.view {
            _ if self.draft.is_some() => Mode::Draft,
            View::Library(library) if library.filter().is_some() => Mode::Line,
            View::New(_) => Mode::Line,
            View::Parley(_) => Mode::Letters,
            View::Home
            | View::Library(_)
            | View::Map(_)
            | View::Agent(_)
            | View::Preview(_)
            | View::Store(_) => Mode::Commands,
        }
    }

    /// Opens the library on its first line with no filter, or goes back to home from the library. On the new screen, it
    /// moves the focus to the other section. It does nothing on a map, on an agent, on a parley and on the views of the
    /// store.
    pub fn tab(&mut self) {
        match &mut self.view {
            View::Home => self.view = View::Library(Library::default()),
            View::Library(_) => self.view = View::Home,
            View::New(view) => view.switch(),
            View::Map(_) | View::Agent(_) | View::Parley(_) | View::Preview(_) | View::Store(_) => {
            }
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
            match edit {
                Edit::Type(char) => draft.text.push(char),
                Edit::Erase => {
                    draft.text.pop();
                }
            }
            return;
        }

        match &mut self.view {
            View::Library(library) => match edit {
                Edit::Type(char) => library.type_char(char),
                Edit::Erase => library.erase(),
            },
            View::New(view) => view.edit(edit),
            View::Home
            | View::Map(_)
            | View::Agent(_)
            | View::Parley(_)
            | View::Preview(_)
            | View::Store(_) => {}
        }
    }

    /// The index of the cursor of home in `home()`: the line of its key, else the first line.
    pub fn home_cursor(&self) -> usize {
        let lines = self.home();

        self.cursor
            .as_ref()
            .and_then(|key| lines.iter().position(|line| line.key() == *key))
            .unwrap_or(0)
    }

    /// Moves the cursor of the view: of home, the library, the new screen, the page and its lists with `↑` and `↓`, and
    /// of the map with the four arrows.
    pub fn move_cursor(&mut self, to: Move) {
        match &mut self.view {
            View::Agent(_) | View::Parley(_) => {}
            View::Store(_) => self.move_page(to),
            View::New(_) => self.move_new(to),
            View::Preview(_) => self.move_preview(to),
            View::Map(map) => {
                if let Some(walk) = map.state.ready_mut() {
                    walk.go(to);
                }
            }
            View::Library(library) => {
                library.go(&library.lines(&self.runs.ended), to);
            }
            View::Home => {
                let lines = self.home();
                let line = step(self.home_cursor(), to).and_then(|index| lines.get(index));

                if let Some(key) = line.map(|line| line.key()) {
                    self.cursor = Some(key);
                }
            }
        }
    }

    /// Opens the map of the run of the cursor of home or of the library, the view of khan or the parley view on home, and
    /// gives what to read for it. On a map, it goes down to the level under the selected try, or opens the agent under
    /// it. On the new screen, it gives the start of the work item, or the read of the map before a run. On a map before
    /// a run, it goes down into the workflow of the box of the cursor, or adds the workflow of the list of `+` to the
    /// chain and gives the change of its script. A draft and a sent message of home open the thread view, and on the
    /// page, a line opens as `open_on_page` says. It gives nothing on a todo and a held action of home, on an agent, on a
    /// parley, on a thread and on a source.
    pub fn open(&mut self) -> Option<Open> {
        let (origin, id, workflow, title) = match &mut self.view {
            View::Home => match self.home().get(self.home_cursor())? {
                HomeLine::Run(run) => (
                    Origin::Home,
                    run.id.clone(),
                    run.workflow.clone(),
                    run.title.clone(),
                ),
                HomeLine::Agent(agent) => {
                    return Some(match agent.role {
                        Role::Khan => self.show_agent(AgentView::khan(agent)),
                        Role::Parley => {
                            let agent = (*agent).clone();
                            let slug = self
                                .host
                                .watched()
                                .and_then(|watch| {
                                    watch.parleys.iter().find(|node| node.id == agent.id)
                                })
                                .map(|node| node.slug.clone())
                                .unwrap_or_default();
                            let title = agent.title.clone();
                            self.show_parley(agent, slug, title)
                        }
                    });
                }
                HomeLine::Store(StoreLine::Draft(wait) | StoreLine::Sent(wait)) => {
                    let (thread, title) = (wait.thread.id, wait.title());
                    return Some(self.open_thread(ThreadAbove::Home, thread, title));
                }
                HomeLine::Todo(_) | HomeLine::Store(StoreLine::Held(..)) => return None,
            },
            View::Library(library) => {
                let lines = library.lines(&self.runs.ended);
                let run = lines.get(library.cursor(&lines))?;
                (
                    Origin::Library(library.clone()),
                    run.id.clone(),
                    run.workflow.clone(),
                    run.title.clone(),
                )
            }
            View::Map(_) => return self.descend(),
            View::New(_) => return self.start(),
            View::Preview(_) => return self.descend_preview(),
            View::Store(_) => return self.open_on_page(),
            View::Agent(_) | View::Parley(_) => return None,
        };

        self.view = View::Map(Box::new(Map {
            origin,
            id: id.clone(),
            workflow,
            title,
            state: Read::Reading,
        }));

        Some(Open::Map(id))
    }

    /// Goes back: it closes the draft line first. In the library, it clears the filter and closes its line. On a map,
    /// it goes up a level, and from the root level back to the view that opened the map. From an agent, it goes back to
    /// the view above it, and from a parley and the new screen to home. On a map before a run, it closes the list of `+`, else
    /// goes up a level, and from the chain back to the new screen. On the page, it closes the open list, else goes back
    /// to home. From a thread, it goes back to the view that opened it, and from a source to the page. It does nothing on
    /// home.
    pub fn back(&mut self) {
        if self.draft.take().is_some() {
            return;
        }

        match &mut self.view {
            View::Home => {}
            View::New(_) => self.view = View::Home,
            View::Preview(_) => self.up_preview(),
            View::Agent(_) => self.close_agent(),
            View::Parley(_) => self.close_parley(),
            View::Store(_) => self.back_store(),
            View::Library(library) => library.clear_filter(),
            View::Map(map) => {
                if !map.state.ready_mut().is_some_and(|walk| walk.up()) {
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
    /// Then the error of the last read of the runs, else on home the error that ended the watch of the tree, else on home
    /// and on the page the error that ended the watch of the store.
    pub fn alert(&self) -> Option<&str> {
        let map = match &self.view {
            View::Map(map) => map.state.error(),
            View::Parley(view) => match &view.state {
                ParleyState::Ended(_) if view.stage() == Stage::Contract => None,
                ParleyState::Ended(error) => Some(error.as_str()),
                ParleyState::Opening | ParleyState::Idle | ParleyState::Busy => None,
            },
            View::Preview(preview) => preview.state.error(),
            View::Store(view) => view.error(),
            View::Home | View::Library(_) | View::Agent(_) | View::New(_) => None,
        };

        let home = match &self.view {
            View::Home => self.host.error().or(self.store.error()),
            View::Store(view) if view.page().is_some() => self.store.error(),
            _ => None,
        };

        map.or(self.error()).or(home)
    }

    /// Selects the project at `index`, with `branch`, and gives whether the project changed. A change empties home, the
    /// library and the error, which are of the other project, has no host and no store until the watches start again,
    /// closes the draft line, and goes back from an agent and from a map to the view that opened the map, or to home
    /// from khan, from a parley, from a map before a run and from the views of the store. It does nothing when no
    /// project is there.
    pub fn select(&mut self, index: usize, branch: Option<String>) -> bool {
        if index >= self.projects.len() {
            return false;
        }
        self.branch = branch;
        let changed = index != self.current;

        if changed {
            self.current = index;
            self.runs = Runs::default();
            self.error = None;
            self.host = Link::default();
            self.store = Link::default();
            self.draft = None;
            self.close_parley();
            self.close_agent();
            self.close_map();
            self.close_preview();
            if let View::Store(_) = self.view {
                self.view = View::Home;
            }
        }

        changed
    }

    /// Takes the state of the watch of the tree. The parley view takes the new line of its agent, when it has one.
    pub fn set_host(&mut self, host: Host) {
        self.host = host;

        if let (View::Parley(view), Host::Watched(watch)) = (&mut self.view, &self.host)
            && let Some(agent) = watch.agents.iter().find(|agent| agent.id == view.agent.id)
        {
            view.agent = agent.clone();
        }
    }

    /// Takes a read of the runs of `project`: its runs, or an error that keeps the runs of the model. It ignores a read
    /// of another project, and gives whether it took the read. The cursor of the library stays on its run.
    pub fn read(&mut self, project: &str, runs: Result<Runs, String>) -> bool {
        if project != self.project().name {
            return false;
        }

        match runs {
            Ok(runs) => {
                self.runs = runs;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }

        true
    }
}
