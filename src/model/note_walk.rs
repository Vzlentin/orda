//! The walk through the notes of the vault: the note that shows, with its text, its selected link and its scroll, the
//! notes before it that `esc` goes back to, the knowledge screen under the first note, and the fold of the index beside
//! the note.

use super::agent::Note;
use super::knowledge::{Knowledge, StoreView};
use super::map::Move;
use super::scroll::Scroll;
use super::wiki::{self, NoteLink, NoteText, Target};
use super::{Model, Open, Turn, View};

/// A note of the walk: its name, its text once read, the number of its selected link and its scroll.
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

/// The walk: the knowledge screen under it, the note that shows, and the notes before it, the first one first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteView {
    pub knowledge: Knowledge,
    pub page: Page,
    before: Vec<Page>,
}

impl NoteView {
    /// The links of the note that shows, in the order of its text, as `wiki::note_links` gives them.
    pub fn links(&self) -> Vec<NoteLink> {
        let body = self.page.text.iter().flat_map(|text| &text.body);

        wiki::note_links(body.map(String::as_str), self.knowledge.notes())
    }

    /// `tab` and `shift tab`: the next link or the link before.
    pub(super) fn tab(&mut self, turn: Turn) {
        self.page.link = wiki::cycle(self.page.link, self.links().len(), turn);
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
        let page = Page::new(name.clone());
        let view = NoteView {
            knowledge,
            page,
            before: Vec::new(),
        };
        self.view = View::Store(Box::new(StoreView::Note(view)));

        Open::Note(name)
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
    fn walk_mut(&mut self) -> Option<&mut NoteView> {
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
    /// does not have gives a hint. It gives nothing with no selected link.
    pub(super) fn follow_link(&mut self) -> Option<Open> {
        let view = self.walk_mut()?;
        let link = view.links().get(view.page.link?)?.clone();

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
