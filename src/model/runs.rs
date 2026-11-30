//! The runs of the projects in the model: the runs of the last read of each project that a read ended, the runs that
//! `R` started, until a read has them, and the title of a run from its labels: the title of the work item or of the
//! parley that a label names, as the store of the selected project last gave it, else a label of text, else on home the
//! title that workflows gives when it is not the name of the workflow, and the place `item done` of a run of home whose
//! work item the store gave as done.

use std::collections::BTreeMap;

use super::board::serves_item;
use super::{Ended, Label, Model, Place, Run, Runs, State};
use crate::project::{ItemState, Store, StoreItem};

/// The runs of each project whose first read ended, by project name: the runs of its last read that succeeded, or none
/// after a first read that failed. A project with no runs here has its first read running.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept(BTreeMap<String, Runs>);

/// The runs of a project that has none.
static NONE: Runs = Runs {
    home: Vec::new(),
    ended: Vec::new(),
};

impl Kept {
    /// The runs of the project `name`, none while its first read runs.
    pub fn runs(&self, name: &str) -> &Runs {
        self.0.get(name).unwrap_or(&NONE)
    }

    /// Whether the first read of the project `name` ended.
    pub fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    /// Keeps `runs`, of a read of the project `name` that succeeded.
    pub fn keep(&mut self, name: &str, runs: Runs) {
        self.0.insert(name.to_owned(), runs);
    }

    /// Ends the first read of the project `name` after a read that failed, and keeps the runs that it has.
    pub fn failed(&mut self, name: &str) {
        self.0.entry(name.to_owned()).or_default();
    }
}

/// The last work items that the watched store of the selected project gave, open or done, with their state, by ID, and
/// the last titles of its parleys, in any status, by slug. They stay while the store is not watched, and go on a
/// project change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Titles {
    items: BTreeMap<u64, StoreItem>,
    parleys: BTreeMap<String, String>,
}

impl Titles {
    /// Takes the work items of `store`, open or done, by ID, and the titles of its parleys, in any status, by slug.
    pub(super) fn learn(&mut self, store: &Store) {
        for item in store.items.iter().chain(&store.done) {
            self.items.insert(item.id, item.clone());
        }
        for parley in &store.parleys {
            self.parleys
                .insert(parley.slug.clone(), parley.title.clone());
        }
    }

    /// The title of the work item or of the parley that `label` names, when these titles have it.
    fn named(&self, label: &Label) -> Option<&String> {
        match label {
            Label::Item(id) => self.items.get(id).map(|item| &item.title),
            Label::Parley(slug) => self.parleys.get(slug),
            Label::Text(_) => None,
        }
    }

    /// The title of a run with the title `title` and the labels `labels`: the title of the first label that names a
    /// work item or a parley of these titles, else the first label that names nothing, else `title`.
    fn of(&self, labels: &[Label], title: &str) -> String {
        labels
            .iter()
            .find_map(|label| self.named(label))
            .or_else(|| {
                labels.iter().find_map(|label| match label {
                    Label::Text(text) => Some(text),
                    _ => None,
                })
            })
            .map_or(title, String::as_str)
            .to_owned()
    }

    /// Whether `labels` name a done work item: one or more work items that they name, by ID or by a parley that shapes
    /// it, are done, and none that they name is open.
    fn done(&self, labels: &[Label]) -> bool {
        let states: Vec<ItemState> = self
            .items
            .values()
            .filter(|item| serves_item(labels, item))
            .map(|item| item.state)
            .collect();
        states.contains(&ItemState::Done) && !states.contains(&ItemState::Open)
    }
}

/// A run that `R` started from the map before a run `preview`, until a read of the runs has it, also the last read
/// when its start ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunStart {
    pub preview: u64,
    /// What runs it: its workflow, or `chain`.
    pub workflow: String,
    /// Its work item, as the map before the run showed it.
    pub title: String,
    /// Its run ID, once its start command gave it.
    pub run: Option<String>,
}

impl Runs {
    /// Whether the run `id` is on home or ended.
    fn has(&self, id: &str) -> bool {
        self.home.iter().any(|run| run.id == id) || self.ended.iter().any(|run| run.id == id)
    }
}

impl Model {
    /// The runs of the selected project, none while its first read runs.
    pub(super) fn listed(&self) -> &Runs {
        self.kept.runs(&self.selected_host().name)
    }

    /// The runs of home, in their order, with the titles of their labels, and at `ItemDone` when their work item is done.
    pub fn runs(&self) -> &[Run] {
        &self.titled.home
    }

    /// The count of the runs of home that another version of workflows saved, which home leaves out.
    pub fn other_versions(&self) -> usize {
        self.runs()
            .iter()
            .filter(|run| run.status.other_version())
            .count()
    }

    /// The runs that ended, the newest first, also those of a script from stdin, with the titles of their labels.
    pub fn ended(&self) -> &[Ended] {
        &self.titled.ended
    }

    /// Gives the kept runs of the selected project the titles of their labels, from the last titles that the watched
    /// store gave (see `Titles`). A run of home that no label gives a title has no title when workflows gives it the name
    /// of its workflow, as it does for a run with no text argument. A run of home at `NotOnMain` whose labels name a done
    /// work item of these items goes to `ItemDone`.
    pub(super) fn retitle(&mut self) {
        let mut runs = self.listed().clone();
        for run in &mut runs.home {
            let title = if run.title == run.workflow {
                ""
            } else {
                &run.title
            };
            run.title = self.titles.of(&run.labels, title);
            if let Place::NotOnMain(judge) = &run.place
                && self.titles.done(&run.labels)
            {
                run.place = Place::ItemDone(judge.clone());
            }
        }
        for run in &mut runs.ended {
            run.title = self.titles.of(&run.labels, &run.title);
        }
        self.titled = runs;
    }

    /// Forgets the last titles of the store, which are of the project that the app leaves.
    pub(super) fn forget_titles(&mut self) {
        self.titles = Titles::default();
    }

    /// Forgets the starts of `R`, which are of the project that the app leaves. The runs of each project stay.
    pub(super) fn forget_starts(&mut self) {
        self.starts.clear();
    }

    /// Removes each start whose run the last read has.
    pub(super) fn end_starts(&mut self) {
        let runs = self.kept.runs(&self.hosts[self.current].name);
        self.starts
            .retain(|start| !start.run.as_ref().is_some_and(|id| runs.has(id)));
    }

    /// Whether the first read of the runs of the selected project has not ended.
    pub fn reading(&self) -> bool {
        !self.kept.has(&self.selected_host().name)
    }

    /// The runs that `R` started, until a read has them, the newest first.
    pub fn starts(&self) -> &[RunStart] {
        &self.starts
    }

    /// Takes a read of the runs of `project`: its runs, which the model keeps for that project, or an error that keeps
    /// the runs of the model. It ignores a read of another project, and gives whether it took the read. The cursor of
    /// the library stays on its run, and the cursor of home on its line. A read ends the first read, also when it
    /// fails, and a read that has the run of a start ends its line. A running run with no step that runs keeps the
    /// steps of the last read while it runs. The runs take the titles of what they serve (see `retitle`).
    pub fn read(&mut self, project: &str, runs: Result<Runs, String>) -> bool {
        if project != self.selected_host().name {
            return false;
        }
        let delivered = !self.reading();
        self.change_home(delivered, |model| match runs {
            Ok(mut runs) => {
                for run in &mut runs.home {
                    if let Some(place) = model.last_steps(run) {
                        run.place = place;
                    }
                }
                model.kept.keep(project, runs);
                model.retitle();
                model.end_starts();
                model.error = None;
            }
            Err(error) => {
                model.kept.failed(project);
                model.retitle();
                model.error = Some(error);
            }
        });

        true
    }

    /// The steps of the last read of `run`, when it runs with no step that runs and it ran with steps.
    fn last_steps(&self, run: &Run) -> Option<Place> {
        if run.status.state != State::Running || run.place != Place::Status {
            return None;
        }

        self.runs()
            .iter()
            .find(|old| old.id == run.id && old.status.state == State::Running)
            .map(|old| old.place.clone())
            .filter(|place| matches!(place, Place::Steps(_)))
    }
}
