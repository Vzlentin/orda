//! Keys to actions, and the split of a terminal key with `Alt` into `esc` and the key.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::model::map::Move;
use crate::model::rules::RuleKey;
use crate::model::store::StoreKey;
use crate::model::{Edit, Mode, Turn};

/// What a key asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Quit,
    /// Select the host at this index of the list of hosts.
    Host(usize),
    /// `tab` with `Turn::Next` and `shift tab` with `Turn::Back`: open the library from home, go back to home from the
    /// library, move the focus of the new screen to the other section, show the next section of the knowledge screen
    /// or the section before, or select the next link of a parley or of a note or the link before.
    Tab(Turn),
    /// Open the map of the run of the cursor, or go down a level of the map.
    Open,
    /// Close the draft line, clear the filter of the library or go back to home from it, or go up a level of the map.
    Back,
    /// Move the cursor of the view.
    Move(Move),
    /// Open the filter line of the library.
    Filter,
    /// Change the open line: the draft line, or the filter line of the library.
    Edit(Edit),
    /// Open the agent of the agent view, or of the line of the cursor of home, in Pi.
    Pi,
    /// Answer the line of the cursor of home, or open the field of a message that you said on the thread view.
    Answer,
    /// Open the field of a message that a person of the thread said on the thread view.
    Heard,
    /// Open the new screen from home, or the edit field of the topic of a new thread with a person.
    New,
    /// Send the draft line, or in the parley view confirm the read-back or open the new screen on the contract.
    Submit,
    /// Answer the parley of the parley view with this character.
    Parley(char),
    /// Run the workflow of the map before a run, or resume the run of a map.
    Run,
    /// Open the list of the workflows to add to the chain of the map before a run, or of the persons to add to a thread.
    Add,
    /// Remove the last workflow from the chain of the map before a run.
    Remove,
    /// Open the draft line of the model of the role of the box of the cursor of the map before a run.
    Model,
    /// Open the prompt of the box of the cursor of the map before a run in the editor.
    Prompt,
    /// Open the script of the level of the map before a run, the note of a person page, or a thread, in the editor.
    Editor,
    /// Paste the image of the clipboard into the field of a message, as a link to its file in the vault.
    Image,
    /// Save the changes of the map before a run.
    Save,
    /// Act on the held action or the wait of the line of the cursor of home, or on the card of the cursor of the board.
    Store(StoreKey),
    /// Open the board from home, or go back to home from the board.
    Board,
    /// Open the knowledge screen from home.
    Knowledge,
    /// Fold or unfold the index beside a note of the vault.
    Index,
    /// Act on the rules of the knowledge screen.
    Rule(RuleKey),
    /// Create the host of the folder of the line of the cursor of home, or open the edit field of a new person on the
    /// people of the knowledge screen.
    Create,
    /// Open the log of the step of the box of the cursor of a map.
    Log,
    /// Land the run of the line of the cursor of home on `main`, once confirmed.
    Land,
    /// Answer the confirm of the end of a work item, of the land of a run, of the stop of an agent or of the delete of
    /// a rule: `true` does it.
    Confirm(bool),
}

/// The keys that a terminal key stands for. A character, `enter`, `tab` or `backspace` with `Alt` and no `Ctrl` is
/// `esc`, then the key with no `Alt`, because a terminal sends `esc` and one of these keys that come together as that
/// key with `Alt`. Another key is only itself: a named key such as an arrow gets `Alt` only from a real `Alt` press.
pub fn split(key: &KeyEvent) -> Vec<KeyEvent> {
    let joined = matches!(
        key.code,
        KeyCode::Char(_) | KeyCode::Enter | KeyCode::Tab | KeyCode::Backspace
    );
    if !joined
        || !key.modifiers.contains(KeyModifiers::ALT)
        || key.modifiers.contains(KeyModifiers::CONTROL)
    {
        return vec![*key];
    }
    let esc = KeyEvent::new_with_kind(KeyCode::Esc, KeyModifiers::NONE, key.kind);
    let plain = KeyEvent {
        modifiers: key.modifiers - KeyModifiers::ALT,
        ..*key
    };
    vec![esc, plain]
}

/// The action of a key press in `mode`. On the draft line, `enter` sends, `esc` closes the line, `tab` and `shift tab`
/// set the other kind of the edit field of a rule, a character types and `backspace` erases. While the end of a work item, the land
/// of a run, the stop of an agent or the delete of a rule waits, `y` does it and every other key with no Ctrl and no
/// Alt cancels. On the rules of the knowledge screen, `y`, `x`, `t`, `c` and `d` decide, retire, edit, create and
/// delete a rule, and the other keys are commands. In the other modes, `tab`, `shift tab`, `enter`, `esc` and the arrows
/// always give their action.
/// On the filter line and the work item line, a character types and `backspace` erases. In the parley view, `enter`
/// submits, `1` to `9` select a host, and another character answers. Else `q` quits, `1` to `9` select a host,
/// `/` opens the filter line, `o` opens an agent in Pi, `t` answers or logs what you said in a thread, `r` logs what
/// a person said in a thread, `n` opens the new screen or starts a thread with a
/// person, `R` runs the workflow of the map before a run, `+` and `-` add a workflow to its chain and remove its last
/// one, `+` adds a person to a thread, `m` sets the model of a
/// role, `p` and `e` open a prompt and a script or the note of a person in the editor, `s` saves the changes, `y`,
/// `x` and `u` act on a held action or a wait, `d` and `x` end a work item of the board, `b` opens the board or goes
/// back to home from it, `L` lands a run of home, `x` stops an agent or drops a parley of home, `K` opens the knowledge screen, `c` creates the host of a folder or adds a person, `B` folds the index beside a note, and `l` opens the log
/// of a box of a map. `e` also opens a thread in the editor, and `Ctrl-E` in a field opens the thread of a message
/// field. `Ctrl-V` in a field pastes the image of the clipboard into the field of a message. `Ctrl-C` quits in each
/// mode. Another key with Ctrl or Alt has no action.
pub fn action(key: &KeyEvent, mode: Mode) -> Option<Action> {
    if key.kind != KeyEventKind::Press {
        return None;
    }

    if key.code == KeyCode::Char('c') && key.modifiers == KeyModifiers::CONTROL {
        return Some(Action::Quit);
    }

    if mode == Mode::Draft
        && key.code == KeyCode::Char('e')
        && key.modifiers == KeyModifiers::CONTROL
    {
        return Some(Action::Editor);
    }

    if mode == Mode::Draft
        && key.code == KeyCode::Char('v')
        && key.modifiers == KeyModifiers::CONTROL
    {
        return Some(Action::Image);
    }

    if key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }

    if mode == Mode::Confirm {
        return Some(Action::Confirm(key.code == KeyCode::Char('y')));
    }

    if mode == Mode::Draft {
        return match key.code {
            KeyCode::Enter => Some(Action::Submit),
            KeyCode::Esc => Some(Action::Back),
            KeyCode::Tab => Some(Action::Tab(Turn::Next)),
            KeyCode::BackTab => Some(Action::Tab(Turn::Back)),
            KeyCode::Char(char) => Some(Action::Edit(Edit::Type(char))),
            KeyCode::Backspace => Some(Action::Edit(Edit::Erase)),
            _ => None,
        };
    }

    let mode = match (key.code, mode) {
        (KeyCode::Char('y'), Mode::Rules) => return Some(Action::Rule(RuleKey::Decide)),
        (KeyCode::Char('x'), Mode::Rules) => return Some(Action::Rule(RuleKey::Retire)),
        (KeyCode::Char('t'), Mode::Rules) => return Some(Action::Rule(RuleKey::Edit)),
        (KeyCode::Char('c'), Mode::Rules) => return Some(Action::Rule(RuleKey::New)),
        (KeyCode::Char('d'), Mode::Rules) => return Some(Action::Rule(RuleKey::Delete)),
        (_, Mode::Rules) => Mode::Commands,
        (_, mode) => mode,
    };

    let digit = |digit: char| {
        digit
            .to_digit(10)
            .map(|place| Action::Host(place as usize - 1))
    };

    match (key.code, mode) {
        (KeyCode::Tab, _) => Some(Action::Tab(Turn::Next)),
        (KeyCode::BackTab, _) => Some(Action::Tab(Turn::Back)),
        (KeyCode::Enter, Mode::Letters) => Some(Action::Submit),
        (KeyCode::Enter, _) => Some(Action::Open),
        (KeyCode::Esc, _) => Some(Action::Back),
        (KeyCode::Up, _) => Some(Action::Move(Move::Up)),
        (KeyCode::Down, _) => Some(Action::Move(Move::Down)),
        (KeyCode::Left, _) => Some(Action::Move(Move::Left)),
        (KeyCode::Right, _) => Some(Action::Move(Move::Right)),
        (KeyCode::Char(char), Mode::Line) => Some(Action::Edit(Edit::Type(char))),
        (KeyCode::Backspace, Mode::Line) => Some(Action::Edit(Edit::Erase)),
        (KeyCode::Char(char @ ('1'..='9')), Mode::Letters | Mode::Commands) => digit(char),
        (KeyCode::Char(char), Mode::Letters) => Some(Action::Parley(char)),
        (KeyCode::Char('q'), Mode::Commands) => Some(Action::Quit),
        (KeyCode::Char('/'), Mode::Commands) => Some(Action::Filter),
        (KeyCode::Char('o'), Mode::Commands) => Some(Action::Pi),
        (KeyCode::Char('t'), Mode::Commands) => Some(Action::Answer),
        (KeyCode::Char('r'), Mode::Commands) => Some(Action::Heard),
        (KeyCode::Char('n'), Mode::Commands) => Some(Action::New),
        (KeyCode::Char('R'), Mode::Commands) => Some(Action::Run),
        (KeyCode::Char('+'), Mode::Commands) => Some(Action::Add),
        (KeyCode::Char('-'), Mode::Commands) => Some(Action::Remove),
        (KeyCode::Char('m'), Mode::Commands) => Some(Action::Model),
        (KeyCode::Char('p'), Mode::Commands) => Some(Action::Prompt),
        (KeyCode::Char('e'), Mode::Commands) => Some(Action::Editor),
        (KeyCode::Char('s'), Mode::Commands) => Some(Action::Save),
        (KeyCode::Char('y'), Mode::Commands) => Some(Action::Store(StoreKey::Yes)),
        (KeyCode::Char('d'), Mode::Commands) => Some(Action::Store(StoreKey::Done)),
        (KeyCode::Char('x'), Mode::Commands) => Some(Action::Store(StoreKey::Drop)),
        (KeyCode::Char('u'), Mode::Commands) => Some(Action::Store(StoreKey::Undo)),
        (KeyCode::Char('K'), Mode::Commands) => Some(Action::Knowledge),
        (KeyCode::Char('b'), Mode::Commands) => Some(Action::Board),
        (KeyCode::Char('c'), Mode::Commands) => Some(Action::Create),
        (KeyCode::Char('B'), Mode::Commands) => Some(Action::Index),
        (KeyCode::Char('l'), Mode::Commands) => Some(Action::Log),
        (KeyCode::Char('L'), Mode::Commands) => Some(Action::Land),
        _ => None,
    }
}
