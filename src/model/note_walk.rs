//! The walk through the notes of the vault: the note that shows, with its text, its selected link and its scroll, the
//! notes before it that `esc` goes back to, the knowledge screen under the first note, the person that the walk starts
//! on when its first note is a person page, and the fold of the index beside the note.

use super::agent::Note;
use super::knowledge::{Knowledge, StoreView};
use super::map::Move;
use super::scroll::Scroll;
use super::thread::ThreadAbove;
use super::wiki::{self, NoteLink, NoteText, Target};
use super::{Model, Open, Turn, View};
use crate::project::{Person, ProjectThread};

/// A note of the walk: its name, its text once read, the number of its selected link and its scroll. The links of a
/// person page are the links of its note, then its threads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub name: String,
    pub text: Option<NoteText>,
    pub link: Option<usize>,
    pub scroll: Scroll,
}

impl Page {
    fn new(name: String) -> Page {
        Page {
            name,
            text: None,
            link: None,
            scroll: Scroll::Row(0),
        }
    }
}

/// The walk: the knowledge screen under it, the note that shows, the notes before it, the first one first, and the
/// person that it starts on, whose person page is its first note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteView {
    pub knowledge: Knowledge,
    pub page: Page,
    before: Vec<Page>,
    person: Option<Person>,
}

impl NoteView {
    /// The links of the note that shows, in the order of its text, as `wiki::note_links` gives them.
    pub fn links(&self) -> Vec<NoteLink> {
        let body = self.page.text.iter().flat_map(|text| &text.body);

        wiki::note_links(body.map(String::as_str), self.knowledge.notes())
    }

    /// The person of the person page, while it shows.
    pub fn person_page(&self) -> Option<&Person> {
        self.person.as_ref().filter(|_| self.before.is_empty())
    }

    /// The person page of the walk, while the walk starts on a person, also under other notes.
    pub(super) fn person_first(&self) -> Option<&Page> {
        self.person.as_ref()?;

        Some(self.before.first().unwrap_or(&self.page))
    }

    /// Takes `text` as the text of the person page of the walk, while the walk starts on a person.
    pub(super) fn set_person_text(&mut self, text: NoteText) {
        if self.person.is_some() {
            self.before.first_mut().unwrap_or(&mut self.page).text = Some(text);
        }
    }

    /// Goes back to the note before, and gives whether there is one.
    pub(super) fn back(&mut self) -> bool {
        match self.before.pop() {
            Some(page) => {
                self.page = page;
                true
            }
            None => false,
        }
    }
}

impl Model {
    /// Opens the note `name` on `knowledge`, and gives its read.
    pub(super) fn open_note(&mut self, knowledge: Knowledge, name: String) -> Open {
        self.open_page(knowledge, name.clone(), None);

        Open::Note(name)
    }

    /// Opens the walk on `knowledge` with the note `name` as its first note, the person page of `person` when it has
    /// one.
    pub(super) fn open_page(&mut self, knowledge: Knowledge, name: String, person: Option<Person>) {
        let view = NoteView {
            knowledge,
            page: Page::new(name),
            before: Vec::new(),
            person,
        };
        self.view = View::Store(Box::new(StoreView::Note(view)));
    }

    /// The threads of the page of `view` when it is a person page, as `threads_of` gives them, else none.
    pub fn page_threads(&self, view: &NoteView) -> Vec<&ProjectThread> {
        view.person_page()
            .map(|person| self.threads_of(person.id))
            .unwrap_or_default()
    }

    /// `tab` and `shift tab` on a note: the next link or the link before, the threads of a person page after the links
    /// of its note.
    pub(super) fn tab_note(&mut self, turn: Turn) {
        let Some(view) = self.walk() else {
            return;
        };
        let count = view.links().len() + self.page_threads(view).len();

        if let Some(view) = self.walk_mut() {
            view.page.link = wiki::cycle(view.page.link, count, turn);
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

        Some(self.open_note(knowledge, note))
    }

    /// Gives the hint of the note `name` that the vault does not have.
    pub(super) fn no_note(&mut self, name: &str) {
        let project = self.project().name.clone();
        self.noted(&project, Note::Hint(wiki::missing(name)));
    }

    /// The walk, while it is the view.
    pub(super) fn walk(&self) -> Option<&NoteView> {
        match &self.view {
            View::Store(view) => match view.as_ref() {
                StoreView::Note(view) => Some(view),
                _ => None,
            },
            _ => None,
        }
    }

    /// The walk, while it is the view, to change.
    pub(super) fn walk_mut(&mut self) -> Option<&mut NoteView> {
        match &mut self.view {
            View::Store(view) => match view.as_mut() {
                StoreView::Note(view) => Some(view),
                _ => None,
            },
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
                let project = self.project().name.clone();
                self.noted(&project, Note::Failed(error));
            }
        }
    }

    /// `enter` on a note: the note of the selected link opens on top of it, and gives its read. A note that the vault
    /// does not have gives a hint. On a person page, a selected thread opens the thread view above the page, and gives
    /// its read. It gives nothing with no selected link.
    pub(super) fn follow_link(&mut self) -> Option<Open> {
        let view = self.walk()?;
        let at = view.page.link?;
        let links = view.links();
        let Some(link) = links.get(at).cloned() else {
            let thread = &self.page_threads(view).get(at - links.len())?.thread;
            let (id, title) = (thread.id, self.thread_title(thread));
            let above = ThreadAbove::Note(Box::new(view.clone()));
            return Some(self.open_thread(above, id, title));
        };
        let view = self.walk_mut()?;

        match link {
            NoteLink::Note(note) => {
                let page = std::mem::replace(&mut view.page, Page::new(note.clone()));
                view.before.push(page);
                Some(Open::Note(note))
            }
            NoteLink::Missing(name) => {
                self.no_note(&name);
                None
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
