//! The runs of the project in the model: whether their first read ended, and the runs that `R` started, until a read
//! has them.

use super::{Ended, Model, Place, Run, Runs, Status};

/// The runs of the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listing {
    /// The first read of the runs of the project has not ended.
    Reading,
    /// The runs of the last read that succeeded, or none after a first read that failed.
    Read(Runs),
}

/// The runs of a project that has none.
static NONE: Runs = Runs {
    home: Vec::new(),
    ended: Vec::new(),
    works: Vec::new(),
};

impl Listing {
    /// The runs, none while the first read runs.
    pub fn runs(&self) -> &Runs {
        match self {
            Listing::Reading => &NONE,
            Listing::Read(runs) => runs,
        }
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
    /// The runs of home, in their order.
    pub fn runs(&self) -> &[Run] {
        &self.listing.runs().home
    }

    /// The runs that ended, the newest first, also those of a script from stdin.
    pub fn ended(&self) -> &[Ended] {
        &self.listing.runs().ended
    }

    /// Forgets the runs of the project and the starts of `R`, until the first read of the runs of another project.
    pub(super) fn forget_runs(&mut self) {
        self.listing = Listing::Reading;
        self.starts.clear();
    }

    /// Removes each start whose run the last read has.
    pub(super) fn end_starts(&mut self) {
        let runs = self.listing.runs();
        self.starts
            .retain(|start| !start.run.as_ref().is_some_and(|id| runs.has(id)));
    }

    /// Whether the first read of the runs of the project has not ended.
    pub fn reading(&self) -> bool {
        self.listing == Listing::Reading
    }

    /// The runs that `R` started, until a read has them, the newest first.
    pub fn starts(&self) -> &[RunStart] {
        &self.starts
    }

    /// Takes a read of the runs of `project`: its runs, or an error that keeps the runs of the model. It ignores a read
    /// of another project, and gives whether it took the read. The cursor of the library stays on its run. A read ends
    /// the first read, also when it fails, and a read that has the run of a start ends its line. A running run with no
    /// step that runs keeps the steps of the last read while it runs.
    pub fn read(&mut self, project: &str, runs: Result<Runs, String>) -> bool {
        if project != self.project().name {
            return false;
        }

        match runs {
            Ok(mut runs) => {
                for run in &mut runs.home {
                    if let Some(place) = self.last_steps(run) {
                        run.place = place;
                    }
                }
                self.listing = Listing::Read(runs);
                self.end_starts();
                self.error = None;
            }
            Err(error) => {
                if self.reading() {
                    self.listing = Listing::Read(Runs::default());
                }
                self.error = Some(error);
            }
        }

        true
    }

    /// The steps of the last read of `run`, when it runs with no step that runs and it ran with steps.
    fn last_steps(&self, run: &Run) -> Option<Place> {
        if run.status != Status::Running || run.place != Place::Status {
            return None;
        }

        self.runs()
            .iter()
            .find(|old| old.id == run.id && old.status == Status::Running)
            .map(|old| old.place.clone())
            .filter(|place| matches!(place, Place::Steps(_)))
    }
}
