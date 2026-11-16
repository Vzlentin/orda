//! The contracts: the parley files of the parley folder, and the contracts of the selected project.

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
    /// The title of its file, else its slug, as `parley::title_or` gives it.
    pub fn title(&self) -> &str {
        parley::title_or(self.file.as_ref(), &self.slug)
    }

    /// Its path, as a work item gives it.
    pub fn work(&self) -> String {
        self.path.display().to_string()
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

    /// The contracts of the selected project, in slug order. Orda links no run to a contract of a parley file.
    pub fn contracts(&self) -> Vec<&Shelved> {
        project_contracts(&self.parleys, &self.project().name)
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
