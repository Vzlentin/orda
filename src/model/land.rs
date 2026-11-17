//! The land of a run of home at `not on main`: which run `L` lands, and the branch that its confirm shows.

use super::confirm::Confirming;
use super::{HomeLine, Model, Place, Run, View};

/// The land of a run: its ID, and the branch that the confirm shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landing {
    pub id: String,
    pub branch: String,
}

impl Model {
    /// The land that `L` asks for: the run of the line of the cursor of home, while it is `not on main` and has a
    /// branch. Nothing on another line and in another view.
    pub fn landable(&self) -> Option<Landing> {
        if self.view != View::Home {
            return None;
        }
        match self.home().get(self.home_cursor())? {
            HomeLine::Run(run) => landing(run),
            _ => None,
        }
    }

    /// `L` on home: the land of the run of the cursor waits for the confirm, when there is one.
    pub fn land(&mut self) {
        if let Some(landing) = self.landable() {
            self.confirming = Some(Confirming::Land(landing));
        }
    }
}

/// The land of `run`, while it is `not on main` and has a branch.
fn landing(run: &Run) -> Option<Landing> {
    let branch = run.branch.clone()?;

    matches!(run.place, Place::NotOnMain(_)).then(|| Landing {
        id: run.id.clone(),
        branch,
    })
}
