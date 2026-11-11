//! `orda [<project>]`: the arguments and the terminal.

use std::error::Error;
use std::io;
use std::process::ExitCode;
use std::time::Duration;

use orda::app::{App, Flow};
use orda::env::Env;
use orda::views;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event;

/// The longest wait for a key before the loop takes the messages of the reads and of the watch, and draws again.
const TICK: Duration = Duration::from_millis(100);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();

    if args.len() > 1 {
        eprintln!("usage: orda [<project>]");
        return ExitCode::from(2);
    }

    match start(args.first().map(String::as_str)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("orda: {error}");
            ExitCode::from(1)
        }
    }
}

/// Checks the projects before the terminal changes, and restores the terminal before an error of the loop returns.
fn start(arg: Option<&str>) -> Result<(), Box<dyn Error>> {
    let mut app = App::start(Env::read()?, arg)?;

    let result = ratatui::try_init().and_then(|mut terminal| run(&mut terminal, &mut app));
    ratatui::restore();

    Ok(result?)
}

fn run(terminal: &mut DefaultTerminal, app: &mut App) -> io::Result<()> {
    loop {
        terminal.draw(|frame| views::draw(frame, app.model()))?;

        if event::poll(TICK)? && app.update(&event::read()?) == Flow::Quit {
            return Ok(());
        }

        app.receive(Duration::ZERO);
    }
}
