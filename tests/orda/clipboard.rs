use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::time::Duration;

use orda::app::App;
use orda::env::{Env, System};
use orda::model::agent::Note;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

use crate::people::{open_thread_of, people_app, temp_files, type_text};
use crate::support::{
    Sandbox, check_screens, finished_calls, fixture, press, safe_path, vault_dir, wait_until,
};

/// The hint of `ctrl-v` when the clipboard has no image.
const NO_IMAGE: &str = "no clipboard image";

/// `env` on `system`, with the fake `osascript`, `wslpath` and `powershell.exe` first on its `PATH`.
fn on(system: System) -> impl FnOnce(Env) -> Env {
    move |env| {
        let mut path = OsString::from(fixture("bin"));
        path.push(":");
        path.push(safe_path());

        Env {
            system,
            path: Some(path),
            ..env
        }
    }
}

/// Puts the image of the fixture `clipboard.png` on the clipboard of the fakes.
fn copy_image(sandbox: &Sandbox) {
    fs::copy(fixture("clipboard.png"), sandbox.home.join("clipboard.png")).unwrap();
}

/// `ctrl-v` in `app`.
fn ctrl_v(app: &mut App) {
    app.update(&Event::Key(KeyEvent::new(
        KeyCode::Char('v'),
        KeyModifiers::CONTROL,
    )));
}

/// The text of the open field of `app`.
fn field(app: &App) -> &str {
    app.model().draft().map_or("", |draft| draft.text.as_str())
}

/// Opens the field of a message that you said in the thread 9, with `text` typed.
fn open_field(app: &mut App, text: &str) {
    open_thread_of(app, 0, 1, 9);
    press(app, KeyCode::Char('t'));
    type_text(app, text);
}

/// Presses `ctrl-v` and waits for the hint of no image.
fn paste_none(app: &mut App) {
    ctrl_v(app);
    wait_until(app, "the hint of no image", |model| {
        model.note() == Some(&Note::Hint(NO_IMAGE.to_owned()))
    });
}

/// The file `name` of the home of `sandbox`, empty when it is not there.
fn home_file(sandbox: &Sandbox, name: &str) -> String {
    fs::read_to_string(sandbox.home.join(name)).unwrap_or_default()
}

#[test]
fn ctrl_v_on_macos_saves_the_image_in_the_vault_and_types_its_link() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = people_app(&sandbox, on(System::Mac));
    copy_image(&sandbox);
    open_field(&mut app, "See");
    let before = temp_files(&sandbox);

    ctrl_v(&mut app);
    wait_until(&mut app, "the link to the image", |model| {
        model
            .draft()
            .is_some_and(|draft| draft.text.ends_with("]]"))
    });
    assert_eq!(field(&app), "See [[attachments/2026-11-13-134240.png]]");
    let attachments = vault_dir(&sandbox).join("attachments");
    assert_eq!(
        fs::read(attachments.join("2026-11-13-134240.png")).unwrap(),
        fs::read(fixture("clipboard.png")).unwrap()
    );
    let calls = finished_calls(&home_file(&sandbox, "osascript.log"));
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0][..6],
        [
            "-e",
            "on run argv",
            "-e",
            "write (the clipboard as «class PNGf») to (POSIX file (item 1 of argv))",
            "-e",
            "end run"
        ]
    );

    // A second image in the same second gets the next name, after a space.
    ctrl_v(&mut app);
    wait_until(&mut app, "the second link", |model| {
        model
            .draft()
            .is_some_and(|draft| draft.text.ends_with("-2.png]]"))
    });
    assert_eq!(
        field(&app),
        "See [[attachments/2026-11-13-134240.png]] [[attachments/2026-11-13-134240-2.png]]"
    );
    assert!(attachments.join("2026-11-13-134240-2.png").is_file());
    assert_eq!(temp_files(&sandbox), before);
}

#[test]
fn ctrl_v_on_macos_with_no_image_keeps_the_text_and_gives_a_hint() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = people_app(&sandbox, on(System::Mac));
    open_field(&mut app, "From the field.");
    let before = temp_files(&sandbox);

    paste_none(&mut app);
    assert_eq!(field(&app), "From the field.");
    assert!(!vault_dir(&sandbox).join("attachments").exists());
    assert_eq!(temp_files(&sandbox), before);
    check_screens(&app, "No clipboard image");

    // The next key clears the hint.
    press(&mut app, KeyCode::Char('!'));
    assert_eq!(app.model().note(), None);
}

#[test]
fn ctrl_v_on_wsl_reads_the_windows_clipboard_with_powershell_from_the_root() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = people_app(&sandbox, on(System::Wsl));
    copy_image(&sandbox);
    open_field(&mut app, "");

    ctrl_v(&mut app);
    wait_until(&mut app, "the link to the image", |model| {
        model
            .draft()
            .is_some_and(|draft| draft.text.ends_with("]]"))
    });
    assert_eq!(field(&app), "[[attachments/2026-11-13-134240.png]]");
    assert!(
        vault_dir(&sandbox)
            .join("attachments/2026-11-13-134240.png")
            .is_file()
    );

    let temp = home_file(&sandbox, "wslpath.last");
    let name = Path::new(&temp).file_name().unwrap().to_string_lossy();
    assert_eq!(
        finished_calls(&home_file(&sandbox, "wslpath.log")),
        [vec!["-w".to_owned(), temp.clone()]]
    );
    let calls = finished_calls(&home_file(&sandbox, "powershell.exe.log"));
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0][..3], ["/", "-NoProfile", "-Command"]);
    assert!(
        calls[0][3].contains(&format!("$path = 'C:\\Temp\\{name}'")),
        "{}",
        calls[0][3]
    );
    assert!(!Path::new(&temp).exists());
}

#[test]
fn ctrl_v_on_another_system_runs_no_command_and_gives_a_hint() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = people_app(&sandbox, on(System::Other));
    copy_image(&sandbox);
    open_field(&mut app, "See");

    paste_none(&mut app);
    assert_eq!(field(&app), "See");
    for log in ["osascript.log", "wslpath.log", "powershell.exe.log"] {
        assert!(!sandbox.home.join(log).exists(), "{log}");
    }
}

#[test]
fn ctrl_v_in_another_field_does_nothing() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = people_app(&sandbox, on(System::Mac));
    copy_image(&sandbox);

    // The edit field of the topic of a new thread with Benoit.
    press(&mut app, KeyCode::Char('K'));
    for _ in 0..3 {
        press(&mut app, KeyCode::Tab);
    }
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "pricing");
    assert!(app.model().draft().is_some());

    ctrl_v(&mut app);
    app.receive(Duration::from_millis(300));
    assert_eq!(field(&app), "pricing");
    assert_eq!(app.model().note(), None);
    assert!(!sandbox.home.join("osascript.log").exists());
}

#[test]
fn the_system_is_macos_by_its_build_else_wsl_by_its_variables_or_its_kernel() {
    let wsl = "Linux version 5.15.167.4-microsoft-standard-WSL2";
    assert_eq!(System::of(true, true, wsl), System::Mac);
    assert_eq!(System::of(false, true, ""), System::Wsl);
    assert_eq!(System::of(false, false, wsl), System::Wsl);
    assert_eq!(
        System::of(false, false, "Linux version 6.1 (MICROSOFT)"),
        System::Wsl
    );
    assert_eq!(
        System::of(false, false, "Linux version 6.8.0-generic"),
        System::Other
    );
    assert_eq!(System::of(false, false, ""), System::Other);
}
