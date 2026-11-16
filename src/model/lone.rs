//! The asks with no parley: each open ask of the store that no parley and no run asks, with the khan of home whose
//! conversation asks it, the ask view that opens on one, and its close once its ask is no longer open.

use super::ask::Ask;
use super::parley::{ParleyState, ParleyView, Subject};
use super::{Agent, Model, Open, Role, View};
use crate::project::{AskState, Store};

/// What runs the line of an ask on home, and the first word of the top line of the ask view.
pub const ASK: &str = "ask";

/// The start of the asker of an ask of a run of workflows: the waiting run shows that ask.
const RUN: &str = "workflows:";

/// An open ask of the store with no parley, that no run asks: its ID, its asker, the node ID of the khan of home whose
/// conversation is the asker, when it asks, and the question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoneAsk {
    pub id: u64,
    pub asker: String,
    pub khan: Option<String>,
    pub at: u64,
    pub ask: Ask,
}

impl LoneAsk {
    /// The open asks of `store` with no parley and no run as asker, in store order, each with the khan line of `agents`
    /// whose conversation asks it.
    pub fn of(store: &Store, agents: &[Agent]) -> Vec<LoneAsk> {
        store
            .asks
            .iter()
            .filter(|ask| {
                ask.parley.is_none()
                    && matches!(ask.state, AskState::Open)
                    && !ask.asker.starts_with(RUN)
            })
            .filter_map(|ask| {
                let khan = agents.iter().find(|agent| {
                    agent.role == Role::Khan
                        && agent.conversation.as_deref() == Some(ask.asker.as_str())
                });

                Some(LoneAsk {
                    id: ask.id,
                    asker: ask.asker.clone(),
                    khan: khan.map(|agent| agent.id.clone()),
                    at: ask.at,
                    ask: Ask::of(ask)?,
                })
            })
            .collect()
    }
}

impl Model {
    /// The open asks of the store with no parley that no run asks, none while the store is not watched.
    pub fn asks(&self) -> &[LoneAsk] {
        &self.asks
    }

    /// `enter` on an ask of home: opens the ask view on it, with the work item of its khan, else the first line of the
    /// ask, and gives its khan to watch. With no khan, the view waits for an answer at once, and watches nothing.
    pub(super) fn show_ask(&mut self, ask: LoneAsk) -> Option<Open> {
        let khan = ask.khan.clone();
        let work = khan
            .as_deref()
            .and_then(|id| self.home_agent(id))
            .map_or_else(|| ask.ask.line().to_owned(), |agent| agent.title.clone());
        let mut view = ParleyView::new(khan.clone(), Subject::Ask(ask), work);
        if khan.is_none() {
            view.state = ParleyState::Idle;
        }
        self.view = View::Parley(Box::new(view));

        khan.map(Open::Parley)
    }

    /// Takes the asks with no parley of the store, with the khan lines of home. The ask view takes its ask again, and
    /// goes back to home once its ask is no longer open.
    pub(super) fn take_asks(&mut self) {
        self.asks = self
            .store
            .watched()
            .map(|store| LoneAsk::of(store, &self.agents))
            .unwrap_or_default();

        if let View::Parley(view) = &mut self.view
            && let Subject::Ask(shown) = &mut view.subject
        {
            match self.asks.iter().find(|ask| ask.id == shown.id) {
                Some(ask) => *shown = ask.clone(),
                None => self.view = View::Home,
            }
        }
    }
}
