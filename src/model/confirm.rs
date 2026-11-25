//! The action that waits for the confirm `y/n` on the board, home, the agent view, the map or the rules: its question,
//! and what `y` gives.

use super::Open;
use super::contract::Dropping;
use super::land::Landing;
use super::reply::Submit;
use super::stop::Stopping;
use crate::project::{ItemEnd, Request, RuleChange};

/// An action that waits for the confirm: the end of the work item `id` of the board with its title, the stop of a live
/// agent, the land of a run of home, the drop of a parley of home, or the delete of the rule
/// `id` with its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirming {
    Item {
        id: u64,
        title: String,
        state: ItemEnd,
    },
    Stop(Stopping),
    Land(Landing),
    Drop(Dropping),
    Delete {
        id: u64,
        name: String,
    },
}

impl Confirming {
    /// The question of the key line: `done <title>? y/n` or `drop <title>? y/n` for a work item, `stop <name>? y/n` for
    /// an agent, `land <branch> on main? y/n` for a run, `drop <title>? y/n` for a parley, `delete <name>? y/n` for a
    /// rule.
    pub fn question(&self) -> String {
        match self {
            Confirming::Item { title, state, .. } => {
                let verb = match state {
                    ItemEnd::Done => "done",
                    ItemEnd::Dropped => "drop",
                };
                format!("{verb} {title}? y/n")
            }
            Confirming::Stop(stopping) => format!("stop {}? y/n", stopping.name),
            Confirming::Land(landing) => format!("land {} on main? y/n", landing.branch),
            Confirming::Drop(dropping) => format!("drop {}? y/n", dropping.title),
            Confirming::Delete { name, .. } => format!("delete {name}? y/n"),
        }
    }

    /// What `y` gives: the request of the end of the work item, of the stop, of the drop of the parley or of the
    /// delete, or the land of the run to open.
    pub fn answer(self) -> Submit {
        match self {
            Confirming::Item { id, state, .. } => Submit::Request(Request::Item { id, state }),
            Confirming::Stop(stopping) => Submit::Request(Request::Stop(stopping.target)),
            Confirming::Land(landing) => Submit::Open(Open::Land(landing.id)),
            Confirming::Drop(dropping) => Submit::Request(Request::DropParley {
                slug: dropping.slug,
            }),
            Confirming::Delete { id, .. } => {
                Submit::Request(Request::Rule(RuleChange::Delete { id }))
            }
        }
    }
}
