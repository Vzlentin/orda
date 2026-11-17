//! The action that waits for the confirm `y/n` on home, the agent view or the map: its question, and what `y` gives.

use super::Open;
use super::land::Landing;
use super::reply::Submit;
use super::stop::Stopping;
use super::store::Ending;
use crate::host::ParleyEnd;
use crate::project::Request;

/// An action that waits for the confirm: the end of a contract of home, the stop of a live agent, or the land of a run
/// of home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirming {
    End(Ending),
    Stop(Stopping),
    Land(Landing),
}

impl Confirming {
    /// The question of the key line: `end <title>? y/n` or `drop <title>? y/n` for a contract, `stop <name>? y/n` for
    /// an agent, `land <branch> on main? y/n` for a run.
    pub fn question(&self) -> String {
        match self {
            Confirming::End(ending) => {
                let verb = match ending.end {
                    ParleyEnd::Done => "end",
                    ParleyEnd::Dropped => "drop",
                };
                format!("{verb} {}? y/n", ending.title)
            }
            Confirming::Stop(stopping) => format!("stop {}? y/n", stopping.name),
            Confirming::Land(landing) => format!("land {} on main? y/n", landing.branch),
        }
    }

    /// What `y` gives: the request of the end or of the stop, or the land of the run to open.
    pub fn answer(self) -> Submit {
        match self {
            Confirming::End(ending) => Submit::Request(Request::End {
                slug: ending.slug,
                status: ending.end,
            }),
            Confirming::Stop(stopping) => Submit::Request(Request::Stop(stopping.target)),
            Confirming::Land(landing) => Submit::Open(Open::Land(landing.id)),
        }
    }
}
