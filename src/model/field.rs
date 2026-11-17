//! The text of a paste in a field: its cleaning, the one-line form that the fields of today take, and the field of
//! several lines.

use super::{Edit, Mode, Model};

impl Edit {
    /// Types the character at the end of `text`, or erases the last character of `text`: the edit rule of each field.
    pub(super) fn apply(self, text: &mut String) {
        match self {
            Edit::Type(char) => text.push(char),
            Edit::Erase => {
                text.pop();
            }
        }
    }
}

/// `text` with each `\r\n`, `\r` and `\n` as a `\n`, each tab as a space, and no other control character, so that no
/// pasted byte acts or breaks the drawing.
fn clean(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");

    text.chars()
        .filter_map(|char| match char {
            '\n' => Some('\n'),
            '\t' => Some(' '),
            _ if char.is_control() => None,
            _ => Some(char),
        })
        .collect()
}

/// `text` as `clean` gives it, with a space in place of each line break: the text of a paste in a field of one line.
pub fn one_line(text: &str) -> String {
    clean(text).replace('\n', " ")
}

/// A field that keeps the line breaks of a paste. Typing adds a character at its end, and erasing takes off the last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Field {
    text: String,
}

impl Field {
    /// Adds `text`, as `clean` gives it, at the end.
    pub fn paste(&mut self, text: &str) {
        self.text.push_str(&clean(text));
    }

    /// Types a character at the end, or erases the last character.
    pub fn edit(&mut self, edit: Edit) {
        edit.apply(&mut self.text);
    }

    /// The text, with `\n` between its lines.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The lines of the text: one empty line for an empty text.
    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.text.split('\n')
    }
}

impl Model {
    /// Types `text` as `one_line` gives it in the open draft line, filter line or typed line of the new screen, and
    /// clears the note there, as typing does. It does nothing in another mode.
    pub fn paste(&mut self, text: &str) {
        if !matches!(self.mode(), Mode::Draft | Mode::Line) {
            return;
        }
        self.clear_note();

        for char in one_line(text).chars() {
            self.edit(Edit::Type(char));
        }
    }
}
