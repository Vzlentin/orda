//! The app: its start, the update of its model by an event, and the reads of the runs.

use std::time::{Duration, Instant};

use ratatui::crossterm::event::Event;

use crate::env::Env;
use crate::keys::{self, Action};
use crate::model::Model;
use crate::projects::{self, Error};
use crate::runs::Reader;

/// What the loop does after an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Quit,
}

/// The model, the environment that its reads use, and the thread that reads the runs.
#[derive(Debug)]
pub struct App {
    env: Env,
    model: Model,
    reader: Reader,
}

impl App {
    /// The app on the project of `orda [<project>]`, with its branch, and a first read of its runs that runs.
    pub fn start(env: Env, arg: Option<&str>) -> Result<App, Error> {
        let projects = projects::read(&env)?;
        let current = projects::resolve(&projects, arg, &env)?;
        let model = Model::new(projects, current, |project| projects::branch(project, &env));
        let reader = Reader::start(env.clone(), model.project().clone());

        Ok(App { env, model, reader })
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    /// Applies the action of `event`. A digit selects the project at its place and reads its branch, and does nothing
    /// when no project is there. A digit that changes the project asks for a read of its runs.
    pub fn update(&mut self, event: &Event) -> Flow {
        let Event::Key(key) = event else {
            return Flow::Continue;
        };

        match keys::action(key, self.model.typing()) {
            Some(Action::Quit) => return Flow::Quit,
            Some(Action::Project(index)) => {
                if self
                    .model
                    .select(index, |project| projects::branch(project, &self.env))
                {
                    self.reader.request(self.model.project().clone());
                }
            }
            Some(Action::Tab) => self.model.tab(),
            Some(Action::Library(edit)) => self.model.edit(edit),
            None => {}
        }

        Flow::Continue
    }

    /// Takes the reads that came, after a wait of at most `timeout` for a read of the selected project, and gives
    /// whether such a read came.
    pub fn receive(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut taken = false;

        loop {
            let wait = if taken {
                Duration::ZERO
            } else {
                deadline.saturating_duration_since(Instant::now())
            };

            let Some(read) = self.reader.receive(wait) else {
                return taken;
            };

            taken |= self.model.read(&read.project, read.runs);
        }
    }
}
