//! Keys to actions.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

/// What a key asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Quit,
    /// Select the project at this index of the list of projects.
    Project(usize),
}

/// The action of a key press: `q` quits, and `1` to `9` select a project. A key with Ctrl or Alt has no action.
pub fn action(key: &KeyEvent) -> Option<Action> {
    if key.kind != KeyEventKind::Press
        || key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }

    match key.code {
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char(digit @ '1'..='9') => digit
            .to_digit(10)
            .map(|place| Action::Project(place as usize - 1)),
        _ => None,
    }
}
