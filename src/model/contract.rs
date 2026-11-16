//! The contracts: the parley files of the parley folder, the contracts of the selected project that no run has built,
//! and the link from a run to the contract that it builds: the `.md` link of the contract that its start gave as the
//! work item.

use std::path::{Path, PathBuf};
use std::time::Instant;

use super::parley::ParleyView;
use super::{Model, View};
use crate::parley::{self, CONTRACT, File};

/// The parley files of the parley folder, as a read of the folder gives them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parleys {
    /// The time that the read started.
    pub started: Instant,
    /// The parley folder, `<state>/parley`.
    pub dir: PathBuf,
    /// The folder of the work item links of the contracts, `<state>/orda/items`.
    pub items: PathBuf,
    /// Each file with a valid slug, in slug order.
    pub files: Vec<Shelved>,
}

impl Default for Parleys {
    /// No parley file, with a read that starts now: a read that starts later replaces it.
    fn default() -> Parleys {
        Parleys {
            started: Instant::now(),
            dir: PathBuf::new(),
            items: PathBuf::new(),
            files: Vec::new(),
        }
    }
}

/// A parley file of the parley folder: its slug, its path, its canonical path, none when the path does not resolve,
/// and its parse, none when it does not read or does not parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shelved {
    pub slug: String,
    pub path: PathBuf,
    pub real: Option<PathBuf>,
    pub file: Option<File>,
}

impl Shelved {
    /// The title of its file, else its slug, as `parley::title_or` gives it.
    pub fn title(&self) -> &str {
        parley::title_or(self.file.as_ref(), &self.slug)
    }

    /// Its path, as a work item gives it.
    pub fn work(&self) -> String {
        self.path.display().to_string()
    }
}

/// A symbolic link at `path` to the parley file `target`, which `R` makes before the start of a run on a contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemLink {
    pub path: PathBuf,
    pub target: PathBuf,
}

impl Parleys {
    /// The parley file that a run with the canonical work item `item` builds: the file whose canonical path is `item`.
    pub fn linked(&self, item: &Path) -> Option<&Shelved> {
        self.files
            .iter()
            .find(|shelved| shelved.real.as_deref() == Some(item))
    }

    /// The `.md` link to the file of `shelved` that a run gets as its work item: `<slug>.md` in the folder of the
    /// links. Workflows saves the path of a `.md` work item as the `item` of the run, and the canonical path of that
    /// link is the file of the contract.
    pub fn link(&self, shelved: &Shelved) -> ItemLink {
        ItemLink {
            path: self.items.join(format!("{}.md", shelved.slug)),
            target: shelved.path.clone(),
        }
    }
}

/// The contracts of `parleys` of the project `project`, in slug order: each file with the status `contract` and
/// `project` as its project.
pub fn project_contracts<'a>(parleys: &'a Parleys, project: &str) -> Vec<&'a Shelved> {
    parleys
        .files
        .iter()
        .filter(|shelved| {
            shelved.file.as_ref().is_some_and(|file| {
                file.status.as_deref() == Some(CONTRACT) && file.project.as_deref() == Some(project)
            })
        })
        .collect()
}

impl Model {
    /// Takes a read of the parley folder, unless the model has a read that started later.
    pub fn shelve(&mut self, parleys: Parleys) {
        if parleys.started >= self.parleys.started {
            self.parleys = parleys;
        }
    }

    /// The parley files of the last read of the parley folder.
    pub fn parleys(&self) -> &Parleys {
        &self.parleys
    }

    /// The contracts of the selected project that no run has built, in slug order. A run builds a contract when its
    /// work item links its file, in any state, also when it ended swept. Until the first read of the runs ends, no
    /// run has built one.
    pub fn contracts(&self) -> Vec<&Shelved> {
        let runs = self.listed();
        let built: Vec<&str> = runs
            .home
            .iter()
            .map(|run| &run.item)
            .chain(runs.ended.iter().map(|run| &run.item))
            .filter_map(|item| self.parleys.linked(item.as_deref()?))
            .map(|shelved| shelved.slug.as_str())
            .collect();

        project_contracts(&self.parleys, &self.project().name)
            .into_iter()
            .filter(|shelved| !built.contains(&shelved.slug.as_str()))
            .collect()
    }

    /// `enter` on a contract of home: opens its contract screen, from its file, with no agent.
    pub(super) fn show_contract(&mut self, shelved: Shelved) {
        let title = shelved.title().to_owned();
        self.view = View::Parley(Box::new(ParleyView::new(
            None,
            shelved.slug,
            title,
            shelved.file,
        )));
    }
}
