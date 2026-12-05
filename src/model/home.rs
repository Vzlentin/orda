//! The lines of home, their order, with each Pi session and the agents under it as one block, since when each is, and the new lines that need you, with the line of the start of the host, and the folder of
//! the line with no host that `c` creates a host for.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::mem;
use std::path::{Path, PathBuf};

use super::contract::Parley;
use super::lone::{ASK, LoneAsk};
use super::map::Move;
use super::runs::RunStart;
use super::store::{StoreLine, Wait};
use super::wiki::structure::Break;
use super::{Agent, AgentState, Mark, Model, Role, Run, Session, State, View};
use crate::host::{CALLER, Unserved, VERSION};
use crate::hosts::MAIN;
use crate::project::{MessageState, Rule, StoreItem};
use crate::watch::Link;

/// A line of home: a degraded state of the host, an agent, a Pi session, a run, a run that `R` starts, an open parley that no envoy
/// asks, an open ask with no parley, a wait of the store, an open rule of the store, or the notes that
/// break the structure of the vault. A work item is a line of the list of the new screen, not of home.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeLine<'a> {
    Rule(&'a Rule),
    Agent(&'a Agent),
    Session(&'a Session),
    Run(&'a Run),
    Starting(&'a RunStart),
    Parley(&'a Parley),
    Ask(&'a LoneAsk),
    Item(&'a StoreItem),
    Store(StoreLine<'a>),
    Host(HostLine<'a>),
    Vault(&'a [Break]),
}

/// The vault of the selected project as home sees it: the error of the last Git step of the folder of the project,
/// until a Git step succeeds, and the notes that break the structure of the vault and the description of each note,
/// from its last check, and whether a check of the project came.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vault {
    git: Option<String>,
    checked: bool,
    breaks: Vec<Break>,
    descriptions: BTreeMap<String, String>,
}

impl Vault {
    /// The description of the note `note`, from the last check.
    pub(super) fn description(&self, note: &str) -> Option<&str> {
        self.descriptions.get(note).map(String::as_str)
    }
}

/// A line of home for a degraded state of the host: the start of the host, which is at work, or a state that needs
/// you.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostLine<'a> {
    /// Orda fell back to `main` for the current directory, which no other host has, and `c` creates its host.
    Unhosted(&'a Path),
    /// No host listens, or the connection of the tree watch ended, and the watch starts the host.
    Starting,
    /// No host listens, and the last start of the host failed with this error.
    Unstarted(&'a str),
    /// The error that ended the watch of the tree.
    Tree(&'a str),
    /// The host speaks a protocol number other than the number of Orda.
    Protocol { host: u64 },
    /// The error that ended the watch of the store.
    Store(&'a str),
    /// The host does not serve the store: it has no projects entry, or one of another protocol number.
    Unserved(Unserved),
    /// The error of the last Git step of the folder of the project.
    Git(&'a str),
}

impl HostLine<'_> {
    pub fn key(self) -> HomeKey {
        match self {
            HostLine::Unhosted(_) => HomeKey::Unhosted,
            HostLine::Starting => HomeKey::HostStart,
            HostLine::Unstarted(_) => HomeKey::HostFailed,
            HostLine::Tree(_) => HomeKey::TreeWatch,
            HostLine::Protocol { .. } => HomeKey::Protocol,
            HostLine::Store(_) => HomeKey::StoreWatch,
            HostLine::Unserved(Unserved::Unloaded) => HomeKey::NoProjects,
            HostLine::Unserved(Unserved::Projects(_)) => HomeKey::ProjectsProtocol,
            HostLine::Git(_) => HomeKey::VaultGit,
        }
    }

    pub fn mark(self) -> Mark {
        match self {
            HostLine::Starting => Mark::AtWork,
            HostLine::Unhosted(_)
            | HostLine::Unstarted(_)
            | HostLine::Tree(_)
            | HostLine::Protocol { .. }
            | HostLine::Store(_)
            | HostLine::Unserved(_)
            | HostLine::Git(_) => Mark::NeedsYou,
        }
    }

    pub fn what(self) -> &'static str {
        "host"
    }

    /// The folder with no host, the start of the host, the error of a start, of a watch or of Git, the protocol numbers of Orda and of the
    /// host, or why the host does not serve the store.
    pub fn title(self) -> String {
        match self {
            HostLine::Unhosted(_) => "no host for this folder".to_owned(),
            HostLine::Starting => "starting host…".to_owned(),
            HostLine::Unstarted(error) => format!("host did not start: {error}"),
            HostLine::Tree(error) => format!("tree watch: {error}"),
            HostLine::Protocol { host } => format!("protocol: Orda {VERSION}, host {host}"),
            HostLine::Store(error) => format!("store watch: {error}"),
            HostLine::Unserved(unserved) => unserved.to_string(),
            HostLine::Git(error) => format!("vault git: {error}"),
        }
    }
}

/// What a line of home is about, which the cursor of home keeps across reads: the node ID of an agent or of a Pi
/// session, the run ID of a run, the map before the run of a start, the slug of a parley, the ID of an ask, of a work item, of the message of a
/// wait, or of an open rule, the folder with no host, the degraded state of the host or of the Git repository of the project
/// folder, or the notes that break the structure of the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeKey {
    Agent(String),
    Session(String),
    Run(String),
    Starting(u64),
    Parley(String),
    Ask(u64),
    Item(u64),
    Message(u64),
    Rule(u64),
    Unhosted,
    HostStart,
    HostFailed,
    TreeWatch,
    Protocol,
    StoreWatch,
    NoProjects,
    ProjectsProtocol,
    VaultGit,
    Vault,
}

/// What `enter` opens on a line of home.
#[derive(Clone, Copy, Debug)]
pub enum Opens<'a> {
    Run(&'a Run),
    Agent(&'a Agent),
    /// An open parley that no envoy asks, which an envoy takes.
    Parley(&'a Parley),
    /// An open ask with no parley, which opens its ask view.
    Ask(&'a LoneAsk),
    /// A draft or a sent message, which opens its thread.
    Wait(Wait<'a>),
    /// An open rule, which opens the rules of the knowledge screen on it.
    Rule(&'a Rule),
    /// The notes that break the structure of the vault, which open their list.
    Vault,
}

/// What `t` answers on a line of home.
#[derive(Clone, Copy, Debug)]
pub enum Answers<'a> {
    /// A waiting run.
    Run(&'a Run),
    /// An idle khan, or an idle agent under a Pi session.
    Agent(&'a Agent),
    /// An envoy, an open parley that no envoy asks, or an open ask with no parley, which `t` opens as `enter` does.
    Open,
}

impl<'a> HomeLine<'a> {
    /// What `enter` opens on it: an agent, a run, a parley, an ask, a draft or a sent message, an open rule, or the list
    /// of the notes that break the structure of the vault.
    pub fn opens(self) -> Option<Opens<'a>> {
        match self {
            HomeLine::Agent(agent) => Some(Opens::Agent(agent)),
            HomeLine::Run(run) => Some(Opens::Run(run)),
            HomeLine::Parley(parley) => Some(Opens::Parley(parley)),
            HomeLine::Ask(ask) => Some(Opens::Ask(ask)),
            HomeLine::Store(StoreLine::Draft(wait) | StoreLine::Sent(wait)) => {
                Some(Opens::Wait(wait))
            }
            HomeLine::Rule(rule) => Some(Opens::Rule(rule)),
            HomeLine::Vault(_) => Some(Opens::Vault),
            HomeLine::Session(_)
            | HomeLine::Starting(_)
            | HomeLine::Item(_)
            | HomeLine::Host(_) => None,
        }
    }

    /// What `t` answers on it: a waiting run, an idle khan or agent under a Pi session, an envoy, an open parley that no envoy asks, or an open
    /// ask with no parley.
    pub fn answers(self) -> Option<Answers<'a>> {
        match self {
            HomeLine::Run(run) if run.status.state == State::Waiting => Some(Answers::Run(run)),
            HomeLine::Agent(agent) if agent.role == Role::Parley => Some(Answers::Open),
            HomeLine::Agent(agent) if agent.state == AgentState::Idle => {
                Some(Answers::Agent(agent))
            }
            HomeLine::Parley(_) | HomeLine::Ask(_) => Some(Answers::Open),
            HomeLine::Run(_)
            | HomeLine::Agent(_)
            | HomeLine::Session(_)
            | HomeLine::Starting(_)
            | HomeLine::Item(_)
            | HomeLine::Store(_)
            | HomeLine::Rule(_)
            | HomeLine::Host(_)
            | HomeLine::Vault(_) => None,
        }
    }
}

impl HomeLine<'_> {
    /// Whether the cursor can be on it: a line of the host cannot, as no key acts on it, but the folder with no host,
    /// where `c` creates its host.
    pub fn selectable(self) -> bool {
        !matches!(self, HomeLine::Host(line) if !matches!(line, HostLine::Unhosted(_)))
    }

    pub fn key(self) -> HomeKey {
        match self {
            HomeLine::Agent(agent) => HomeKey::Agent(agent.id.clone()),
            HomeLine::Session(session) => HomeKey::Session(session.id.clone()),
            HomeLine::Run(run) => HomeKey::Run(run.id.clone()),
            HomeLine::Starting(start) => HomeKey::Starting(start.preview),
            HomeLine::Parley(parley) => HomeKey::Parley(parley.slug.clone()),
            HomeLine::Ask(ask) => HomeKey::Ask(ask.id),
            HomeLine::Item(item) => HomeKey::Item(item.id),
            HomeLine::Store(line) => line.key(),
            HomeLine::Rule(rule) => HomeKey::Rule(rule.id),
            HomeLine::Host(line) => line.key(),
            HomeLine::Vault(_) => HomeKey::Vault,
        }
    }

    pub fn mark(self) -> Mark {
        match self {
            HomeLine::Agent(agent) => agent.state.mark(),
            HomeLine::Session(session) if session.busy => Mark::AtWork,
            HomeLine::Session(_) => Mark::Open,
            HomeLine::Run(run) => run.status.mark(),
            HomeLine::Starting(_) => Mark::Open,
            HomeLine::Parley(_) | HomeLine::Ask(_) => Mark::NeedsYou,
            HomeLine::Item(item) if item.needs_you => Mark::NeedsYou,
            HomeLine::Item(_) => Mark::Open,
            HomeLine::Store(line) => line.mark(),
            HomeLine::Rule(_) | HomeLine::Vault(_) => Mark::NeedsYou,
            HomeLine::Host(line) => line.mark(),
        }
    }

    /// What runs it: the workflow of a run, the role of an agent, `session` for a Pi session, `parley` for a parley, `ask`, `item`, `draft`,
    /// `sent`, `rule`, `host` or `vault`.
    pub fn what(&self) -> &str {
        match self {
            HomeLine::Agent(agent) => agent.role.name(),
            HomeLine::Session(_) => SESSION,
            HomeLine::Run(run) => &run.workflow,
            HomeLine::Starting(start) => &start.workflow,
            HomeLine::Parley(_) => Role::Parley.name(),
            HomeLine::Ask(_) => ASK,
            HomeLine::Item(_) => "item",
            HomeLine::Store(line) => line.what(),
            HomeLine::Rule(_) => "rule",
            HomeLine::Host(line) => line.what(),
            HomeLine::Vault(_) => "vault",
        }
    }

    /// Its work item: the title of an agent, indented 2 spaces for each level below its Pi session, the name or the
    /// folder of a Pi session, the title of a parley, the first line of the title of an ask, the ID and the title of a work
    /// item, the persons and the topic of a wait, the name and the value of a rule, the
    /// degraded state of the host, or the count and the names of the notes that break the structure of the vault.
    pub fn title(&self) -> Cow<'_, str> {
        match self {
            HomeLine::Agent(agent) => match agent.role {
                Role::Agent { depth } => {
                    Cow::Owned(format!("{}{}", "  ".repeat(depth), agent.title))
                }
                Role::Khan | Role::Parley => Cow::Borrowed(&agent.title),
            },
            HomeLine::Session(session) => Cow::Borrowed(&session.title),
            HomeLine::Run(run) => Cow::Borrowed(&run.title),
            HomeLine::Starting(start) => Cow::Borrowed(&start.title),
            HomeLine::Parley(parley) => Cow::Borrowed(&parley.title),
            HomeLine::Ask(ask) => Cow::Borrowed(ask.ask.line()),
            HomeLine::Item(item) => Cow::Owned(format!("{} · {}", item.id, item.title)),
            HomeLine::Store(line) => line.title(),
            HomeLine::Rule(rule) => Cow::Owned(format!("{} · {}", rule.name, rule.value)),
            HomeLine::Host(line) => Cow::Owned(line.title()),
            HomeLine::Vault(breaks) => Cow::Owned(vault_title(breaks)),
        }
    }

    /// Since when it is, in epoch milliseconds: the start of a run, the time of an ask, of the
    /// message of a draft or a sent message, of the last change of a rule, and the start of the work item of khan. A
    /// run that starts, a run with no start, a parley, a work item, a Pi session, a line of the host or of the vault, a
    /// parley and an agent with no start have no time.
    pub fn since(&self) -> Option<u64> {
        match self {
            HomeLine::Run(run) => run.started,
            HomeLine::Agent(agent) => agent.since,
            HomeLine::Store(line) => line.since(),
            HomeLine::Rule(rule) => Some(rule.at),
            HomeLine::Ask(ask) => Some(ask.at),
            HomeLine::Session(_)
            | HomeLine::Starting(_)
            | HomeLine::Parley(_)
            | HomeLine::Item(_)
            | HomeLine::Host(_)
            | HomeLine::Vault(_) => None,
        }
    }
}

/// What runs the line of a Pi session.
const SESSION: &str = "session";

/// The title of the line of the notes `breaks`: `1 note breaks the structure: <name>`, or `<n> notes break the
/// structure: ` and their names joined with `, `.
fn vault_title(breaks: &[Break]) -> String {
    let names: Vec<&str> = breaks.iter().map(|note| note.note.as_str()).collect();
    let count = match breaks.len() {
        1 => "1 note breaks".to_owned(),
        count => format!("{count} notes break"),
    };

    format!("{count} the structure: {}", names.join(", "))
}

impl Model {
    /// The line of the start of the host while the watch of the tree starts it or after a start that failed, or none
    /// when the tree is watched or its watch ended.
    pub fn host_start(&self) -> Option<HostLine<'_>> {
        match &self.host {
            Link::Absent => Some(HostLine::Starting),
            Link::Unstarted(error) => Some(HostLine::Unstarted(error)),
            Link::Watched(_) | Link::Error(_) => None,
        }
    }

    /// The degraded states of the host: the current directory with no host while `main` is selected, its start, the error of its last start, the error that ended the watch of the
    /// tree, or its protocol number while the tree is watched with a number other than Orda's, then the error that ended
    /// the watch of the store or why the host does not serve it, then the error of the last Git step of the folder of
    /// the project.
    fn host_lines(&self) -> impl Iterator<Item = HostLine<'_>> {
        let tree = match &self.host {
            Link::Absent | Link::Unstarted(_) => self.host_start(),
            Link::Error(error) => Some(HostLine::Tree(error)),
            Link::Watched(watch) => (watch.version != VERSION).then_some(HostLine::Protocol {
                host: watch.version,
            }),
        };

        self.unhosted
            .as_deref()
            .filter(|_| self.selected_host().name == MAIN)
            .map(HostLine::Unhosted)
            .into_iter()
            .chain(tree)
            .chain(self.store.error().map(HostLine::Store))
            .chain(self.unserved().map(HostLine::Unserved))
            .chain(self.vault.git.as_deref().map(HostLine::Git))
    }

    /// `c` on the line of home of the current directory with no host: the directory to create the host of. None
    /// elsewhere.
    pub fn create_host(&self) -> Option<PathBuf> {
        if !matches!(self.view, View::Home) {
            return None;
        }

        match self.home().get(self.home_cursor()) {
            Some(HomeLine::Host(HostLine::Unhosted(dir))) => Some(dir.to_path_buf()),
            _ => None,
        }
    }

    /// Takes the end of a Git step of the folder of `project`: its error gives the line of home, and none clears it.
    /// Gives whether the line of the selected project changed, so that a Git step that succeeds again ends no wait.
    pub fn vault_git(&mut self, project: &str, error: Option<String>) -> bool {
        if project != self.selected_host().name || self.vault.git == error {
            return false;
        }
        self.vault.git = error;

        true
    }

    /// Takes the notes that break the structure of the vault of `project` and the description of each note, by its
    /// name, from a check, with the cursor of home on its line. Gives whether they changed for the selected project.
    pub fn checked(
        &mut self,
        project: &str,
        breaks: Vec<Break>,
        descriptions: BTreeMap<String, String>,
    ) -> bool {
        if project != self.selected_host().name {
            return false;
        }
        let delivered = mem::replace(&mut self.vault.checked, true);
        if self.vault.breaks == breaks && self.vault.descriptions == descriptions {
            return false;
        }

        self.change_home(delivered, |model| {
            model.vault.breaks = breaks;
            model.vault.descriptions = descriptions;
        });

        true
    }

    /// The notes that break the structure of the vault of the selected project, from its last check.
    pub fn breaks(&self) -> &[Break] {
        &self.vault.breaks
    }

    /// Whether `agent` is an idle khan that asks an open ask with no parley: it only waits for that answer, and the line
    /// of the ask stands for it.
    fn waits_on_its_ask(&self, agent: &Agent) -> bool {
        agent.role == Role::Khan
            && agent.state == AgentState::Idle
            && self
                .asks()
                .iter()
                .any(|ask| ask.khan.as_deref() == Some(agent.id.as_str()))
    }

    /// The lines of home: the degraded states of the host, the open rules, the line of the notes that
    /// break the structure of the vault when one does, then the drafts, the agents but an idle khan that asks an open
    /// ask, the block of each Pi session, the open parleys that no envoy asks, the open asks with no parley, the runs but
    /// those of another version of workflows, and the sent messages but those that Orda logged; then the lines of this
    /// rest that need you go first, each in their order. A block needs you when one of its lines does, and moves as one.
    pub fn home(&self) -> Vec<HomeLine<'_>> {
        let agents = self
            .agents()
            .iter()
            .filter(|agent| !self.waits_on_its_ask(agent))
            .map(HomeLine::Agent);
        let blocks = self.sessions().iter().map(|session| {
            std::iter::once(HomeLine::Session(session))
                .chain(session.agents.iter().map(HomeLine::Agent))
                .collect()
        });
        let mut groups: Vec<Vec<HomeLine>> = self
            .waits(MessageState::Draft)
            .map(StoreLine::Draft)
            .map(HomeLine::Store)
            .chain(agents)
            .map(|line| vec![line])
            .chain(blocks)
            .chain(
                self.unasked()
                    .into_iter()
                    .map(HomeLine::Parley)
                    .chain(self.asks().iter().map(HomeLine::Ask))
                    .chain(self.starts.iter().map(HomeLine::Starting))
                    .chain(
                        self.runs()
                            .iter()
                            .filter(|run| !run.status.other_version())
                            .map(HomeLine::Run),
                    )
                    .chain(
                        self.waits(MessageState::Sent)
                            .filter(|wait| wait.message.by != CALLER)
                            .map(StoreLine::Sent)
                            .map(HomeLine::Store),
                    )
                    .map(|line| vec![line]),
            )
            .collect();
        groups.sort_by_key(|group| !group.iter().any(|line| line.mark() == Mark::NeedsYou));

        self.host_lines()
            .map(HomeLine::Host)
            .chain(self.open_rules().map(HomeLine::Rule))
            .chain((!self.vault.breaks.is_empty()).then_some(HomeLine::Vault(&self.vault.breaks)))
            .chain(groups.into_iter().flatten())
            .collect()
    }

    /// The index of the cursor of home in `home()`: the line of its key, else the first line that can be selected, else
    /// 0.
    pub fn home_cursor(&self) -> usize {
        let lines = self.home();

        self.cursor
            .as_ref()
            .and_then(|key| lines.iter().position(|line| line.key() == *key))
            .or_else(|| lines.iter().position(|line| line.selectable()))
            .unwrap_or(0)
    }

    /// The key of the line that the cursor of home goes to with `to`: the first line that can be selected after the
    /// cursor with `↓`, the last one before it with `↑`, and none with `←` and `→` or when no such line is.
    pub(super) fn home_step(&self, to: Move) -> Option<HomeKey> {
        let lines = self.home();
        let cursor = self.home_cursor();
        let line = match to {
            Move::Down => lines.iter().skip(cursor + 1).find(|line| line.selectable()),
            Move::Up => lines[..cursor].iter().rev().find(|line| line.selectable()),
            Move::Left | Move::Right => None,
        };

        line.map(|line| line.key())
    }

    /// Keeps the cursor of home on the line that it is on, before a change of the lines of home: with no line of its own,
    /// at the start or after its line went, the cursor is on the first line that can be selected, and it takes that line
    /// as its own when home has no line of the host. So a new line above it does not move it. While a line of the host
    /// shows, a cursor with no line of its own takes none, and stays on the first line that can be selected.
    pub(super) fn keep_cursor(&mut self) {
        let lines = self.home();
        let kept = self
            .cursor
            .as_ref()
            .is_some_and(|key| lines.iter().any(|line| line.key() == *key));

        if !kept {
            self.cursor = if lines.iter().all(|line| line.selectable()) {
                lines.first().map(|line| line.key())
            } else {
                None
            };
        }
    }

    /// Changes a source of the lines of home with `change`, with the cursor of home on its line, and gives the result of
    /// `change`. The lines that need you that come onto home by the change join the new lines, while the cursor of home
    /// has a line of its own and when the source `delivered` before: the lines of its first delivery are not new. The new
    /// lines then keep only the lines of home but the line of the cursor.
    pub(super) fn change_home<R>(
        &mut self,
        delivered: bool,
        change: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let before: Option<Vec<HomeKey>> =
            delivered.then(|| self.home().into_iter().map(HomeLine::key).collect());
        self.keep_cursor();
        let result = change(self);

        let lines: Vec<(HomeKey, bool)> = self
            .home()
            .into_iter()
            .map(|line| {
                (
                    line.key(),
                    line.selectable() && line.mark() == Mark::NeedsYou,
                )
            })
            .collect();
        let own = self
            .cursor
            .as_ref()
            .is_some_and(|cursor| lines.iter().any(|(key, _)| key == cursor));

        if let Some(before) = before
            && own
        {
            for (key, needs) in &lines {
                if *needs
                    && !before.contains(key)
                    && self.cursor.as_ref() != Some(key)
                    && !self.fresh.contains(key)
                {
                    self.fresh.push(key.clone());
                }
            }
        }

        let at = lines.get(self.home_cursor()).map(|(key, _)| key.clone());
        self.fresh.retain(|fresh| {
            Some(fresh) != at.as_ref() && lines.iter().any(|(key, _)| key == fresh)
        });

        result
    }

    /// The new lines of home that need you and that the cursor has not reached, above and below the cursor.
    pub fn news(&self) -> News {
        let lines = self.home();
        let cursor = self.home_cursor();
        let at: Vec<usize> = self
            .fresh
            .iter()
            .filter_map(|fresh| lines.iter().position(|line| line.key() == *fresh))
            .collect();

        News {
            above: at.iter().filter(|index| **index < cursor).count(),
            below: at.iter().filter(|index| **index >= cursor).count(),
        }
    }
}

/// The counts of the new lines of home that need you, above and below the cursor of home.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct News {
    pub above: usize,
    pub below: usize,
}

impl News {
    /// The count of the new lines, above and below the cursor.
    pub fn total(self) -> usize {
        self.above + self.below
    }

    /// Where the new lines are: `↑` above the cursor, `↓` below it, `↑↓` above and below it. With no new line, `↑`.
    pub fn arrow(self) -> &'static str {
        match (self.above > 0, self.below > 0) {
            (true, true) => "↑↓",
            (false, true) => "↓",
            (true, false) | (false, false) => "↑",
        }
    }
}
