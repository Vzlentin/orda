//! The lines of home, their order, and since when each is.

use std::borrow::Cow;

use super::contract::{ContractPlace, Parley};
use super::runs::RunStart;
use super::store::{StoreLine, Wait};
use super::todo::{Todo, sort};
use super::{Agent, AgentState, Mark, Model, Role, Run, State};
use crate::host::VERSION;
use crate::project::{MessageState, Rule};
use crate::watch::Link;

/// The title of the line of home with no host, 30 columns: the room of a title at 40 columns.
const NO_HOST: &str = "no host: start an agent with n";

/// A line of home: a degraded state of the host, an agent, a run, a run that `R` starts, a contract with its place, an
/// open parley that no kurultai asks, a todo, a held action or a wait of the store, or an open rule of the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeLine<'a> {
    Rule(&'a Rule),
    Agent(&'a Agent),
    Run(&'a Run),
    Starting(&'a RunStart),
    Contract(&'a Parley, ContractPlace),
    Parley(&'a Parley),
    Todo(&'a Todo),
    Store(StoreLine<'a>),
    Host(HostLine<'a>),
}

/// A line of home for a degraded state of the host, which needs you.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostLine<'a> {
    /// No host listens, or the connection of the tree watch ended.
    Absent,
    /// The error that ended the watch of the tree.
    Tree(&'a str),
    /// The host speaks a protocol number other than the number of Orda.
    Protocol { host: u64 },
    /// The error that ended the watch of the store.
    Store(&'a str),
    /// The error of the last Git step of the folder of the project.
    Git(&'a str),
}

impl HostLine<'_> {
    pub fn key(self) -> HomeKey {
        match self {
            HostLine::Absent => HomeKey::NoHost,
            HostLine::Tree(_) => HomeKey::TreeWatch,
            HostLine::Protocol { .. } => HomeKey::Protocol,
            HostLine::Store(_) => HomeKey::StoreWatch,
            HostLine::Git(_) => HomeKey::VaultGit,
        }
    }

    pub fn mark(self) -> Mark {
        Mark::NeedsYou
    }

    pub fn what(self) -> &'static str {
        "host"
    }

    /// What to do with no host, the error of a watch or of Git, or the protocol numbers of Orda and of the host.
    pub fn title(self) -> String {
        match self {
            HostLine::Absent => NO_HOST.to_owned(),
            HostLine::Tree(error) => format!("tree watch: {error}"),
            HostLine::Protocol { host } => format!("protocol: Orda {VERSION}, host {host}"),
            HostLine::Store(error) => format!("store watch: {error}"),
            HostLine::Git(error) => format!("vault git: {error}"),
        }
    }
}

/// What a line of home is about, which the cursor of home keeps across reads: the node ID of an agent, the run ID of a
/// run, the map before the run of a start, the slug of a parley, the ID of a todo, of a held action, of the message
/// of a wait, or of an open rule, or the degraded state of the host or of the Git repository of the project folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeKey {
    Agent(String),
    Run(String),
    Starting(u64),
    Parley(String),
    Todo(u64),
    Held(u64),
    Message(u64),
    Rule(u64),
    NoHost,
    TreeWatch,
    Protocol,
    StoreWatch,
    VaultGit,
}

/// What `enter` opens on a line of home.
#[derive(Clone, Copy, Debug)]
pub enum Opens<'a> {
    Run(&'a Run),
    Agent(&'a Agent),
    /// A contract, which opens its contract screen, or an open parley that no kurultai asks, which a kurultai takes.
    Parley(&'a Parley),
    /// A draft or a sent message, which opens its thread.
    Wait(Wait<'a>),
    /// An open rule, which opens the list of the rules on it.
    Rule(&'a Rule),
}

/// What `t` answers on a line of home.
#[derive(Clone, Copy, Debug)]
pub enum Answers<'a> {
    /// A waiting run.
    Run(&'a Run),
    /// An idle khan.
    Khan(&'a Agent),
    /// A kurultai, or an open parley that no kurultai asks, which `t` opens as `enter` does.
    Parley,
}

impl<'a> HomeLine<'a> {
    /// What `enter` opens on it: an agent, a run, a parley, a draft or a sent message, or an open rule.
    pub fn opens(self) -> Option<Opens<'a>> {
        match self {
            HomeLine::Agent(agent) => Some(Opens::Agent(agent)),
            HomeLine::Run(run) => Some(Opens::Run(run)),
            HomeLine::Contract(parley, _) | HomeLine::Parley(parley) => Some(Opens::Parley(parley)),
            HomeLine::Store(StoreLine::Draft(wait) | StoreLine::Sent(wait)) => {
                Some(Opens::Wait(wait))
            }
            HomeLine::Rule(rule) => Some(Opens::Rule(rule)),
            HomeLine::Starting(_)
            | HomeLine::Todo(_)
            | HomeLine::Store(StoreLine::Held(..))
            | HomeLine::Host(_) => None,
        }
    }

    /// What `t` answers on it: a waiting run, an idle khan, a kurultai, or an open parley that no kurultai asks.
    pub fn answers(self) -> Option<Answers<'a>> {
        match self {
            HomeLine::Run(run) if run.status.state == State::Waiting => Some(Answers::Run(run)),
            HomeLine::Agent(agent) if agent.role == Role::Parley => Some(Answers::Parley),
            HomeLine::Agent(agent) if agent.state == AgentState::Idle => Some(Answers::Khan(agent)),
            HomeLine::Parley(_) => Some(Answers::Parley),
            HomeLine::Run(_)
            | HomeLine::Agent(_)
            | HomeLine::Starting(_)
            | HomeLine::Contract(..)
            | HomeLine::Todo(_)
            | HomeLine::Store(_)
            | HomeLine::Rule(_)
            | HomeLine::Host(_) => None,
        }
    }
}

impl HomeLine<'_> {
    pub fn key(self) -> HomeKey {
        match self {
            HomeLine::Agent(agent) => HomeKey::Agent(agent.id.clone()),
            HomeLine::Run(run) => HomeKey::Run(run.id.clone()),
            HomeLine::Starting(start) => HomeKey::Starting(start.preview),
            HomeLine::Contract(parley, _) | HomeLine::Parley(parley) => {
                HomeKey::Parley(parley.slug.clone())
            }
            HomeLine::Todo(todo) => HomeKey::Todo(todo.id),
            HomeLine::Store(line) => line.key(),
            HomeLine::Rule(rule) => HomeKey::Rule(rule.id),
            HomeLine::Host(line) => line.key(),
        }
    }

    pub fn mark(self) -> Mark {
        match self {
            HomeLine::Agent(agent) => agent.state.mark(),
            HomeLine::Run(run) => run.status.mark(),
            HomeLine::Starting(_) => Mark::Open,
            HomeLine::Contract(..) => Mark::EndedWell,
            HomeLine::Parley(_) => Mark::NeedsYou,
            HomeLine::Todo(todo) => todo.mark(),
            HomeLine::Store(line) => line.mark(),
            HomeLine::Rule(_) => Mark::NeedsYou,
            HomeLine::Host(line) => line.mark(),
        }
    }

    /// What runs it: the workflow of a run, the role of an agent, `parley` for a parley, `todo`, `held`, `draft`,
    /// `sent`, `rule` or `host`.
    pub fn what(&self) -> &str {
        match self {
            HomeLine::Agent(agent) => agent.role.name(),
            HomeLine::Run(run) => &run.workflow,
            HomeLine::Starting(start) => &start.workflow,
            HomeLine::Contract(..) | HomeLine::Parley(_) => Role::Parley.name(),
            HomeLine::Todo(_) => "todo",
            HomeLine::Store(line) => line.what(),
            HomeLine::Rule(_) => "rule",
            HomeLine::Host(line) => line.what(),
        }
    }

    /// Its work item: the title of a parley, the text of a todo, the command of a held action, the persons and the
    /// topic of a wait, the name and the value of a rule, or the degraded state of the host.
    pub fn title(&self) -> Cow<'_, str> {
        match self {
            HomeLine::Agent(agent) => Cow::Borrowed(&agent.title),
            HomeLine::Run(run) => Cow::Borrowed(&run.title),
            HomeLine::Starting(start) => Cow::Borrowed(&start.title),
            HomeLine::Contract(parley, _) | HomeLine::Parley(parley) => {
                Cow::Borrowed(&parley.title)
            }
            HomeLine::Todo(todo) => Cow::Borrowed(&todo.text),
            HomeLine::Store(line) => line.title(),
            HomeLine::Rule(rule) => Cow::Owned(format!("{} · {}", rule.name, rule.value)),
            HomeLine::Host(line) => Cow::Owned(line.title()),
        }
    }

    /// Since when it is, in epoch milliseconds: the start of a run, the time of a held action, of the message of a
    /// draft or a sent message, of the last change of a rule, and the start of the work item of khan. A run that
    /// starts, a run with no start, a parley, a todo, a line of the host, a parley and a khan with no start have no
    /// time.
    pub fn since(&self) -> Option<u64> {
        match self {
            HomeLine::Run(run) => run.started,
            HomeLine::Agent(agent) => agent.since,
            HomeLine::Store(line) => line.since(),
            HomeLine::Rule(rule) => Some(rule.at),
            HomeLine::Starting(_)
            | HomeLine::Contract(..)
            | HomeLine::Parley(_)
            | HomeLine::Todo(_)
            | HomeLine::Host(_) => None,
        }
    }
}

impl Model {
    /// The degraded states of the host: no host, the error that ended the watch of the tree, or its protocol number
    /// while the tree is watched with a number other than Orda's, then the error that ended the watch of the store,
    /// then the error of the last Git step of the folder of the project.
    fn host_lines(&self) -> impl Iterator<Item = HostLine<'_>> {
        let tree = match &self.host {
            Link::Absent => Some(HostLine::Absent),
            Link::Error(error) => Some(HostLine::Tree(error)),
            Link::Watched(watch) => (watch.version != VERSION).then_some(HostLine::Protocol {
                host: watch.version,
            }),
        };

        tree.into_iter()
            .chain(self.store.error().map(HostLine::Store))
            .chain(self.vault_git.as_deref().map(HostLine::Git))
    }

    /// Takes the end of a Git step of the folder of `project`: its error gives the line of home, and none clears it.
    /// Gives whether the line of the selected project changed, so that a Git step that succeeds again ends no wait.
    pub fn vault_git(&mut self, project: &str, error: Option<String>) -> bool {
        if project != self.project().name || self.vault_git == error {
            return false;
        }
        self.vault_git = error;

        true
    }

    /// The lines of home: the degraded states of the host, the held actions, the open rules, the contracts with their
    /// places, then the drafts, the agents, the open parleys that no kurultai asks, the runs, the sent messages and the
    /// todos, those that need you first, each in their order.
    pub fn home(&self) -> Vec<HomeLine<'_>> {
        let mut rest: Vec<HomeLine> = self
            .waits(MessageState::Draft)
            .map(StoreLine::Draft)
            .map(HomeLine::Store)
            .chain(self.agents().iter().map(HomeLine::Agent))
            .chain(self.unasked().into_iter().map(HomeLine::Parley))
            .chain(self.starts.iter().map(HomeLine::Starting))
            .chain(self.runs().iter().map(HomeLine::Run))
            .chain(
                self.waits(MessageState::Sent)
                    .map(StoreLine::Sent)
                    .map(HomeLine::Store),
            )
            .chain(sort(self.todos()).into_iter().map(HomeLine::Todo))
            .collect();
        rest.sort_by_key(|line| line.mark() != Mark::NeedsYou);

        self.host_lines()
            .map(HomeLine::Host)
            .chain(self.held_lines().map(HomeLine::Store))
            .chain(self.open_rules().map(HomeLine::Rule))
            .chain(
                self.contracts()
                    .into_iter()
                    .map(|(parley, place)| HomeLine::Contract(parley, place)),
            )
            .chain(rest)
            .collect()
    }
}
