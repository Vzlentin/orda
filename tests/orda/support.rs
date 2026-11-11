//! The sandbox, the Git repositories and the screens that the tests share.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use orda::app::App;
use orda::env::Env;
use orda::views;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use tempfile::TempDir;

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

    /// The environment of a process in `cwd`, with no `HARNESS_PROJECT`.
    pub fn env(&self, cwd: &Path) -> Env {
        Env {
            home: self.home.clone(),
            config_home: Some(self.config.clone()),
            harness_project: None,
            cwd: cwd.to_owned(),
        }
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
                "start",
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
