//! The views of the store that show, as a stack that is never empty: `enter` pushes a view, `esc` pops one, and the pop
//! of the last view goes to home. A note page reads the notes of the vault from the knowledge screen at the bottom.

use super::knowledge::StoreView;
use super::note_walk::NoteView;
use super::wiki::Entry;
use super::{Model, View};

/// The views of the store: the view at the bottom, which `enter` on home or on a parley opened, and the views above
/// it, the top one last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack {
    bottom: StoreView,
    above: Vec<StoreView>,
}

impl Stack {
    /// The stack of the one view `view`.
    pub fn new(view: StoreView) -> Stack {
        Stack {
            bottom: view,
            above: Vec::new(),
        }
    }

    /// The view that shows: the top of the stack.
    pub fn top(&self) -> &StoreView {
        self.above.last().unwrap_or(&self.bottom)
    }

    /// The view that shows, to change.
    pub(super) fn top_mut(&mut self) -> &mut StoreView {
        self.above.last_mut().unwrap_or(&mut self.bottom)
    }

    /// Puts `view` on the top of the stack.
    fn push(&mut self, view: StoreView) {
        self.above.push(view);
    }

    /// Removes the top view, and gives whether a view stays under it.
    fn pop(&mut self) -> bool {
        self.above.pop().is_some()
    }

    /// The sorted names of the notes of the vault, from the knowledge screen at the bottom, else none.
    pub fn notes(&self) -> &[String] {
        self.bottom
            .knowledge()
            .map_or(&[], |knowledge| knowledge.notes())
    }

    /// The entries of the list of the vault, from the knowledge screen at the bottom, else none.
    pub fn entries(&self) -> &[Entry] {
        self.bottom
            .knowledge()
            .map_or(&[], |knowledge| knowledge.entries())
    }

    /// The person page of the stack, while it has one.
    fn person_page(&self) -> Option<&NoteView> {
        std::iter::once(&self.bottom)
            .chain(&self.above)
            .find_map(|view| match view {
                StoreView::Note(page) if page.person_page().is_some() => Some(page),
                _ => None,
            })
    }

    /// The person page of the stack, to change, while it has one.
    fn person_page_mut(&mut self) -> Option<&mut NoteView> {
        std::iter::once(&mut self.bottom)
            .chain(&mut self.above)
            .find_map(|view| match view {
                StoreView::Note(page) if page.person_page().is_some() => Some(page),
                _ => None,
            })
    }
}

impl Model {
    /// The views of the store, while they show.
    pub(super) fn stack(&self) -> Option<&Stack> {
        match &self.view {
            View::Store(stack) => Some(stack),
            _ => None,
        }
    }

    /// The view of the store that shows.
    pub(super) fn store_view(&self) -> Option<&StoreView> {
        self.stack().map(Stack::top)
    }

    /// The view of the store that shows, to change.
    pub(super) fn store_view_mut(&mut self) -> Option<&mut StoreView> {
        match &mut self.view {
            View::Store(stack) => Some(stack.top_mut()),
            _ => None,
        }
    }

    /// Shows `view`: on the top of the views of the store while they show, else as the one view of a new stack.
    pub(super) fn push_store(&mut self, view: StoreView) {
        match &mut self.view {
            View::Store(stack) => stack.push(view),
            _ => self.view = View::Store(Box::new(Stack::new(view))),
        }
    }

    /// The sorted names of the notes of the vault of the views of the store, as `Stack::notes` gives them.
    pub fn store_notes(&self) -> &[String] {
        self.stack().map_or(&[], Stack::notes)
    }

    /// The entries of the list of the vault of the views of the store, as `Stack::entries` gives them.
    pub fn store_entries(&self) -> &[Entry] {
        self.stack().map_or(&[], Stack::entries)
    }

    /// The person page under the note that shows, or that shows, while a note shows.
    pub(super) fn person_page(&self) -> Option<&NoteView> {
        self.walk()?;
        self.stack()?.person_page()
    }

    /// The person page under the note that shows, or that shows, to change, while a note shows.
    pub(super) fn person_page_mut(&mut self) -> Option<&mut NoteView> {
        self.walk()?;
        match &mut self.view {
            View::Store(stack) => stack.person_page_mut(),
            _ => None,
        }
    }

    /// `esc` in a view of the store: a thread with its list of persons open closes it, and another view goes back to
    /// the view under it, the last view to home.
    pub(super) fn back_store(&mut self) {
        let View::Store(stack) = &mut self.view else {
            return;
        };
        if let StoreView::Thread(view) = stack.top_mut()
            && view.list.take().is_some()
        {
            return;
        }

        if !stack.pop() {
            self.view = View::Home;
        }
    }
}
