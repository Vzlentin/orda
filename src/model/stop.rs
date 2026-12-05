//! The stop of a live agent from the agent view or the map: which agent `x` stops, and the name and target of its
//! stop.

use super::agent::{Above, Target};
use super::walk::Map;
use super::{Mark, Model, View};

/// The stop of an agent: the name that the confirm shows, and the agent to stop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stopping {
    pub name: String,
    pub target: Target,
}

impl Model {
    /// The stop that `x` asks for: on a map, the agent under the try of the cursor while it is at work in a run that
    /// has not ended; on the agent view of a run, the same agent, when it is the agent of the view; on the view of
    /// khan or of an agent under a Pi session, that agent while it has a line on home. Nothing in another view.
    pub fn stoppable(&self) -> Option<Stopping> {
        match &self.view {
            View::Map(map) => live(map),
            View::Agent(view) => match &view.above {
                Above::Map(map) => live(map).filter(|stopping| stopping.target == view.target),
                Above::Home => match &view.target {
                    Target::Handle(id) => self.home_agent(id).map(|_| Stopping {
                        name: view.name.clone(),
                        target: view.target.clone(),
                    }),
                    Target::Conversation(_) => None,
                },
            },
            _ => None,
        }
    }
}

/// The agent under the try of the cursor of `map`, while it is at work in a run that has not ended.
fn live(map: &Map) -> Option<Stopping> {
    let walk = map.walk.state.ready().filter(|walk| !walk.tree.ended)?;
    let (_, attempt, leaf) = walk.leaf()?;

    (attempt.mark == Mark::AtWork).then(|| Stopping {
        name: leaf.role.clone(),
        target: Target::Conversation(leaf.conversation.clone()),
    })
}
