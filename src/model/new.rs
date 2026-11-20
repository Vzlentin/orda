//! The new screen: a work item, typed or picked from the open work items of the store and the contracts that wait, and
//! the agent that starts on it. Also the start of a kurultai that takes an open parley of home, and the end of a start,
//! which opens the parley view of a kurultai.

use super::agent::Note;
use super::contract::{ContractPlace, Parley};
use super::map::Move;
use super::preview::{Script, Work};
use super::store::item_mark;
use super::{AgentState, Edit, Mark, Model, Open, Role, View, step};
use crate::project::StoreItem;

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

/// A work item of the list of the new screen: an open work item of the store, or a contract that waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item<'a> {
    Todo(&'a StoreItem),
    Contract(&'a Parley),
}

/// What the selection of the list keeps across the events of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Key {
    Todo(u64),
    Contract(String),
}

/// The place of a contract on its line.
const CONTRACT: &str = "contract";

impl<'a> Item<'a> {
    fn key(self) -> Key {
        match self {
            Item::Todo(todo) => Key::Todo(todo.id),
            Item::Contract(contract) => Key::Contract(contract.slug.clone()),
        }
    }

    pub fn mark(self) -> Mark {
        match self {
            Item::Todo(item) => item_mark(item),
            Item::Contract(_) => Mark::EndedWell,
        }
    }

    /// What it is: `todo` or `parley`.
    pub fn what(self) -> &'static str {
        match self {
            Item::Todo(_) => "todo",
            Item::Contract(_) => Role::Parley.name(),
        }
    }

    pub fn title(self) -> &'a str {
        match self {
            Item::Todo(item) => &item.title,
            Item::Contract(contract) => &contract.title,
        }
    }

    /// Where it is: `contract` for a contract. A todo is nowhere.
    pub fn place(self) -> Option<&'static str> {
        match self {
            Item::Todo(_) => None,
            Item::Contract(_) => Some(CONTRACT),
        }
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
    /// The selected work item of the list, or none for the typed line.
    item: Option<Key>,
}

impl NewView {
    /// The index of the selected work item in `items`: none for the typed line, while the typed line is not empty, and
    /// while the selected one is gone.
    pub fn cursor(&self, items: &[Item]) -> Option<usize> {
        if !self.text.is_empty() {
            return None;
        }
        let key = self.item.as_ref()?;

        items.iter().position(|item| item.key() == *key)
    }

    /// Whether `enter` can start something on the selected work item of `items` with `with`. `parley` on a contract
    /// starts nothing, because a contract takes no answer.
    pub fn enter_starts(&self, items: &[Item]) -> bool {
        let item = self.cursor(items).map(|index| items[index]);

        !matches!((&self.with, item), (With::Parley, Some(Item::Contract(_))))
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
    /// A kurultai on a new parley: the slug of the parley and its question, and the title of its view.
    Parley {
        slug: String,
        question: String,
        title: String,
    },
    /// A kurultai that takes the open parley `slug` of the store, with the title of its view.
    Take {
        slug: String,
        title: String,
    },
    Khan(Khan),
}

/// The work item of khan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Khan {
    /// A typed work item, which goes into the list of the project first.
    Typed(String),
    /// The work item as khan gets it: `todo <id>: <text>`, or `contract <slug>: <title>`.
    Item(String),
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

impl Model {
    /// `n` on home: opens the new screen on the typed line and `parley`. It does nothing in another view.
    pub fn open_new(&mut self) {
        if self.view == View::Home {
            self.view = View::New(Box::new(NewView {
                text: String::new(),
                focus: Section::Item,
                with: With::Parley,
                scripts: Vec::new(),
                item: None,
            }));
        }
    }

    /// `enter` on the contract of the parley view: opens the new screen on the contract `slug`, with the focus on
    /// `with`, and the first entry of `with` that is not `parley` selected. While the work items do not have the
    /// contract, the typed line is selected. It does nothing in another view.
    pub fn open_contract(&mut self, slug: &str) {
        if !matches!(self.view, View::Parley(_)) {
            return;
        }
        let mut view = NewView {
            text: String::new(),
            focus: Section::With,
            with: With::Parley,
            scripts: Vec::new(),
            item: Some(Key::Contract(slug.to_owned())),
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

    /// The work items of the list of the new screen: the open work items of the store, those that need you first, each
    /// in ID order, without those that have a parley, then the contracts that wait. A work item has a parley when the
    /// slug of its title is the slug of a parley of the store or of a kurultai node of the tree.
    pub fn items(&self) -> Vec<Item<'_>> {
        if !matches!(self.view, View::New(_)) {
            return Vec::new();
        }
        let nodes = self.host.watched().map_or(&[][..], |watch| &watch.parleys);
        let has_parley = |item: &StoreItem| {
            let slug = slug(&item.title);
            self.parleys().iter().any(|parley| parley.slug == slug)
                || nodes.iter().any(|node| node.slug == slug)
        };
        let mut items: Vec<&StoreItem> = self
            .store_items()
            .iter()
            .filter(|item| !has_parley(item))
            .collect();
        items.sort_by_key(|item| !item.needs_you);

        items
            .into_iter()
            .map(Item::Todo)
            .chain(
                self.contracts()
                    .into_iter()
                    .filter(|(_, place)| *place == ContractPlace::Waits)
                    .map(|(parley, _)| Item::Contract(parley)),
            )
            .collect()
    }

    /// Takes the scripts of `outline` in the directory of `project`, or the error of its read, for the new screen.
    pub fn outlined(&mut self, project: &str, scripts: Result<Vec<Script>, String>) -> bool {
        if project != self.project().name {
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
        let items: Vec<Option<Key>> = std::iter::once(None)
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
                    view.item = item.clone();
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
    /// for a typed text with no letter or digit, for a parley with no slug, and for a kurultai on a contract, which
    /// takes no answer.
    pub(super) fn start(&mut self) -> Option<Open> {
        if self.starting.is_some() {
            return None;
        }
        let View::New(view) = &self.view else {
            return None;
        };
        let items = self.items();
        if !view.enter_starts(&items) {
            return None;
        }
        let item = view.cursor(&items).map(|index| items[index]);
        let text = view.text.trim();

        let map = match &view.with {
            With::Workflow(workflow) => Some(Some(workflow.clone())),
            With::Custom => Some(None),
            With::Parley | With::Khan => None,
        };

        if let Some(workflow) = map {
            let work = match item {
                Some(Item::Contract(contract)) => Work::Contract {
                    slug: contract.slug.clone(),
                    title: contract.title.clone(),
                },
                Some(Item::Todo(item)) => Work::Todo {
                    id: item.id,
                    text: item.title.clone(),
                },
                None => Work::Typed(text.to_owned()),
            };

            return self.open_preview(workflow, work);
        }

        let start = match (&view.with, item) {
            (With::Parley, item) => {
                let question = item.map_or(text, |item| item.title());
                let slug = slug(question);

                if slug.is_empty() {
                    return None;
                }
                Start::Parley {
                    title: question.to_owned(),
                    slug,
                    question: question.to_owned(),
                }
            }
            (With::Khan, Some(Item::Todo(item))) => {
                Start::Khan(Khan::Item(format!("todo {}: {}", item.id, item.title)))
            }
            (With::Khan, Some(Item::Contract(contract))) => Start::Khan(Khan::Item(format!(
                "contract {}: {}",
                contract.slug, contract.title
            ))),
            (With::Khan, None) if text.chars().any(char::is_alphanumeric) => {
                Start::Khan(Khan::Typed(text.to_owned()))
            }
            (With::Khan, None) | (With::Workflow(_) | With::Custom, _) => return None,
        };
        self.starting = Some(start.clone());

        Some(Open::Start(start))
    }

    /// `enter` or `t` on an open parley of home that no kurultai asks: the start of a kurultai that takes it. It gives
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
    /// error on the key line. A kurultai that started opens its parley view, at its state, and gives it to watch: on a
    /// new parley from the new screen, and on a parley that it takes from home. Khan goes back to home from the new
    /// screen.
    pub fn started(&mut self, project: &str, begun: Result<Begun, String>) -> Option<Open> {
        let start = self.starting.take()?;

        if project != self.project().name {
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
            | (Start::Take { slug, title }, View::Home) => {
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
