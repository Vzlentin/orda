//! The state of the app.

use std::path::PathBuf;

/// A harness project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub name: String,
    pub dir: PathBuf,
}

/// The state that the views draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    projects: Vec<Project>,
    current: usize,
    branch: Option<String>,
}

impl Model {
    /// The model with the project at `current` selected, and the branch that `branch_of` gives for it.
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

    /// Selects the project at `index`, with the branch that `branch_of` gives for it. It does nothing, and does not call
    /// `branch_of`, when no project is there.
    pub fn select(&mut self, index: usize, branch_of: impl FnOnce(&Project) -> Option<String>) {
        if let Some(project) = self.projects.get(index) {
            self.branch = branch_of(project);
            self.current = index;
        }
    }
}
