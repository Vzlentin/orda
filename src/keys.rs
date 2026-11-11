//! Keys to actions.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::model::Edit;

/// What a key asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Quit,
    /// Select the project at this index of the list of projects.
    Project(usize),
    /// Open the library from home, or go back to home from the library.
    Tab,
    /// Change the library.
    Library(Edit),
}

/// The action of a key press. `tab`, `↑`, `↓` and `esc` always give their action. While `typing`, a character types
/// and `backspace` erases. Else `q` quits, `1` to `9` select a project, and `/` opens the filter line. A key with Ctrl
/// or Alt has no action.
pub fn action(key: &KeyEvent, typing: bool) -> Option<Action> {
    if key.kind != KeyEventKind::Press
        || key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }

    match key.code {
        KeyCode::Tab => Some(Action::Tab),
        KeyCode::Up => Some(Action::Library(Edit::Up)),
        KeyCode::Down => Some(Action::Library(Edit::Down)),
        KeyCode::Esc => Some(Action::Library(Edit::Clear)),
        KeyCode::Char(char) if typing => Some(Action::Library(Edit::Type(char))),
        KeyCode::Backspace if typing => Some(Action::Library(Edit::Erase)),
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char(digit @ '1'..='9') => digit
            .to_digit(10)
            .map(|place| Action::Project(place as usize - 1)),
        KeyCode::Char('/') => Some(Action::Library(Edit::Filter)),
        _ => None,
    }
}
