//! The contracts: the parley files of the parley folder, the contracts of the selected project that no run has built,
//! and the title of a run whose work item is a parley file.

use std::path::PathBuf;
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
    /// Each file with a valid slug, in slug order.
    pub files: Vec<Shelved>,
}

impl Default for Parleys {
    /// No parley file, with a read that starts now: a read that starts later replaces it.
    fn default() -> Parleys {
        Parleys {
            started: Instant::now(),
            dir: PathBuf::new(),
            files: Vec::new(),
        }
    }
}

/// A parley file of the parley folder: its slug, its path, and its parse, none when it does not read or does not parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shelved {
    pub slug: String,
    pub path: PathBuf,
    pub file: Option<File>,
}

impl Shelved {
    /// The title of its file, else its slug.
    pub fn title(&self) -> &str {
        self.file
            .as_ref()
            .and_then(|file| file.title.as_deref())
            .unwrap_or(&self.slug)
    }

    /// Its path, as a work item gives it.
    pub fn work(&self) -> String {
        self.path.display().to_string()
    }
}

/// The contracts of `parleys` of the project `project` that no run has built, in slug order: each file with the status
/// `contract` and `project` as its project, whose path is not the title of a run of `works`.
pub fn unbuilt<'a>(parleys: &'a Parleys, project: &str, works: &[String]) -> Vec<&'a Shelved> {
    parleys
        .files
        .iter()
        .filter(|shelved| {
            shelved.file.as_ref().is_some_and(|file| {
                file.status.as_deref() == Some(CONTRACT) && file.project.as_deref() == Some(project)
            })
        })
        .filter(|shelved| !works.contains(&shelved.work()))
        .collect()
}

/// The title of a run with the work item `work`: when it is the path of a parley file of the parley folder of
/// `parleys`, with a valid slug, the title of that file, else its slug. Another work item is its own title.
pub fn run_title(parleys: &Parleys, work: &str) -> String {
    let dir = parleys.dir.display().to_string();
    let slug = work
        .strip_prefix(dir.as_str())
        .and_then(|rest| rest.strip_prefix('/'))
        .and_then(|rest| rest.strip_suffix(".json"))
        .filter(|slug| !dir.is_empty() && parley::valid(slug));

    let Some(slug) = slug else {
        return work.to_owned();
    };

    parleys
        .files
        .iter()
        .find(|shelved| shelved.slug == slug)
        .map_or(slug, Shelved::title)
        .to_owned()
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

    /// The contracts of the selected project that no run has built, in slug order. None while the first read of the
    /// runs runs, so that a built contract does not show.
    pub fn contracts(&self) -> Vec<&Shelved> {
        if self.reading() {
            return Vec::new();
        }

        unbuilt(
            &self.parleys,
            &self.project().name,
            &self.listing.runs().works,
        )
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
