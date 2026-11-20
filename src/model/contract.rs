//! The parleys of the store: each open parley and each contract of the store of the project, with its numbered asks,
//! where it is, and its terms; the place of each contract, from the runs that serve it or its work item, and the work
//! item that a parley shapes; the kurultai nodes, each with the parley that it serves or the new parley that Orda
//! started it on, by its handle; the open parleys that no live kurultai asks, and what `enter` on a parley of home
//! opens. The agents of home, khan and the kurultais with the title and the place of their parley, and the line of one
//! by its node ID. The kurultais that Orda stops: at once when their
//! parley is done or dropped, and on a contract once their todos are done or dropped. Also the build again of all that
//! comes from the watches of the tree and of the store together.

use super::ask::Ask;
use super::parley::{ParleyView, Subject};
use super::{Agent, AgentPlace, Model, Open, ParleyNode, Place, Role, Runs, Serves, View};
use crate::project::{ParleyStatus, Store, StoreAsk, StoreItem};

/// An open parley or a contract of the store: its slug, its title, its goal, whether it is a contract, and its asks
/// that are open or answered, in the order of their numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parley {
    pub slug: String,
    pub title: String,
    pub goal: String,
    pub contract: bool,
    pub asks: Vec<ParleyAsk>,
}

/// An ask of a parley of the store: its ID in the store, its number in the parley, and the question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParleyAsk {
    pub id: u64,
    pub n: u64,
    pub ask: Ask,
}

/// Where a parley is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// An ask with options is open: the first one, number `n`, of the highest number `m` of an ask with options.
    Question { n: u64, m: u64 },
    /// No ask with options is open, and the read-back, an ask with no options, is open.
    ReadBack,
    /// No ask is open: the parley waits for its agent.
    Waiting,
    /// The parley is a contract.
    Contract,
}

/// Where a contract is, from the runs that serve it, as the run rule `model::place` puts them on home or off it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractPlace {
    /// No run on home and no run that ended serves it.
    Waits,
    /// A run on home that is not at `Place::NotOnMain` serves it.
    AtWork,
    /// Each run on home that serves it is at `Place::NotOnMain`.
    NotOnMain,
    /// No run on home serves it, and a run that ended serves it.
    OnMain,
}

impl ContractPlace {
    /// The place of the contract `slug` in `runs`, from the runs that serve it and the runs that serve its open work
    /// item `item`.
    pub fn of(runs: &Runs, slug: &str, item: Option<u64>) -> ContractPlace {
        let serves_it = |serves: &Option<Serves>| match serves {
            Some(Serves::Parley(of)) => of == slug,
            Some(Serves::Item(of)) => item == Some(*of),
            None => false,
        };
        let home: Vec<_> = runs
            .home
            .iter()
            .filter(|run| serves_it(&run.serves))
            .collect();

        if home
            .iter()
            .any(|run| !matches!(run.place, Place::NotOnMain(_)))
        {
            ContractPlace::AtWork
        } else if !home.is_empty() {
            ContractPlace::NotOnMain
        } else if runs.ended.iter().any(|run| serves_it(&run.serves)) {
            ContractPlace::OnMain
        } else {
            ContractPlace::Waits
        }
    }

    /// The words of the place.
    pub fn as_str(self) -> &'static str {
        match self {
            ContractPlace::Waits => "waits",
            ContractPlace::AtWork => "at work",
            ContractPlace::NotOnMain => "not on main",
            ContractPlace::OnMain => "on main",
        }
    }
}

/// A term of a contract: an ask with options and its answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    pub n: u64,
    pub title: String,
    /// The label of the option of the answer, or the label of an answer in own words.
    pub label: String,
    pub words: Vec<String>,
}

impl Parley {
    /// The open parleys and the contracts of `store`, in ID order, each with its asks.
    pub fn of(store: &Store) -> Vec<Parley> {
        store
            .parleys
            .iter()
            .filter_map(|parley| {
                let contract = match parley.status {
                    ParleyStatus::Open => false,
                    ParleyStatus::Contract => true,
                    ParleyStatus::Done | ParleyStatus::Dropped | ParleyStatus::Unknown => {
                        return None;
                    }
                };
                let mut asks: Vec<(u64, &StoreAsk)> = store
                    .asks
                    .iter()
                    .filter_map(|ask| {
                        let of = ask.parley.filter(|of| of.id == parley.id)?;
                        Some((of.n, ask))
                    })
                    .collect();
                asks.sort_by_key(|(n, _)| *n);

                Some(Parley {
                    slug: parley.slug.clone(),
                    title: parley.title.clone(),
                    goal: parley.goal.clone(),
                    contract,
                    asks: asks
                        .into_iter()
                        .filter_map(|(n, of)| {
                            Some(ParleyAsk {
                                id: of.id,
                                n,
                                ask: Ask::of(of)?,
                            })
                        })
                        .collect(),
                })
            })
            .collect()
    }

    /// Its first open ask with options.
    pub fn question(&self) -> Option<&ParleyAsk> {
        self.asks
            .iter()
            .find(|of| of.ask.answer.is_none() && !of.ask.options.is_empty())
    }

    /// Its open read-back: an open ask with no options.
    pub fn read_back(&self) -> Option<&ParleyAsk> {
        self.asks
            .iter()
            .find(|of| of.ask.answer.is_none() && of.ask.options.is_empty())
    }

    /// Where it is: the contract, else its question, else its read-back, else it waits.
    pub fn stage(&self) -> Stage {
        if self.contract {
            return Stage::Contract;
        }
        if let Some(question) = self.question() {
            let n = question.n;
            let m = self
                .asks
                .iter()
                .filter(|of| !of.ask.options.is_empty())
                .map(|of| of.n)
                .fold(n, u64::max);
            return Stage::Question { n, m };
        }
        match self.read_back() {
            Some(_) => Stage::ReadBack,
            None => Stage::Waiting,
        }
    }

    /// The place of its agent on home: its question, its read-back, else the state of the agent.
    pub fn place(&self) -> AgentPlace {
        match self.stage() {
            Stage::Question { n, m } => AgentPlace::Question { n, m },
            Stage::ReadBack => AgentPlace::ReadBack,
            Stage::Waiting | Stage::Contract => AgentPlace::State,
        }
    }

    /// Its terms: its asks with options that have an answer, in order.
    pub fn terms(&self) -> Vec<Term> {
        self.asks
            .iter()
            .filter(|of| !of.ask.options.is_empty())
            .filter_map(|of| {
                Some(Term {
                    label: of.ask.label()?,
                    n: of.n,
                    title: of.ask.title.clone(),
                    words: of.ask.words().to_vec(),
                })
            })
            .collect()
    }
}

impl Model {
    /// The open parleys and the contracts of the store, in ID order, none while the store is not watched.
    pub fn parleys(&self) -> &[Parley] {
        &self.parleys
    }

    /// The parley `slug` of the store.
    pub fn parley(&self, slug: &str) -> Option<&Parley> {
        self.parleys.iter().find(|parley| parley.slug == slug)
    }

    /// The slug of the parley of the kurultai with the node ID `id`.
    pub fn kurultai_slug(&self, id: &str) -> Option<&str> {
        self.kurultais()
            .find(|(node, _)| node.id == id)
            .map(|(_, slug)| slug)
    }

    /// The kurultai nodes of the watch of the tree, each with the slug of its parley: the parley that it serves, else the
    /// new parley that Orda started it on in the selected project. None with no watch of the tree.
    fn kurultais(&self) -> impl Iterator<Item = (&ParleyNode, &str)> {
        let started = self.started_parleys.get(&self.project().name);
        self.host
            .watched()
            .into_iter()
            .flat_map(|watch| watch.parleys.iter())
            .filter_map(move |node| {
                let slug = node
                    .slug
                    .as_deref()
                    .or_else(|| started?.get(&node.id).map(String::as_str))?;
                Some((node, slug))
            })
    }

    /// Keeps `slug`, the new parley of the kurultai `handle` that Orda started in `project`, which the tree does not
    /// give. The agents of home change only for the selected project.
    pub(super) fn keep_kurultai(&mut self, project: &str, handle: &str, slug: &str) {
        self.started_parleys
            .entry(project.to_owned())
            .or_default()
            .insert(handle.to_owned(), slug.to_owned());
        if project == self.project().name {
            self.agents = self.home_agents();
        }
    }

    /// The open parleys of the store that no live kurultai asks: a parley of a Pi chat, or of an agent that ended.
    /// With no watch of the tree, there are none.
    pub fn unasked(&self) -> Vec<&Parley> {
        if self.host.watched().is_none() {
            return Vec::new();
        }

        self.parleys
            .iter()
            .filter(|parley| !parley.contract)
            .filter(|parley| {
                !self
                    .kurultais()
                    .any(|(node, slug)| node.state.is_some() && slug == parley.slug)
            })
            .collect()
    }

    /// The contracts of the store, in ID order, each with its place. Until the first read of the runs ends, each
    /// contract waits.
    pub fn contracts(&self) -> Vec<(&Parley, ContractPlace)> {
        let runs = self.listed();

        self.parleys
            .iter()
            .filter(|parley| parley.contract)
            .map(|parley| {
                let item = self.shaped(&parley.slug).map(|item| item.id);
                (parley, ContractPlace::of(runs, &parley.slug, item))
            })
            .collect()
    }

    /// The open work item of the store that the parley `slug` shapes.
    pub fn shaped(&self, slug: &str) -> Option<&StoreItem> {
        self.store_items()
            .iter()
            .find(|item| item.shaped_by().any(|of| of == slug))
    }

    /// `enter` on a parley of home: a contract opens its contract screen and gives nothing, and an open parley with no
    /// agent gives the start of a kurultai that takes it.
    pub(super) fn open_parley(&mut self, parley: Parley) -> Option<Open> {
        if parley.contract {
            self.show_contract(parley);
            return None;
        }

        self.take(parley)
    }

    /// `enter` on a contract of home: opens its contract screen, from the store, with no agent.
    pub(super) fn show_contract(&mut self, parley: Parley) {
        let title = parley.title.clone();
        let slug = parley.slug.clone();
        let subject = Subject::Parley {
            slug,
            parley: Some(parley),
        };
        let view = ParleyView::new(None, subject, title);
        self.view = View::Parley(Box::new(view));
    }

    /// Builds again what comes from the watches of the tree and of the store together: the parleys of the store and the
    /// parley of the parley view, the agents of home, the asks with no parley and the ask of the ask view, and the
    /// titles of the runs. A change of the links of the parley view clears its selected link. It gives the kurultais to
    /// stop.
    pub(super) fn derive(&mut self) -> Vec<String> {
        let links = self.parley_links();
        self.take_parleys();
        self.agents = self.home_agents();
        self.take_asks();
        if let View::Parley(view) = &mut self.view
            && Some(view.links()) != links
        {
            view.link = None;
        }
        self.retitle();
        self.stops()
    }

    /// The links of the parley view, none on another view.
    fn parley_links(&self) -> Option<Vec<String>> {
        match &self.view {
            View::Parley(view) => Some(view.links()),
            _ => None,
        }
    }

    /// Takes the parleys of the store, and gives the parley view its parley.
    fn take_parleys(&mut self) {
        self.parleys = self.store.watched().map(Parley::of).unwrap_or_default();
        if let View::Parley(view) = &mut self.view
            && let Some(slug) = view.slug()
        {
            let parley = self
                .parleys
                .iter()
                .find(|parley| parley.slug == slug)
                .cloned();
            view.take(parley);
        }
    }

    /// The agent line of the agent with the node ID `id` in the tree, khan or kurultai, which home can hide: none until
    /// the tree has it, and none for a kurultai once its parley is not open.
    pub fn home_agent(&self, id: &str) -> Option<&Agent> {
        self.agents.iter().find(|agent| agent.id == id)
    }

    /// The agent lines of the tree, which home can hide: the lines of khan of the watch of the tree, then the line of
    /// each kurultai node, none with no watch of the tree.
    fn home_agents(&self) -> Vec<Agent> {
        let Some(watch) = self.host.watched() else {
            return Vec::new();
        };
        let kurultais = self
            .kurultais()
            .filter_map(|(node, slug)| self.kurultai_line(node, slug));

        watch.agents.iter().cloned().chain(kurultais).collect()
    }

    /// The status of the parley `slug` in the store, in every status, none while the store does not have it.
    fn status(&self, slug: &str) -> Option<ParleyStatus> {
        let store = self.store.watched()?;

        store
            .parleys
            .iter()
            .find(|parley| parley.slug == slug)
            .map(|parley| parley.status)
    }

    /// The line of the kurultai `node` of the parley `slug`: the title and the place of its parley, else its slug at its
    /// state while the store does not have its parley. An ended kurultai, and a kurultai whose parley is not open, have
    /// no line.
    fn kurultai_line(&self, node: &ParleyNode, slug: &str) -> Option<Agent> {
        let state = node.state?;
        if self
            .status(slug)
            .is_some_and(|status| status != ParleyStatus::Open)
        {
            return None;
        }
        let parley = self.parley(slug);

        Some(Agent {
            id: node.id.clone(),
            role: Role::Parley,
            title: parley.map_or_else(|| slug.to_owned(), |parley| parley.title.clone()),
            state,
            place: parley.map_or(AgentPlace::State, Parley::place),
            todos: node.todos.clone(),
            since: None,
            conversation: None,
        })
    }

    /// The kurultais to stop, once each: each live kurultai node whose parley is done or dropped, and each live
    /// kurultai node whose parley is a contract, or in a status that Orda does not know, once each of its todos is done
    /// or dropped.
    fn stops(&mut self) -> Vec<String> {
        let stops: Vec<String> = self
            .kurultais()
            .filter(|(node, _)| node.state.is_some() && !self.stopped.contains(&node.id))
            .filter(|(node, slug)| match self.status(slug) {
                None | Some(ParleyStatus::Open) => false,
                Some(ParleyStatus::Done | ParleyStatus::Dropped) => true,
                Some(ParleyStatus::Contract | ParleyStatus::Unknown) => node.settled,
            })
            .map(|(node, _)| node.id.clone())
            .collect();
        self.stopped.extend(stops.iter().cloned());

        stops
    }
}
