//! The app: its start, and the update of its model by an event.

use ratatui::crossterm::event::Event;

use crate::env::Env;
use crate::keys::{self, Action};
use crate::model::Model;
use crate::projects::{self, Error};

/// What the loop does after an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Quit,
}

/// The model, and the environment that its reads use.
#[derive(Debug)]
pub struct App {
    env: Env,
    model: Model,
}

impl App {
    /// The app on the project of `orda [<project>]`, with its branch.
    pub fn start(env: Env, arg: Option<&str>) -> Result<App, Error> {
        let projects = projects::read(&env)?;
        let current = projects::resolve(&projects, arg, &env)?;
        let model = Model::new(projects, current, |project| projects::branch(project, &env));

        Ok(App { model, env })
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    /// Applies the action of `event`. A digit selects the project at its place and reads its branch, and does nothing
    /// when no project is there.
    pub fn update(&mut self, event: &Event) -> Flow {
        let Event::Key(key) = event else {
            return Flow::Continue;
        };

        match keys::action(key) {
            Some(Action::Quit) => Flow::Quit,
            Some(Action::Project(index)) => {
                self.model
                    .select(index, |project| projects::branch(project, &self.env));

                Flow::Continue
            }
            None => Flow::Continue,
        }
    }
}
