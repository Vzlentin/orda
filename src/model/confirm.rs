//! The action that waits for the confirm `y/n` on the board, home, the agent view, the map or the rules: its question,
//! and what `y` gives.

use std::fmt;

use super::Open;
use super::contract::Dropping;
use super::land::Landing;
use super::reply::Submit;
use super::stop::Stopping;
use crate::project::{ItemEnd, Request, RuleChange};

/// The question of a confirm in three parts: the fixed words `before` the free `text` (a title, a name or a branch),
/// and the fixed words `after` it. It prints as the whole question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Question<'a> {
    pub before: &'static str,
    pub text: &'a str,
    pub after: &'static str,
}

impl fmt::Display for Question<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}{}", self.before, self.text, self.after)
    }
}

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
    /// an agent, `land <branch> on main? y/n` for a run, `drop <title>? y/n` for a parley, `drop <title> and its
    /// item? y/n` for a parley with its work item, or `delete <name>? y/n` for a rule. Its parts keep the free text
    /// apart from the fixed words around it.
    pub fn question(&self) -> Question<'_> {
        let (before, text, after) = match self {
            Confirming::Item { title, state, .. } => {
                let verb = match state {
                    ItemEnd::Done => "done ",
                    ItemEnd::Dropped => "drop ",
                };
                (verb, title.as_str(), "? y/n")
            }
            Confirming::Stop(stopping) => ("stop ", stopping.name.as_str(), "? y/n"),
            Confirming::Land(landing) => ("land ", landing.branch.as_str(), " on main? y/n"),
            Confirming::Drop(dropping) => {
                let after = match dropping.item {
                    Some(_) => " and its item? y/n",
                    None => "? y/n",
                };
                ("drop ", dropping.title.as_str(), after)
            }
            Confirming::Delete { name, .. } => ("delete ", name.as_str(), "? y/n"),
        };
        Question {
            before,
            text,
            after,
        }
    }

    /// What `y` gives: the request of the end of the work item, of the stop, of the drop of the parley or of the
    /// delete, the drop of the parley then of its work item, or the land of the run to open.
    pub fn answer(self) -> Submit {
        match self {
            Confirming::Item { id, state, .. } => Submit::Request(Request::Item { id, state }),
            Confirming::Stop(stopping) => Submit::Request(Request::Stop(stopping.target)),
            Confirming::Land(landing) => Submit::Open(Open::Land(landing.id)),
            Confirming::Drop(Dropping { slug, item, .. }) => {
                let drop = Request::DropParley { slug };
                match item {
                    Some(id) => Submit::Requests(vec![
                        drop,
                        Request::Item {
                            id,
                            state: ItemEnd::Dropped,
                        },
                    ]),
                    None => Submit::Request(drop),
                }
            }
            Confirming::Delete { id, .. } => {
                Submit::Request(Request::Rule(RuleChange::Delete { id }))
            }
        }
    }
}
