//! Keys to actions.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::model::Edit;
use crate::model::map::Move;

/// What a key asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Quit,
    /// Select the project at this index of the list of projects.
    Project(usize),
    /// Open the library from home, or go back to home from the library.
    Tab,
    /// Open the map of the run of the cursor, or go down a level of the map.
    Open,
    /// Clear the filter of the library, or go up a level of the map.
    Back,
    /// Move the cursor of the view.
    Move(Move),
    /// Change the filter line of the library.
    Library(Edit),
    /// Open the agent of the agent view, or of the line of the cursor of home, in Pi.
    Pi,
}

/// The action of a key press. `tab`, `enter`, `esc` and the arrows always give their action. While `typing`, a
/// character types and `backspace` erases. Else `q` quits, `1` to `9` select a project, `/` opens the filter line, and
/// `o` opens an agent in Pi.
/// A key with Ctrl or Alt has no action.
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
        KeyCode::Enter => Some(Action::Open),
        KeyCode::Esc => Some(Action::Back),
        KeyCode::Up => Some(Action::Move(Move::Up)),
        KeyCode::Down => Some(Action::Move(Move::Down)),
        KeyCode::Left => Some(Action::Move(Move::Left)),
        KeyCode::Right => Some(Action::Move(Move::Right)),
        KeyCode::Char(char) if typing => Some(Action::Library(Edit::Type(char))),
        KeyCode::Backspace if typing => Some(Action::Library(Edit::Erase)),
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char(digit @ '1'..='9') => digit
            .to_digit(10)
            .map(|place| Action::Project(place as usize - 1)),
        KeyCode::Char('/') => Some(Action::Library(Edit::Filter)),
        KeyCode::Char('o') => Some(Action::Pi),
        _ => None,
    }
}
