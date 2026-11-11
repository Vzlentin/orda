//! The new screen: a work item, typed or picked from the open todos of the project and the contracts, and the agent
//! that starts on it.

use super::agent::Note;
use super::map::Move;
use super::{Agent, AgentPlace, AgentState, Edit, Mark, Model, Open, Role, Todo, View, sort, step};

/// The most characters of a slug.
const SLUG: usize = 40;

/// A parley file with the status `contract`: its slug, its title (else its slug), and its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contract {
    pub slug: String,
    pub title: String,
    pub path: String,
}

/// The parley files of the parley folder, as `n` reads them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parleys {
    /// The slug of each parley file, in any status, also of a file that does not parse.
    pub slugs: Vec<String>,
    /// The contracts, in slug order.
    pub contracts: Vec<Contract>,
}

/// A section of the new screen, which `tab` moves between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Item,
    With,
}

/// What starts on the work item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum With {
    Parley,
    Khan,
}

/// The entries of `with`, in their order.
pub const WITH: [With; 2] = [With::Parley, With::Khan];

impl With {
    pub fn name(self) -> &'static str {
        match self {
            With::Parley => Role::Parley.name(),
            With::Khan => Role::Khan.name(),
        }
    }

    /// What it does.
    pub fn about(self) -> &'static str {
        match self {
            With::Parley => "the questions first",
            With::Khan => "it picks the workflows, and it lands",
        }
    }
}

/// A work item of the list of the new screen: an open todo of the project, or a contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item<'a> {
    Todo(&'a Todo),
    Contract(&'a Contract),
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
            Item::Todo(todo) => todo.mark(),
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
            Item::Todo(todo) => &todo.text,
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
    parleys: Parleys,
    /// The selected work item of the list, or none for the typed line.
    item: Option<Key>,
}

impl NewView {
    /// The index of the selected work item in `items`: none for the typed line, also while the selected one is gone.
    pub fn cursor(&self, items: &[Item]) -> Option<usize> {
        let key = self.item.as_ref()?;

        items.iter().position(|item| item.key() == *key)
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
        match edit {
            Edit::Type(char) => self.text.push(char),
            Edit::Erase => {
                self.text.pop();
            }
        }
        self.item = None;
    }
}

/// What a start spawns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// A parley agent: the slug of the parley and its question, and the title of its view.
    Parley {
        slug: String,
        question: String,
        title: String,
    },
    Khan(Khan),
}

/// The work item of khan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Khan {
    /// A typed work item, which goes into the list of the project first.
    Typed(String),
    /// The work item as khan gets it: `todo <id>: <text>`, or the path of a contract.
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
    /// `n` on home: opens the new screen on the typed line and `parley`, with the parley files `parleys`. It does nothing
    /// in another view.
    pub fn open_new(&mut self, parleys: Parleys) {
        if self.view == View::Home {
            self.view = View::New(Box::new(NewView {
                text: String::new(),
                focus: Section::Item,
                with: With::Parley,
                parleys,
                item: None,
            }));
        }
    }

    /// The work items of the list of the new screen: the open todos of the project in their order, without those that
    /// have a parley, then the contracts. A todo has a parley when the slug of its text is the slug of a parley file or
    /// of a parley node of the tree.
    pub fn items(&self) -> Vec<Item<'_>> {
        let View::New(view) = &self.view else {
            return Vec::new();
        };
        let nodes = self.watch().map_or(&[][..], |watch| &watch.parleys);
        let has_parley = |todo: &Todo| {
            let slug = slug(&todo.text);
            view.parleys.slugs.contains(&slug) || nodes.contains(&slug)
        };

        sort(self.todos())
            .into_iter()
            .filter(|todo| !has_parley(todo))
            .map(Item::Todo)
            .chain(view.parleys.contracts.iter().map(Item::Contract))
            .collect()
    }

    /// Whether a start runs.
    pub fn starting(&self) -> bool {
        self.starting.is_some()
    }

    /// `↑` or `↓` on the new screen: selects the row above or below in the section of the focus, and stops at the ends.
    pub(super) fn move_new(&mut self, to: Move) {
        let rows: Vec<Option<Key>> = std::iter::once(None)
            .chain(self.items().into_iter().map(|item| Some(item.key())))
            .collect();
        let View::New(view) = &mut self.view else {
            return;
        };

        match view.focus {
            Section::Item => {
                let at = rows.iter().position(|row| *row == view.item).unwrap_or(0);

                if let Some(row) = step(at, to).and_then(|next| rows.get(next)) {
                    view.item = row.clone();
                }
            }
            Section::With => {
                let at = WITH.iter().position(|with| *with == view.with).unwrap_or(0);

                if let Some(with) = step(at, to).and_then(|next| WITH.get(next)) {
                    view.with = *with;
                }
            }
        }
    }

    /// `enter` on the new screen: the start of the selected work item with the selected agent, whatever the focus. It
    /// gives nothing while a start runs, for a typed text with no letter or digit, and for a parley with no slug.
    pub(super) fn start(&mut self) -> Option<Open> {
        if self.starting.is_some() {
            return None;
        }
        let View::New(view) = &self.view else {
            return None;
        };
        let items = self.items();
        let item = view.cursor(&items).map(|index| items[index]);
        let text = view.text.trim();

        let start = match (view.with, item) {
            (With::Parley, Some(Item::Contract(contract))) => Start::Parley {
                slug: contract.slug.clone(),
                question: contract.path.clone(),
                title: contract.title.clone(),
            },
            (With::Parley, item) => {
                let question = item.map_or(text, |item| item.title());
                let slug = slug(question);

                if slug.is_empty() {
                    return None;
                }
                Start::Parley {
                    title: slug.clone(),
                    slug,
                    question: question.to_owned(),
                }
            }
            (With::Khan, Some(Item::Todo(todo))) => {
                Start::Khan(Khan::Item(format!("todo {}: {}", todo.id, todo.text)))
            }
            (With::Khan, Some(Item::Contract(contract))) => {
                Start::Khan(Khan::Item(contract.path.clone()))
            }
            (With::Khan, None) if text.chars().any(char::is_alphanumeric) => {
                Start::Khan(Khan::Typed(text.to_owned()))
            }
            (With::Khan, None) => return None,
        };
        self.starting = Some(start.clone());

        Some(Open::Start(start))
    }

    /// Takes the end of the start of `project`: it ends the start, whatever its project. A start that failed leaves its
    /// error on the key line. On the new screen, a parley that started opens its parley view, at its state, and gives
    /// it to watch; khan goes back to home.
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

        if !matches!(self.view, View::New(_)) {
            return None;
        }

        match start {
            Start::Parley { title, .. } => Some(self.show_parley(Agent {
                id: begun.handle,
                role: Role::Parley,
                title,
                state: begun.state,
                place: AgentPlace::State,
                todos: Vec::new(),
            })),
            Start::Khan(_) => {
                self.view = View::Home;
                None
            }
        }
    }
}
