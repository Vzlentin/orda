//! The state of the app.

use std::path::PathBuf;

use serde::Deserialize;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    AtWork,
    NeedsYou,
    EndedWell,
    Failed,
    Open,
}

impl Mark {
    pub fn symbol(self) -> &'static str {
        match self {
            Mark::AtWork => "◉",
            Mark::NeedsYou => "?",
            Mark::EndedWell => "✓",
            Mark::Failed => "✗",
            Mark::Open => "○",
        }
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

/// The state that the views draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    projects: Vec<Project>,
    current: usize,
    branch: Option<String>,
    runs: Vec<Run>,
    error: Option<String>,
}

impl Model {
    /// The model with the project at `current` selected, and the branch that `branch_of` gives for it. It has no run
    /// until its first read.
    ///
    /// # Panics
    ///
    /// When `current` is not an index of `projects`.
    pub fn new(
        projects: Vec<Project>,
        current: usize,
        branch_of: impl FnOnce(&Project) -> Option<String>,
    ) -> Model {
        let branch = branch_of(&projects[current]);

        Model {
            projects,
            current,
            branch,
            runs: Vec::new(),
            error: None,
        }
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
        &self.runs
    }

    /// The error of the last read, until a read succeeds.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Selects the project at `index`, with the branch that `branch_of` gives for it, and gives whether the project
    /// changed. A change empties the runs and the error, which are of the other project. It does nothing, and does not
    /// call `branch_of`, when no project is there.
    pub fn select(
        &mut self,
        index: usize,
        branch_of: impl FnOnce(&Project) -> Option<String>,
    ) -> bool {
        let Some(project) = self.projects.get(index) else {
            return false;
        };
        self.branch = branch_of(project);
        let changed = index != self.current;

        if changed {
            self.current = index;
            self.runs.clear();
            self.error = None;
        }

        changed
    }

    /// Takes a read of the runs of `project`: its runs, or an error that keeps the runs of the model. It ignores a read
    /// of another project, and gives whether it took the read.
    pub fn read(&mut self, project: &str, runs: Result<Vec<Run>, String>) -> bool {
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
