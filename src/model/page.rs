//! The views of the store: the page of the project, with its held actions and waits, then the rules that changed last,
//! and the lists of its rules, terms, threads and parts, each with a cursor that it keeps by ID; and the thread view and
//! the view of a source above it.

use std::cmp::Reverse;

use super::map::Move;
use super::store::StoreLine;
use super::thread::{SourceView, ThreadAbove, ThreadView};
use super::{HomeKey, Model, Open, View, step};
use crate::project::{Part, ProjectThread, Rule, RuleKind, RuleStatus, Term};

/// The most rules that the page shows.
const RULES: usize = 5;

/// A list of the store that a key of the page opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    Rules,
    Terms,
    Threads,
    Parts,
}

/// An open list of the page, with the ID of the object of its cursor, until it moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    pub kind: ListKind,
    cursor: Option<u64>,
}

/// What a line of the page is about, which its cursor keeps across the events of the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageKey {
    Store(HomeKey),
    Rule(u64),
}

/// The page: the line of its cursor, until it moves, and the list that is open on it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    cursor: Option<PageKey>,
    list: Option<List>,
}

impl Page {
    /// The list that is open on the page.
    pub fn list(&self) -> Option<&List> {
        self.list.as_ref()
    }
}

/// A view of the store: the page, a thread, or the source of a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreView {
    Page(Page),
    Thread(ThreadView),
    Source(SourceView),
}

impl StoreView {
    /// The page, when the view is the page.
    pub fn page(&self) -> Option<&Page> {
        match self {
            StoreView::Page(page) => Some(page),
            StoreView::Thread(_) | StoreView::Source(_) => None,
        }
    }

    /// The error of the read of a thread or of the search of a source.
    pub fn error(&self) -> Option<&str> {
        match self {
            StoreView::Page(_) => None,
            StoreView::Thread(view) => view.read.error(),
            StoreView::Source(view) => view.read.error(),
        }
    }
}

/// A line of the page: a held action or a wait, as on home, or a rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageLine<'a> {
    Store(StoreLine<'a>),
    Rule(&'a Rule),
}

impl PageLine<'_> {
    pub fn key(self) -> PageKey {
        match self {
            PageLine::Store(line) => PageKey::Store(line.key()),
            PageLine::Rule(rule) => PageKey::Rule(rule.id),
        }
    }
}

/// A line of a list of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListLine<'a> {
    Rule(&'a Rule),
    Term(&'a Term),
    Thread(&'a ProjectThread),
    Part(&'a Part),
}

impl ListLine<'_> {
    /// The ID of its object, which the cursor of the list keeps.
    pub fn id(self) -> u64 {
        match self {
            ListLine::Rule(rule) => rule.id,
            ListLine::Term(term) => term.id,
            ListLine::Thread(thread) => thread.thread.id,
            ListLine::Part(part) => part.id,
        }
    }
}

/// The group of `rule` in the list of the rules: the decided conduct rules, the decided domain rules, then the open
/// rules. A retired rule has no group.
fn group(rule: &Rule) -> Option<u8> {
    match (rule.status, rule.kind) {
        (RuleStatus::Decided, RuleKind::Conduct) => Some(0),
        (RuleStatus::Decided, RuleKind::Domain) => Some(1),
        (RuleStatus::Open, _) => Some(2),
        (RuleStatus::Retired, _) => None,
    }
}

impl Model {
    /// Opens the page from home, on its first line. It does nothing in another view.
    pub fn open_page(&mut self) {
        if self.view == View::Home {
            self.view = View::Store(Box::new(StoreView::Page(Page::default())));
        }
    }

    /// Opens the list `kind` on the page. It does nothing while a list is open, and in another view.
    pub fn open_list(&mut self, kind: ListKind) {
        if let View::Store(view) = &mut self.view
            && let StoreView::Page(page) = view.as_mut()
            && page.list.is_none()
        {
            page.list = Some(List { kind, cursor: None });
        }
    }

    /// The lines of the page: the held actions, the drafts and the sent messages, then up to 5 rules that are not
    /// retired, the latest change first, and the higher ID first for the same time.
    pub fn page(&self) -> Vec<PageLine<'_>> {
        let mut rules: Vec<&Rule> = self
            .watched_store()
            .map(|store| {
                store
                    .rules
                    .iter()
                    .filter(|rule| rule.status != RuleStatus::Retired)
                    .collect()
            })
            .unwrap_or_default();
        rules.sort_by_key(|rule| Reverse((rule.at, rule.id)));

        self.store_lines()
            .map(PageLine::Store)
            .chain(rules.into_iter().take(RULES).map(PageLine::Rule))
            .collect()
    }

    /// The index of the cursor of `page` in `page()`: the line of its key, else the first line.
    pub fn page_cursor(&self, page: &Page) -> usize {
        let lines = self.page();

        page.cursor
            .as_ref()
            .and_then(|key| lines.iter().position(|line| line.key() == *key))
            .unwrap_or(0)
    }

    /// The line of the cursor of `page`, while no list is open.
    pub(super) fn page_line(&self, page: &Page) -> Option<PageLine<'_>> {
        if page.list.is_some() {
            return None;
        }

        self.page().get(self.page_cursor(page)).copied()
    }

    /// The lines of the list `kind`: the rules in their groups, each in ID order, the terms and the parts in ID order,
    /// and the threads with the newest last message first, then those with no message in ID order.
    pub fn list(&self, kind: ListKind) -> Vec<ListLine<'_>> {
        let Some(store) = self.watched_store() else {
            return Vec::new();
        };

        match kind {
            ListKind::Rules => {
                let mut rules: Vec<(u8, &Rule)> = store
                    .rules
                    .iter()
                    .filter_map(|rule| group(rule).map(|group| (group, rule)))
                    .collect();
                rules.sort_by_key(|(group, rule)| (*group, rule.id));
                rules
                    .into_iter()
                    .map(|(_, rule)| ListLine::Rule(rule))
                    .collect()
            }
            ListKind::Terms => store.terms.iter().map(ListLine::Term).collect(),
            ListKind::Threads => self.threads().into_iter().map(ListLine::Thread).collect(),
            ListKind::Parts => store.parts.iter().map(ListLine::Part).collect(),
        }
    }

    /// The threads of the store: the newest last message first, then those with no message in ID order.
    pub(super) fn threads(&self) -> Vec<&ProjectThread> {
        let mut threads: Vec<&ProjectThread> = self
            .watched_store()
            .map(|store| store.threads.iter().collect())
            .unwrap_or_default();

        threads.sort_by_key(|thread| (Reverse(thread.thread.last), thread.thread.id));
        threads
    }

    /// The index of the cursor of `list` in its lines: the line of its ID, else the first line.
    pub fn list_cursor(&self, list: &List) -> usize {
        list.cursor
            .and_then(|id| self.list(list.kind).iter().position(|line| line.id() == id))
            .unwrap_or(0)
    }

    /// Moves the cursor of the open list, else of the page, to the line above or below, if there is one.
    pub(super) fn move_page(&mut self, to: Move) {
        let Some(page) = self.store_view().and_then(StoreView::page) else {
            return;
        };
        let mut page = page.clone();

        match &mut page.list {
            Some(list) => {
                let lines = self.list(list.kind);
                if let Some(line) = step(self.list_cursor(list), to).and_then(|at| lines.get(at)) {
                    list.cursor = Some(line.id());
                }
            }
            None => {
                let lines = self.page();
                if let Some(line) = step(self.page_cursor(&page), to).and_then(|at| lines.get(at)) {
                    page.cursor = Some(line.key());
                }
            }
        }

        self.view = View::Store(Box::new(StoreView::Page(page)));
    }

    /// `enter` on the page: a draft, a sent message or a thread of the list opens the thread view, and a rule opens the
    /// view of its source. It gives what to read for it, and nothing on a held action, a term and a part.
    pub(super) fn open_on_page(&mut self) -> Option<Open> {
        let page = self.store_view().and_then(StoreView::page)?;
        let above = page.clone();

        let (thread, title) = match &page.list {
            Some(list) => match *self.list(list.kind).get(self.list_cursor(list))? {
                ListLine::Rule(rule) => {
                    let rule = rule.clone();
                    return Some(self.open_source(above, rule));
                }
                ListLine::Thread(thread) => (thread.thread.id, self.thread_title(&thread.thread)),
                ListLine::Term(_) | ListLine::Part(_) => return None,
            },
            None => match self.page_line(page)? {
                PageLine::Rule(rule) => {
                    let rule = rule.clone();
                    return Some(self.open_source(above, rule));
                }
                PageLine::Store(StoreLine::Draft(wait) | StoreLine::Sent(wait)) => {
                    (wait.thread.id, wait.title())
                }
                PageLine::Store(StoreLine::Held(..)) => return None,
            },
        };

        Some(self.open_thread(ThreadAbove::Page(above), thread, title))
    }

    /// The view of the store that shows.
    fn store_view(&self) -> Option<&StoreView> {
        match &self.view {
            View::Store(view) => Some(view),
            _ => None,
        }
    }

    /// `esc` in a view of the store: on the page, it closes the open list, else goes back to home. From a thread, it
    /// goes back to the view that opened it, and from a source to its page.
    pub(super) fn back_store(&mut self) {
        let View::Store(view) = &mut self.view else {
            return;
        };
        let page = match view.as_mut() {
            StoreView::Page(page) => {
                if page.list.take().is_some() {
                    return;
                }
                None
            }
            StoreView::Thread(view) => match &mut view.above {
                ThreadAbove::Home => None,
                ThreadAbove::Page(page) => Some(std::mem::take(page)),
            },
            StoreView::Source(view) => Some(std::mem::take(&mut view.page)),
        };

        self.view = page.map_or(View::Home, |page| {
            View::Store(Box::new(StoreView::Page(page)))
        });
    }
}
