//! `orda [<project>]`: the arguments and the terminal.

use std::error::Error;
use std::io::{self, stdout};
use std::process::ExitCode;
use std::time::Duration;

use orda::app::{App, Flow};
use orda::env::Env;
use orda::views;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{DisableBracketedPaste, EnableBracketedPaste};
use ratatui::crossterm::terminal::{Clear, ClearType, EnterAlternateScreen, enable_raw_mode};
use ratatui::crossterm::{event, execute};
use ratatui::{DefaultTerminal, Terminal};

/// The usage line, the same as in `README.md` and `docs/spec.md`.
const USAGE: &str = "usage: orda [<project>]";

/// The longest wait for a key before the loop takes the messages of the reads and of the watch, and draws again.
const TICK: Duration = Duration::from_millis(100);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();

    match args.as_slice() {
        [_, _, ..] => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
        [arg] if arg == "-h" || arg == "--help" => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        [arg] if arg.starts_with('-') => {
            eprintln!("Unknown option: {arg}\n{USAGE}");
            return ExitCode::from(2);
        }
        _ => {}
    }

    match start(args.first().map(String::as_str)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("orda: {error}");
            ExitCode::from(1)
        }
    }
}

/// Checks the projects before the terminal changes, and gives the terminal back before an error of the loop returns,
/// also on a panic.
fn start(arg: Option<&str>) -> Result<(), Box<dyn Error>> {
    let mut app = App::start(Env::read()?, arg)?;

    leave_on_panic();
    let result = take().and_then(|()| {
        let mut terminal = Terminal::new(CrosstermBackend::new(stdout()))?;
        run(&mut terminal, &mut app)
    });
    let left = leave();
    result?;

    Ok(left?)
}

/// Takes the terminal: raw mode, the alternate screen, and bracketed paste on.
fn take() -> io::Result<()> {
    enable_raw_mode()?;
    execute!(stdout(), EnterAlternateScreen, EnableBracketedPaste)
}

/// Gives the terminal back: bracketed paste off, then the restore of ratatui, which it does also when paste off fails.
fn leave() -> io::Result<()> {
    let paste = execute!(stdout(), DisableBracketedPaste);
    ratatui::try_restore()?;
    paste
}

/// Gives the terminal back on a panic, before the hook that was set before prints the panic.
fn leave_on_panic() {
    let before = std::panic::take_hook();

    std::panic::set_hook(Box::new(move |info| {
        let _ = leave();
        before(info);
    }));
}

fn run(terminal: &mut DefaultTerminal, app: &mut App) -> io::Result<()> {
    loop {
        let area = terminal.draw(|frame| views::draw(frame, app.model()))?.area;
        app.resize(area.as_size());

        if event::poll(TICK)? {
            match app.update(&event::read()?) {
                Flow::Quit => return Ok(()),
                Flow::Edit => edit(terminal, app)?,
                Flow::Continue => {}
            }
        }

        app.receive(Duration::ZERO);
    }
}

/// Gives the terminal to the editor of `Flow::Edit`, then takes it again, clears the screen, and empties the last frame
/// so that the next draw draws it all. `Terminal::clear` is not used, as it asks the terminal for the cursor position.
/// Bracketed paste is off while the editor runs.
fn edit(terminal: &mut DefaultTerminal, app: &mut App) -> io::Result<()> {
    leave()?;
    app.edit();
    take()?;
    execute!(stdout(), Clear(ClearType::All))?;
    terminal.swap_buffers();

    Ok(())
}
