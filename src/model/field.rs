//! The text of a paste in a field: its cleaning, which keeps the line breaks for the field of a message, and the
//! one-line form that the other fields take.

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
pub fn clean(text: &str) -> String {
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

impl Model {
    /// Types `text` in the open field of a message as `clean` gives it, and in the open draft line, filter line or
    /// typed line of the new screen as `one_line` gives it, and clears the note there, as typing does. It does nothing
    /// in another mode.
    pub fn paste(&mut self, text: &str) {
        if !matches!(self.mode(), Mode::Draft | Mode::Line) {
            return;
        }
        self.clear_note();
        let text = match self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.to.keeps_breaks())
        {
            true => clean(text),
            false => one_line(text),
        };

        for char in text.chars() {
            self.edit(Edit::Type(char));
        }
    }
}
