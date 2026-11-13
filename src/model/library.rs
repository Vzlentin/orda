//! The library: the runs that ended, with the cursor and the filter line of its view.

use super::map::Move;
use super::{Ended, Model, View, library, step};

/// The library: the run ID of its cursor, and the text of its filter line while the line is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Library {
    cursor: Option<String>,
    filter: Option<String>,
}

impl Library {
    /// The text of the filter line, while the line is open.
    pub fn filter(&self) -> Option<&str> {
        self.filter.as_deref()
    }

    /// The lines of the library of the runs that ended `ended`: the runs that have a line in the library and have each
    /// word of the filter in the texts of their line, in any case.
    pub fn lines<'a>(&self, ended: &'a [Ended]) -> Vec<&'a Ended> {
        let filter = self.filter().unwrap_or_default().to_lowercase();
        let words: Vec<&str> = filter.split_whitespace().collect();

        library(ended)
            .filter(|run| {
                let text = run.texts().join(" ").to_lowercase();

                words.iter().all(|word| text.contains(word))
            })
            .collect()
    }

    /// The index of the cursor in `lines`: the line of its run, else the first line.
    pub fn cursor(&self, lines: &[&Ended]) -> usize {
        self.cursor
            .as_ref()
            .and_then(|id| lines.iter().position(|run| run.id == *id))
            .unwrap_or(0)
    }

    /// Moves the cursor to the line above or below in `lines`, if there is one.
    pub(super) fn go(&mut self, lines: &[&Ended], to: Move) {
        if let Some(run) = step(self.cursor(lines), to).and_then(|index| lines.get(index)) {
            self.cursor = Some(run.id.clone());
        }
    }

    /// Opens the empty filter line, or keeps the open one.
    pub(super) fn open_filter(&mut self) {
        self.filter.get_or_insert_default();
    }

    /// Clears the filter, and closes its line.
    pub(super) fn clear_filter(&mut self) {
        self.filter = None;
    }

    /// Types `char` at the end of the open filter line.
    pub(super) fn type_char(&mut self, char: char) {
        if let Some(filter) = &mut self.filter {
            filter.push(char);
        }
    }

    /// Erases the last character of the open filter line.
    pub(super) fn erase(&mut self) {
        if let Some(filter) = &mut self.filter {
            filter.pop();
        }
    }
}

impl Model {
    /// Moves the cursor of the library that shows to the line above or below, if there is one.
    pub(super) fn move_library(&mut self, to: Move) {
        let View::Library(library) = &self.view else {
            return;
        };
        let mut moved = library.clone();
        moved.go(&moved.lines(self.ended()), to);
        self.view = View::Library(moved);
    }
}
