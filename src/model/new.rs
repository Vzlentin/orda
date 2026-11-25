//! The new screen: a work item, typed or picked from the open work items of the store that are not building, and the
//! agent that starts on it. Also the start of an envoy that takes an open parley of home, and the end of a start,
//! which opens the parley view of an envoy.

use super::agent::Note;
use super::contract::Parley;
use super::map::Move;
use super::preview::{Script, Work};
use super::{AgentState, Edit, Model, Open, Role, View, step};
use crate::project::{ItemStage, StoreItem, StoreParley};

/// The most characters of a slug.
const SLUG: usize = 40;

/// A section of the new screen, which `tab` moves between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Item,
    With,
}

/// What starts on the work item: an agent, or a workflow, whose map before the run opens, or the empty map of `custom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum With {
    Parley,
    Khan,
    Workflow(String),
    Custom,
}

/// The workflows of `with` that have a row of their own, in order, with what they do. Orda holds these texts, as the
/// screens show them.
const DESCRIBED: [(&str, &str); 3] = [
    ("campaign", "split it into items, and ship each one"),
    ("ship", "one item, onto a new branch"),
    ("thermoloop", "review a change, and fix it in rounds"),
];

impl With {
    pub fn name(&self) -> &str {
        match self {
            With::Parley => Role::Parley.name(),
            With::Khan => Role::Khan.name(),
            With::Workflow(workflow) => workflow,
            With::Custom => "custom",
        }
    }
}

/// A row of `with`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// An agent or a workflow, with what it does.
    One { with: With, about: &'static str },
    /// The other workflows of `outline`, in its order.
    Others(Vec<String>),
    /// A script of `outline` whose meta is bad, with its error. It cannot be selected.
    Bad { workflow: String, error: String },
}

impl Row {
    pub fn contains(&self, with: &With) -> bool {
        match self {
            Row::One { with: one, .. } => one == with,
            Row::Others(names) => matches!(with, With::Workflow(name) if names.contains(name)),
            Row::Bad { .. } => false,
        }
    }

    /// The entry that `↑` and `↓` select in the row. A script with a bad meta has none.
    fn first(&self) -> Option<With> {
        match self {
            Row::One { with, .. } => Some(with.clone()),
            Row::Others(names) => names.first().cloned().map(With::Workflow),
            Row::Bad { .. } => None,
        }
    }
}

/// A work item of the list of the new screen: an open work item of the store, and the open parley or the contract of
/// the store that shapes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item<'a> {
    pub item: &'a StoreItem,
    pub parley: Option<&'a Parley>,
}

impl Item<'_> {
    /// What the selection of the list keeps across the events of the store: the ID of the work item.
    fn key(self) -> u64 {
        self.item.id
    }
}

/// The new screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewView {
    /// The text of the line of a new work item.
    pub text: String,
    pub focus: Section,
    pub with: With,
    /// The scripts of `workflows outline --json` in the directory of the project, in its order.
    scripts: Vec<Script>,
    /// The ID of the selected work item of the list, or none for the typed line.
    item: Option<u64>,
}

impl NewView {
    /// The index of the selected work item in `items`: none for the typed line, while the typed line is not empty, and
    /// while the selected one is gone.
    pub fn cursor(&self, items: &[Item]) -> Option<usize> {
        if !self.text.is_empty() {
            return None;
        }
        let key = self.item?;

        items.iter().position(|item| item.key() == key)
    }

    /// The rows of `with`: `parley`, `khan`, the workflows with a row of their own that `outline` gives with a good
    /// meta, `custom` when it gives one, one row of the other workflows with a good meta, when it has any, then one row
    /// for each script with a bad meta.
    pub fn rows(&self) -> Vec<Row> {
        let workflows: Vec<&str> = self
            .scripts
            .iter()
            .filter(|script| script.outline().is_ok())
            .map(Script::workflow)
            .collect();
        let described = |workflow: &&str| DESCRIBED.iter().any(|(name, _)| name == workflow);
        let others: Vec<String> = workflows
            .iter()
            .filter(|workflow| !described(workflow))
            .map(|workflow| (*workflow).to_owned())
            .collect();
        let bad = self.scripts.iter().filter_map(|script| {
            let error = script.outline().err()?;

            Some(Row::Bad {
                workflow: script.workflow().to_owned(),
                error: error.to_owned(),
            })
        });
        let agents = [
            (With::Parley, "the questions first"),
            (With::Khan, "it picks the workflows, and it lands"),
        ];

        agents
            .into_iter()
            .chain(
                DESCRIBED
                    .iter()
                    .filter(|(name, _)| workflows.contains(name))
                    .map(|(name, about)| (With::Workflow((*name).to_owned()), *about)),
            )
            .chain((!workflows.is_empty()).then_some((With::Custom, "an empty map")))
            .map(|(with, about)| Row::One { with, about })
            .chain((!others.is_empty()).then_some(Row::Others(others)))
            .chain(bad)
            .collect()
    }

    /// `tab`: moves the focus to the other section.
    pub(super) fn switch(&mut self) {
        self.focus = match self.focus {
            Section::Item => Section::With,
            Section::With => Section::Item,
        };
    }

    /// Applies `edit` to the typed line, and selects the typed line.
    pub(super) fn edit(&mut self, edit: Edit) {
        edit.apply(&mut self.text);
        self.item = None;
    }
}

/// What a start spawns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// An envoy on a new parley: the slug of the parley and its question, the title of its view, and the ID of the
    /// work item of the store that it shapes, none for a typed work item, which goes into the store first.
    Parley {
        slug: String,
        question: String,
        title: String,
        item: Option<u64>,
    },
    /// An envoy that takes the open parley `slug` of the store, with the title of its view.
    Take {
        slug: String,
        title: String,
    },
    Khan(Khan),
}

/// The work item of khan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Khan {
    /// A typed work item, which goes into the store first.
    Typed(String),
    /// An open work item of the store, which khan serves.
    Item { id: u64, title: String },
}

/// The child that a start spawned: its handle and its state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Begun {
    pub handle: String,
    pub state: AgentState,
}

/// The slug of `text`: its lowercase words of ASCII letters and digits, joined with `-`, with the whole words that fit
/// in 40 characters. A first word that is longer is cut at 40 characters.
pub fn slug(text: &str) -> String {
    let lower = text.to_lowercase();
    let mut slug = String::new();

    for word in lower
        .split(|char: char| !(char.is_ascii_lowercase() || char.is_ascii_digit()))
        .filter(|word| !word.is_empty())
    {
        if slug.is_empty() {
            slug = word.chars().take(SLUG).collect();
        } else if slug.len() + 1 + word.len() <= SLUG {
            slug.push('-');
            slug.push_str(word);
        } else {
            break;
        }
    }

    slug
}

/// `slug`, free against the parleys `parleys` in all their statuses: `slug` when no parley has it, else the first of
/// `<slug>-2`, `<slug>-3`, ... that no parley has. The suffix can take the slug past 40 characters.
fn free_slug(slug: String, parleys: &[StoreParley]) -> String {
    let taken = |candidate: &str| parleys.iter().any(|parley| parley.slug == candidate);
    if !taken(&slug) {
        return slug;
    }

    (2..)
        .map(|suffix| format!("{slug}-{suffix}"))
        .find(|candidate| !taken(candidate))
        .expect("a finite list of parleys leaves a suffix free")
}

impl Model {
    /// Whether `enter` can start something on the selected work item of `view` with its `with`. `parley` on a work item
    /// that an open parley or a contract shapes starts nothing, because it has its parley. When the host does not serve
    /// the store, `parley` and `khan` start nothing.
    pub fn enter_starts(&self, view: &NewView) -> bool {
        let items = self.items();
        let item = view.cursor(&items).map(|index| items[index]);

        match view.with {
            With::Parley | With::Khan if self.unserved().is_some() => false,
            With::Parley => item.is_none_or(|item| item.parley.is_none()),
            With::Khan | With::Workflow(_) | With::Custom => true,
        }
    }

    /// `n` on home or on the board: opens the new screen on the typed line and `parley`. It does nothing in another
    /// view.
    pub fn open_new(&mut self) {
        if matches!(self.view, View::Home | View::Board(_)) {
            self.view = View::New(Box::new(NewView {
                text: String::new(),
                focus: Section::Item,
                with: With::Parley,
                scripts: Vec::new(),
                item: None,
            }));
        }
    }

    /// `enter` on the contract of the parley view: opens the new screen on the open work item that the contract `slug`
    /// shapes, as `open_on` says. It does nothing in another view.
    pub fn open_contract(&mut self, slug: &str) {
        if matches!(self.view, View::Parley(_)) {
            self.open_on(self.shaped(slug).map(|item| item.id));
        }
    }

    /// `enter` on an inbox card of the board: opens the new screen on the open work item `id`, as `open_on` says. It
    /// does nothing in another view.
    pub fn open_item(&mut self, id: u64) {
        if matches!(self.view, View::Board(_)) {
            self.open_on(Some(id));
        }
    }

    /// Opens the new screen on the open work item `item`, with the focus on `with`, and the first entry of `with` that
    /// is not `parley` selected. While the work items do not have it, the typed line is selected.
    fn open_on(&mut self, item: Option<u64>) {
        let mut view = NewView {
            text: String::new(),
            focus: Section::With,
            with: With::Parley,
            scripts: Vec::new(),
            item,
        };

        if let Some(with) = view
            .rows()
            .iter()
            .filter_map(Row::first)
            .find(|with| *with != With::Parley)
        {
            view.with = with;
        }
        self.view = View::New(Box::new(view));
    }

    /// The work items of the list of the new screen: the open work items of the store that are not building, in ID
    /// order, each with the open parley or the contract of the store that shapes it.
    pub fn items(&self) -> Vec<Item<'_>> {
        if !matches!(self.view, View::New(_)) {
            return Vec::new();
        }

        self.store_items()
            .iter()
            .filter(|item| item.stage != ItemStage::Building)
            .map(|item| Item {
                item,
                parley: item
                    .shaped_by()
                    .find_map(|slug| self.parleys().iter().find(|parley| parley.slug == slug)),
            })
            .collect()
    }

    /// Takes the scripts of `outline` in the directory of `project`, or the error of its read, for the new screen.
    pub fn outlined(&mut self, project: &str, scripts: Result<Vec<Script>, String>) -> bool {
        if project != self.selected_host().name {
            return false;
        }
        let View::New(view) = &mut self.view else {
            return false;
        };

        match scripts {
            Ok(scripts) => view.scripts = scripts,
            Err(error) => self.note = Some(Note::Failed(error)),
        }

        true
    }

    /// Whether a start runs.
    pub fn starting(&self) -> bool {
        self.starting.is_some()
    }

    /// `↑`, `↓`, `←` or `→` on the new screen. For `↑` and `↓`, the typed line, the work items and the rows of `with`
    /// are one list: `↓` past the last work item selects the first row of `with`, and `↑` on the first row of `with`
    /// selects the last work item, or the typed line when there is none. While the typed line is not empty, the list
    /// has no work items. It stops at the typed line and at the last row of `with`. A row of `with` is selected by its
    /// first workflow. In `with`, `←` and `→` select another workflow in the row of the other workflows.
    pub(super) fn move_new(&mut self, to: Move) {
        let typed = matches!(&self.view, View::New(view) if !view.text.is_empty());
        let listed = if typed { Vec::new() } else { self.items() };
        let items: Vec<Option<u64>> = std::iter::once(None)
            .chain(listed.into_iter().map(|item| Some(item.key())))
            .collect();
        let View::New(view) = &mut self.view else {
            return;
        };
        let rows = view.rows();
        let row = rows
            .iter()
            .position(|row| row.contains(&view.with))
            .unwrap_or(0);

        match to {
            Move::Up | Move::Down => {
                let at = match view.focus {
                    Section::Item => items
                        .iter()
                        .position(|item| *item == view.item)
                        .unwrap_or(0),
                    Section::With => items.len() + row,
                };
                let Some(next) = step(at, to) else {
                    return;
                };
                if let Some(item) = items.get(next) {
                    view.focus = Section::Item;
                    view.item = *item;
                } else if let Some(with) = rows.get(next - items.len()).and_then(Row::first) {
                    view.focus = Section::With;
                    view.with = with;
                }
            }
            Move::Left | Move::Right => {
                let (Section::With, Some(Row::Others(names))) = (view.focus, rows.get(row)) else {
                    return;
                };
                let at = names
                    .iter()
                    .position(|name| matches!(&view.with, With::Workflow(with) if with == name))
                    .unwrap_or(0);
                let next = match to {
                    Move::Left => at.checked_sub(1),
                    Move::Right | Move::Up | Move::Down => Some(at + 1),
                };
                if let Some(name) = next.and_then(|at| names.get(at)) {
                    view.with = With::Workflow(name.clone());
                }
            }
        }
    }

    /// `enter` on the new screen: the start of the selected work item with the selected agent, whatever the focus, or the
    /// map before the run of the selected workflow, or the empty map of `custom`. It gives nothing while a start runs,
    /// for a typed text with no letter or digit, for a parley with no slug, and for an envoy on a work item that a
    /// parley shapes. The slug of a new parley is free against the parleys of the watched store, in all their statuses.
    pub(super) fn start(&mut self) -> Option<Open> {
        if self.starting.is_some() {
            return None;
        }
        let View::New(view) = &self.view else {
            return None;
        };
        if !self.enter_starts(view) {
            return None;
        }
        let items = self.items();
        let item = view.cursor(&items).map(|index| items[index]);
        let text = view.text.trim();

        let map = match &view.with {
            With::Workflow(workflow) => Some(Some(workflow.clone())),
            With::Custom => Some(None),
            With::Parley | With::Khan => None,
        };

        if let Some(workflow) = map {
            let work = match item {
                Some(Item { item, parley }) => Work::Item {
                    id: item.id,
                    title: item.title.clone(),
                    contract: parley
                        .filter(|parley| parley.contract)
                        .map(|parley| parley.slug.clone()),
                },
                None => Work::Typed(text.to_owned()),
            };

            return self.open_preview(workflow, work);
        }

        let start = match (&view.with, item) {
            (With::Parley, item) => {
                let question = item.map_or(text, |item| item.item.title.as_str());
                let slug = slug(question);

                if slug.is_empty() {
                    return None;
                }
                let parleys = self
                    .watched_store()
                    .map_or(&[][..], |store| store.parleys.as_slice());
                let slug = free_slug(slug, parleys);
                Start::Parley {
                    title: question.to_owned(),
                    slug,
                    question: question.to_owned(),
                    item: item.map(|item| item.item.id),
                }
            }
            (With::Khan, Some(Item { item, parley: _ })) => Start::Khan(Khan::Item {
                id: item.id,
                title: item.title.clone(),
            }),
            (With::Khan, None) if text.chars().any(char::is_alphanumeric) => {
                Start::Khan(Khan::Typed(text.to_owned()))
            }
            (With::Khan, None) | (With::Workflow(_) | With::Custom, _) => return None,
        };
        self.starting = Some(start.clone());

        Some(Open::Start(start))
    }

    /// `enter` or `t` on an open parley of home that no envoy asks: the start of an envoy that takes it. It gives
    /// nothing while a start runs.
    pub(super) fn take(&mut self, parley: Parley) -> Option<Open> {
        if self.starting.is_some() {
            return None;
        }
        let start = Start::Take {
            slug: parley.slug,
            title: parley.title,
        };
        self.starting = Some(start.clone());

        Some(Open::Start(start))
    }

    /// Takes the end of the start of `project`: it ends the start, whatever its project. A start that failed leaves its
    /// error on the key line. An envoy that started opens its parley view, at its state, and gives it to watch: on a
    /// new parley from the new screen, and on a parley that it takes from home or from the board. Khan goes back to home from the new screen.
    pub fn started(&mut self, project: &str, begun: Result<Begun, String>) -> Option<Open> {
        let start = self.starting.take()?;

        if project != self.selected_host().name {
            return None;
        }
        let begun = match begun {
            Ok(begun) => begun,
            Err(error) => {
                self.note = Some(Note::Failed(error));
                return None;
            }
        };

        match (start, &self.view) {
            (Start::Parley { slug, title, .. }, View::New(_))
            | (Start::Take { slug, title }, View::Home | View::Board(_)) => {
                Some(self.show_parley(begun.handle, slug, title))
            }
            (Start::Khan(_), View::New(_)) => {
                self.view = View::Home;
                None
            }
            _ => None,
        }
    }
}
