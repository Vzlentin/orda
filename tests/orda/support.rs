//! The sandbox, the Git repositories and the screens that the tests share.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use orda::app::App;
use orda::env::{Env, Program};
use orda::views;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use tempfile::TempDir;

/// The longest wait for a read: the timed read comes 5 s after the end of the read before it.
pub const READ: Duration = Duration::from_secs(15);

/// A temporary `HOME`, `XDG_CONFIG_HOME` and `XDG_STATE_HOME`.
pub struct Sandbox {
    _root: TempDir,
    pub home: PathBuf,
    pub config: PathBuf,
    pub state: PathBuf,
}

impl Sandbox {
    pub fn new() -> Sandbox {
        let root = tempfile::tempdir().unwrap();
        // Real paths, as the current directory of a process is one.
        let base = fs::canonicalize(root.path()).unwrap();
        let [home, config, state] = ["home", "config", "state"].map(|name| base.join(name));

        for dir in [&home, &config, &state] {
            fs::create_dir(dir).unwrap();
        }

        Sandbox {
            _root: root,
            home,
            config,
            state,
        }
    }

    /// The environment of a process in `cwd`, with no `HARNESS_PROJECT`, and a `workflows` command that prints `[]`.
    pub fn env(&self, cwd: &Path) -> Env {
        Env {
            home: self.home.clone(),
            config_home: Some(self.config.clone()),
            state_home: Some(self.state.clone()),
            harness_project: None,
            cwd: cwd.to_owned(),
            workflows: Program {
                name: "sh".to_owned(),
                args: vec!["-c".to_owned(), "printf '[]'".to_owned()],
            },
        }
    }

    /// The environment of `env(cwd)`, with the fake `workflows` command that prints the fixtures of the directory
    /// `fixtures`.
    pub fn fake(&self, cwd: &Path, fixtures: &Path) -> Env {
        Env {
            workflows: Program {
                name: "sh".to_owned(),
                args: vec![
                    fixture("workflows.sh").display().to_string(),
                    fixtures.display().to_string(),
                ],
            },
            ..self.env(cwd)
        }
    }

    /// The lines that the fake `workflows` command logged, one for each call: the directory, `HARNESS_PROJECT`,
    /// `XDG_STATE_HOME`, `XDG_CONFIG_HOME` and the arguments.
    pub fn log(&self) -> Vec<String> {
        fs::read_to_string(self.home.join("workflows.log"))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    /// The project `orda` of the fixtures of `home`, a Git repository on `main`: `ship/add-the-todo-verbs` has a
    /// commit that `main` does not have, and the default branch of the run `...05` is merged into `main`.
    pub fn home_project(&self) -> PathBuf {
        let repo = self.dir("orda");
        self.repo(&repo, "main");
        self.git(&repo, &["branch", "ship/20261110T100005-a1b2c305"]);
        self.git(&repo, &["switch", "-q", "-c", "ship/add-the-todo-verbs"]);
        self.commit(&repo, "add the todo verbs");
        self.git(&repo, &["switch", "-q", "main"]);
        self.write_projects(&serde_json::json!({ "orda": repo }).to_string());
        repo
    }

    /// Writes `projects.json` under `XDG_CONFIG_HOME`, and gives its path.
    pub fn write_projects(&self, text: &str) -> PathBuf {
        write(&self.config, text)
    }

    /// A new directory `name` in the home directory.
    pub fn dir(&self, name: &str) -> PathBuf {
        let dir = self.home.join(name);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Makes `dir` a Git repository with one empty commit on `branch`.
    pub fn repo(&self, dir: &Path, branch: &str) {
        self.git(dir, &["init", "-q", "-b", branch]);
        self.commit(dir, "start");
    }

    /// An empty commit on the branch of `dir`.
    pub fn commit(&self, dir: &Path, message: &str) {
        self.git(
            dir,
            &[
                "-c",
                "user.name=Orda",
                "-c",
                "user.email=orda@example.com",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                message,
            ],
        );
    }

    pub fn git(&self, dir: &Path, args: &[&str]) {
        let status = self
            .env(dir)
            .command("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdin(Stdio::null())
            .status()
            .unwrap();

        assert!(status.success(), "git {args:?}");
    }

    /// The `orda` binary in `cwd`, with the directories of the sandbox and no `HARNESS_PROJECT`.
    pub fn orda(&self, cwd: &Path) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_orda"));
        command
            .current_dir(cwd)
            .env_remove("HARNESS_PROJECT")
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", &self.config)
            .env("XDG_STATE_HOME", &self.state)
            .stdin(Stdio::null());
        command
    }
}

/// Writes `harness/projects.json` in the configuration directory `config`, and gives its path.
pub fn write(config: &Path, text: &str) -> PathBuf {
    let path = config.join("harness").join("projects.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path
}

/// A copy of the fixtures of `home` in the sandbox, for a test that changes them.
pub fn copy(sandbox: &Sandbox) -> PathBuf {
    let copy = sandbox.dir("fixtures");

    for entry in fs::read_dir(fixture("home")).unwrap() {
        let path = entry.unwrap().path();
        fs::copy(&path, copy.join(path.file_name().unwrap())).unwrap();
    }

    copy
}

/// Replaces `from` with `to` in the file `path`, which has `from`.
pub fn replace(path: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains(from), "{from}");
    fs::write(path, text.replace(from, to)).unwrap();
}

/// The path of `tests/fixtures/<path>`.
pub fn fixture(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(path)
}

/// The headings of the screens of `docs/screens.md`.
pub fn headings() -> Vec<String> {
    screens_text()
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .map(String::from)
        .collect()
}

/// The rows of the screen under `## <heading>` of `docs/screens.md`. Each row has the width that the heading gives.
pub fn screen(heading: &str) -> Vec<String> {
    let text = screens_text();
    let title = format!("## {heading}");
    let mut lines = text.lines().skip_while(|line| *line != title);
    assert!(lines.next().is_some(), "no screen {heading}");

    let width: usize = heading
        .rsplit_once('(')
        .and_then(|(_, rest)| rest.strip_suffix(" columns)"))
        .and_then(|width| width.parse().ok())
        .unwrap_or_else(|| panic!("no width in {heading}"));

    let rows: Vec<String> = lines
        .skip_while(|line| *line != "```text")
        .skip(1)
        .take_while(|line| *line != "```")
        .map(String::from)
        .collect();

    assert!(!rows.is_empty(), "{heading} has no rows");

    for row in &rows {
        assert_eq!(row.chars().count(), width, "{heading}: {row:?}");
    }

    rows
}

fn screens_text() -> String {
    fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/screens.md")).unwrap()
}

/// A test terminal of `width` columns and `height` rows.
pub fn terminal(width: u16, height: u16) -> Terminal<TestBackend> {
    let Ok(terminal) = Terminal::new(TestBackend::new(width, height));
    terminal
}

/// Draws the model of `app` in `terminal`.
pub fn draw(terminal: &mut Terminal<TestBackend>, app: &App) {
    let Ok(_) = terminal.draw(|frame| views::draw(frame, app.model()));
}

/// The rows of the model of `app`, drawn in a terminal of `width` columns and `height` rows.
pub fn screen_of(app: &App, width: u16, height: u16) -> Vec<String> {
    let mut terminal = terminal(width, height);
    draw(&mut terminal, app);
    rows(&terminal)
}

/// The rows of the terminal, as text.
pub fn rows(terminal: &Terminal<TestBackend>) -> Vec<String> {
    let buffer = terminal.backend().buffer();

    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect()
        })
        .collect()
}
