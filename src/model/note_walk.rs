//! A note page of the views of the store: the note that shows, with its text, its scroll and its selected target, the
//! person of a person page, whose targets are the links of its note and then its threads, and the fold of the index
//! beside the note.

use super::agent::Note;
use super::knowledge::{Knowledge, StoreView};
use super::map::Move;
use super::scroll::Scroll;
use super::stack::Stack;
use super::wiki::{self, NoteLink, NoteText, Target};
use super::{Model, Open, Turn, View};
use crate::project::{Person, ProjectThread};

/// A note of a note page: its name, its text once read, and its scroll.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub name: String,
    pub text: Option<NoteText>,
    pub scroll: Scroll,
}

/// A target of a person page that `tab` selects: the number of a link of its note, or of a thread of its person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selected {
    Link(usize),
    Thread(usize),
}

/// The kind of a note page: a note of the vault with the number of its selected link, or the person page of a person
/// with its selected target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PageKind {
    Note {
        link: Option<usize>,
    },
    Person {
        person: Person,
        selected: Option<Selected>,
    },
}

/// A note page: its note and its kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteView {
    pub page: Page,
    pub kind: PageKind,
}

impl NoteView {
    /// The page of the note `name` of `kind`, with no text yet.
    fn new(name: String, kind: PageKind) -> NoteView {
        NoteView {
            page: Page {
                name,
                text: None,
                scroll: Scroll::Row(0),
            },
            kind,
        }
    }

    /// The links of the note, in the order of its text, among the notes `notes`, as `wiki::note_links` gives them.
    pub fn links(&self, notes: &[String]) -> Vec<NoteLink> {
        let body = self.page.text.iter().flat_map(|text| &text.body);

        wiki::note_links(body.map(String::as_str), notes)
    }

    /// The person of the page, when it is a person page.
    pub fn person_page(&self) -> Option<&Person> {
        match &self.kind {
            PageKind::Person { person, .. } => Some(person),
            PageKind::Note { .. } => None,
        }
    }

    /// The selected target of the page: a link of its note, or on a person page a thread.
    pub fn selected(&self) -> Option<Selected> {
        match &self.kind {
            PageKind::Note { link } => link.map(Selected::Link),
            PageKind::Person { selected, .. } => *selected,
        }
    }

    /// The number of the selected link of the note.
    pub fn link(&self) -> Option<usize> {
        match self.selected()? {
            Selected::Link(at) => Some(at),
            Selected::Thread(_) => None,
        }
    }

    /// The number of the selected thread of a person page.
    pub fn thread(&self) -> Option<usize> {
        match self.selected()? {
            Selected::Thread(at) => Some(at),
            Selected::Link(_) => None,
        }
    }
}

impl Model {
    /// Opens the note `name` above the view of the store that shows, and gives its read.
    pub(super) fn open_note(&mut self, name: String) -> Open {
        let page = NoteView::new(name.clone(), PageKind::Note { link: None });
        self.push_store(StoreView::Note(page));

        Open::Note(name)
    }

    /// Opens the person page of `person`, with its note `name`, above the view of the store that shows.
    pub(super) fn open_person_page(&mut self, name: String, person: Person) {
        let kind = PageKind::Person {
            person,
            selected: None,
        };
        self.push_store(StoreView::Note(NoteView::new(name, kind)));
    }

    /// The threads of `view` when it is a person page, as `threads_of` gives them, else none.
    pub fn page_threads(&self, view: &NoteView) -> Vec<&ProjectThread> {
        view.person_page()
            .map(|person| self.threads_of(person.id))
            .unwrap_or_default()
    }

    /// `tab` and `shift tab` on a note: the next target or the target before, the links of its note, then on a person
    /// page its threads.
    pub(super) fn tab_note(&mut self, turn: Turn) {
        let Some(view) = self.walk() else {
            return;
        };
        let links = (0..view.links(self.store_notes()).len()).map(Selected::Link);
        let threads = (0..self.page_threads(view).len()).map(Selected::Thread);
        let targets: Vec<Selected> = links.chain(threads).collect();
        let at = view
            .selected()
            .and_then(|selected| targets.iter().position(|target| *target == selected));
        let selected = wiki::cycle(at, targets.len(), turn).map(|at| targets[at]);

        match self.walk_mut().map(|view| &mut view.kind) {
            Some(PageKind::Note { link }) => {
                *link = selected.and_then(|selected| match selected {
                    Selected::Link(at) => Some(at),
                    Selected::Thread(_) => None,
                });
            }
            Some(PageKind::Person { selected: kept, .. }) => *kept = selected,
            None => {}
        }
    }

    /// Opens the note of the link `name` of the parley view on the knowledge screen of the vault of `notes` and
    /// `index`, with the cursor on that note, and gives its read. A note that the vault does not have gives a hint, and
    /// the view stays.
    pub fn open_vault_note(
        &mut self,
        name: &str,
        notes: Vec<String>,
        index: Option<&str>,
    ) -> Option<Open> {
        let Target::Note(note) = wiki::resolve(name, &notes) else {
            self.no_note(name);
            return None;
        };
        let knowledge = Knowledge::vault(notes, index, Some(note.clone()));
        self.view = View::Store(Box::new(Stack::new(StoreView::Knowledge(knowledge))));

        Some(self.open_note(note))
    }

    /// Gives the hint of the note `name` that the vault does not have.
    pub(super) fn no_note(&mut self, name: &str) {
        let project = self.selected_host().name.clone();
        self.noted(&project, Note::Hint(wiki::missing(name)));
    }

    /// The note page, while it is the view.
    pub(super) fn walk(&self) -> Option<&NoteView> {
        match self.store_view()? {
            StoreView::Note(view) => Some(view),
            _ => None,
        }
    }

    /// The note page, while it is the view, to change.
    pub(super) fn walk_mut(&mut self) -> Option<&mut NoteView> {
        match self.store_view_mut()? {
            StoreView::Note(view) => Some(view),
            _ => None,
        }
    }

    /// Takes the text of the note `name`, while it shows and has no text. A read that failed goes back as `esc` does,
    /// with the error as a failed note.
    pub fn set_note(&mut self, name: &str, text: Result<String, String>) {
        let Some(view) = self.walk_mut() else {
            return;
        };
        if view.page.name != name || view.page.text.is_some() {
            return;
        }

        match text {
            Ok(text) => view.page.text = Some(NoteText::read(&text)),
            Err(error) => {
                self.back_store();
                let project = self.selected_host().name.clone();
                self.noted(&project, Note::Failed(error));
            }
        }
    }

    /// `enter` on a note: the note of the selected link opens above it, and gives its read. A note that the vault does
    /// not have gives a hint. On a person page, a selected thread opens the thread view above the page, and gives its
    /// read. It gives nothing with no selected target.
    pub(super) fn follow_link(&mut self) -> Option<Open> {
        let view = self.walk()?;

        match view.selected()? {
            Selected::Link(at) => match view.links(self.store_notes()).get(at)?.clone() {
                NoteLink::Note(note) => Some(self.open_note(note)),
                NoteLink::Missing(name) => {
                    self.no_note(&name);
                    None
                }
            },
            Selected::Thread(at) => {
                let thread = &self.page_threads(view).get(at)?.thread;
                let (id, title) = (thread.id, self.thread_title(thread));
                Some(self.open_thread(id, title))
            }
        }
    }

    /// `↑` or `↓` on a note: scrolls it by a row from `first`, the first row that shows, from the top to `overflow`,
    /// the rows that do not fit.
    pub fn scroll_note(&mut self, to: Move, first: usize, overflow: usize) {
        if let Some(view) = self.walk_mut() {
            view.page.scroll = Scroll::moved(to, first, overflow);
        }
    }

    /// `B` on a note: folds the index beside the note, or unfolds it. The fold stays across the notes, the views and
    /// the projects while Orda runs.
    pub fn fold_index(&mut self) {
        if self.walk_mut().is_some() {
            self.index_open = !self.index_open;
        }
    }

    /// Whether the index shows beside a note.
    pub fn index_open(&self) -> bool {
        self.index_open
    }
}
