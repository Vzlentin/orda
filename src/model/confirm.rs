//! The action that waits for the confirm `y/n` on home, the agent view or the map: its question, and the request
//! that `y` gives.

use super::stop::Stopping;
use super::store::Ending;
use crate::host::ParleyEnd;
use crate::project::Request;

/// An action that waits for the confirm: the end of a contract of home, or the stop of a live agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirming {
    End(Ending),
    Stop(Stopping),
}

impl Confirming {
    /// The question of the key line: `end <title>? y/n` or `drop <title>? y/n` for a contract, `stop <name>? y/n` for
    /// an agent.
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
        }
    }

    /// The request that `y` gives.
    pub fn request(self) -> Request {
        match self {
            Confirming::End(ending) => Request::End {
                slug: ending.slug,
                status: ending.end,
            },
            Confirming::Stop(stopping) => Request::Stop(stopping.target),
        }
    }
}
