//! The folder of a project, `<state>/orda/projects/<name>/`, with `vault/`, `memory/` and `.workflows/`, the reads of
//! the names of the notes of the vault, of its index and of a note, the make of the note of a person, the check of the
//! structure of the vault on a thread of its own, the file `vault/rules.md` that Orda writes from the store, and the
//! local Git repository of the folder and its commits, on a thread of its own.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use crate::day::Day;
use crate::env::{self, Env};
use crate::model::agent::{Note, Noted};
use crate::model::store::author_name;
use crate::model::wiki::NoteText;
use crate::model::wiki::structure::{Break, INDEX, breaks};
use crate::project::{Person, Rule, RuleGroup, Store, grouped};

/// The folders of the folder of a project.
const FOLDERS: [&str; 3] = ["vault", "memory", ".workflows"];

/// The lists of the store that `rules.md` shows.
#[derive(Debug)]
pub struct Lists {
    pub persons: Vec<Person>,
    pub rules: Vec<Rule>,
}

impl Lists {
    pub fn of(store: &Store) -> Lists {
        Lists {
            persons: store.persons.clone(),
            rules: store.rules.clone(),
        }
    }
}

/// The folder of `project`: `<state>/orda/projects/<project>`.
pub fn directory(env: &Env, project: &str) -> PathBuf {
    env.state().join("orda").join("projects").join(project)
}

/// The vault of `project`: the folder `vault` of its folder.
pub fn folder(env: &Env, project: &str) -> PathBuf {
    directory(env, project).join("vault")
}

/// The names of the notes of the vault of `project`: the paths of its `.md` files under `vault/`, in its subfolders
/// too, with no `.md`, sorted. It skips each file and folder whose name starts with `.`. A vault that is not there has
/// no note. Its error has the path.
pub fn notes(env: &Env, project: &str) -> Result<Vec<String>, String> {
    let found = walk(&folder(env, project))?;

    Ok(found.into_iter().map(|found| found.name).collect())
}

/// A note of the vault as the walk finds it: its name, its length and the time of its last change, which change when
/// the note changes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Found {
    name: String,
    len: u64,
    modified: Option<SystemTime>,
}

/// The notes of the folder `vault`, as `notes` says, sorted by name.
fn walk(vault: &Path) -> Result<Vec<Found>, String> {
    let mut found = Vec::new();
    let mut folders = vec![vault.to_owned()];

    while let Some(folder) = folders.pop() {
        let failed = |error: io::Error| format!("{}: {error}", folder.display());
        let entries = match fs::read_dir(&folder) {
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            entries => entries.map_err(failed)?,
        };

        for entry in entries {
            let entry = entry.map_err(failed)?;
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if entry.file_type().map_err(failed)?.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "md")
                && let Ok(name) = path.with_extension("").strip_prefix(vault)
            {
                let metadata = entry.metadata().map_err(failed)?;
                found.push(Found {
                    name: name.to_string_lossy().into_owned(),
                    len: metadata.len(),
                    modified: metadata.modified().ok(),
                });
            }
        }
    }

    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

/// The time between two looks at the notes of the vault by the check of its structure.
const POLL: Duration = Duration::from_secs(1);

/// The notes of the vault of a project that break its structure, and the description of each note by its name, after
/// a check.
#[derive(Debug)]
pub struct Checked {
    pub project: String,
    pub breaks: Vec<Break>,
    pub descriptions: BTreeMap<String, String>,
}

/// The thread that checks the structure of the vault of one project. It ends with its `Checker`.
#[derive(Debug)]
pub struct Checker {
    /// Its drop ends the wait before the next look.
    _stop: Sender<()>,
}

/// Starts the check of the structure of the vault of `project`, which sends each result to `reports`. It looks at the
/// names, the lengths and the times of the notes every `POLL`, and at the start and after each change, it reads every
/// note and sends the notes that break the structure, with the description of each note. An error of a read skips that
/// look.
pub fn check<M: From<Checked> + Send + 'static>(
    env: Env,
    project: String,
    reports: Sender<M>,
) -> Checker {
    let (stop, stopped) = mpsc::channel::<()>();

    thread::spawn(move || {
        let vault = folder(&env, &project);
        let mut last = None;

        loop {
            if let Ok(found) = walk(&vault)
                && last.as_ref() != Some(&found)
                && let Ok(notes) = found
                    .iter()
                    .map(|note| Ok((note.name.clone(), read(&env, &project, &note.name)?)))
                    .collect::<Result<Vec<_>, String>>()
            {
                last = Some(found);
                let checked = Checked {
                    project: project.clone(),
                    breaks: breaks(&notes),
                    descriptions: notes
                        .iter()
                        .filter_map(|(name, text)| {
                            Some((name.clone(), NoteText::read(text).description?))
                        })
                        .collect(),
                };
                if reports.send(M::from(checked)).is_err() {
                    return;
                }
            }

            match stopped.recv_timeout(POLL) {
                Err(RecvTimeoutError::Timeout) => {}
                Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });

    Checker { _stop: stop }
}

/// The names of the notes of the vault of `project`, as `notes` gives them, and the text of its index, when it has
/// one. Its error has the path.
pub fn listing(env: &Env, project: &str) -> Result<(Vec<String>, Option<String>), String> {
    let notes = notes(env, project)?;
    let index = match notes.iter().any(|note| note == INDEX) {
        true => Some(read(env, project, INDEX)?),
        false => None,
    };

    Ok((notes, index))
}

/// The text of the note `name` of the vault of `project`, the file `vault/<name>.md`. Its error has the path.
pub fn read(env: &Env, project: &str, name: &str) -> Result<String, String> {
    let file = note_path(env, project, name);

    fs::read_to_string(&file).map_err(|error| format!("{}: {error}", file.display()))
}

/// The text of the note `name` of the vault of `project`, as `read` gives it, or none when the vault does not have it.
pub fn read_optional(env: &Env, project: &str, name: &str) -> Result<Option<String>, String> {
    let file = note_path(env, project, name);

    match fs::read_to_string(&file) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", file.display())),
    }
}

/// The file of the note `name` of the vault of `project`: `vault/<name>.md`.
pub fn note_path(env: &Env, project: &str, name: &str) -> PathBuf {
    folder(env, project).join(format!("{name}.md"))
}

/// Makes the note `name` of the vault of `project` with `text`, and its folders, when the vault does not have it. It
/// never writes a note that exists. It gives the path of the note, and its error has the path.
pub fn make_note(env: &Env, project: &str, name: &str, text: &str) -> Result<PathBuf, String> {
    let file = note_path(env, project, name);
    let failed = |error: io::Error| format!("{}: {error}", file.display());

    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    match OpenOptions::new().write(true).create_new(true).open(&file) {
        Ok(mut new) => new.write_all(text.as_bytes()).map_err(failed)?,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(failed(error)),
    }

    Ok(file)
}

/// Makes the folder of `project` and its folders that are missing. It changes nothing in a folder that exists.
pub fn make(env: &Env, project: &str) -> Result<(), String> {
    let directory = directory(env, project);

    FOLDERS.iter().try_for_each(|folder| {
        let path = directory.join(folder);
        fs::create_dir_all(&path).map_err(|error| format!("{}: {error}", path.display()))
    })
}

/// The first line of `rules.md` of `project`, then a blank line.
fn header(project: &str) -> String {
    format!(
        "Orda writes this file from the store of the project {project}. An edit by hand is lost at the next write.\n\n"
    )
}

/// The text of `rules.md` of `project`: the rules that are not retired in their groups, each in ID order, with their
/// value, who said it, the day of their change in UTC and their source, when they have one. None when no rule is there.
pub fn rules(project: &str, lists: &Lists) -> Option<String> {
    let rules = grouped(&lists.rules);
    if rules.is_empty() {
        return None;
    }

    let mut text = header(project);
    text.push_str("# Rules\n");

    for chunk in rules.chunk_by(|a, b| a.0 == b.0) {
        let heading = match chunk[0].0 {
            RuleGroup::DecidedConduct => "Decided conduct",
            RuleGroup::DecidedDomain => "Decided domain",
            RuleGroup::DecidedUnknown => "Decided other",
            RuleGroup::Open => "Open",
        };
        let _ = write!(text, "\n## {heading}\n\n");

        for (_, rule) in chunk {
            let _ = write!(
                text,
                "- **{}**: {} ({}, {}",
                rule.name,
                rule.value,
                author_name(rule.said_by, &lists.persons),
                Day::of(rule.at),
            );
            if let Some(source) = rule.source {
                let _ = write!(text, ", message {source}");
            }
            text.push_str(")\n");
        }
    }

    Some(text)
}

/// Makes the folder of `project`, then writes `rules.md` of its vault from `lists`. Its error has the path.
pub fn write(env: &Env, project: &str, lists: &Lists) -> Result<(), String> {
    make(env, project)?;
    let vault = folder(env, project);

    write_file(&vault.join("rules.md"), rules(project, lists).as_deref())
}

/// Writes `text` to `path` whole and read-only, through a temporary file of its folder that it renames, unless the
/// file has that text. With no text, it removes the file, if there is one.
fn write_file(path: &Path, text: Option<&str>) -> Result<(), String> {
    let failed = |error: io::Error| format!("{}: {error}", path.display());

    let Some(text) = text else {
        return match fs::remove_file(path) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(failed(error)),
            Ok(()) | Err(_) => Ok(()),
        };
    };
    if fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }

    let name = path
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();
    let temp = path.with_file_name(format!(".{name}.{}.tmp", env::unique()));
    let written = write_read_only(&temp, text).and_then(|()| fs::rename(&temp, path));

    if written.is_err() {
        // The temporary file may not exist, and then there is nothing to remove.
        let _ = fs::remove_file(&temp);
    }
    written.map_err(failed)
}

/// Writes `text` to the new file `path`, and makes it read-only.
fn write_read_only(path: &Path, text: &str) -> io::Result<()> {
    fs::write(path, text)?;
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(path, permissions)
}

/// The `git` command with `args` in the folder `directory`, with the identity of Orda and no hook or signature, so
/// that it does not depend on the Git config of the machine, and with no `GIT_*` variable of Orda, such as the
/// `GIT_DIR` of a hook, so that it acts only on the repository of `directory`.
fn git(env: &Env, directory: &Path, args: &[&str]) -> Command {
    let mut command = env.command("git");
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    command
        .current_dir(directory)
        .args(["-c", "user.name=orda", "-c", "user.email=orda@localhost"])
        .args(["-c", "commit.gpgsign=false"])
        .args(["-c", "core.hooksPath=/dev/null"])
        .args(args);
    command
}

/// Makes the folder of `project` a Git repository when it has no `.git`, checks its files with `git status
/// --porcelain`, and when a file changed, stages each change and commits the staged files with their lines of `git
/// status --porcelain` as the message. It commits nothing when no file changed, except the empty root commit `init`
/// after an init. Its error is the error line of the `git` command that failed, such as `git init: <error>` when `git`
/// does not start.
pub fn commit(env: &Env, project: &str) -> Result<(), String> {
    let directory = directory(env, project);
    let run = |args: &[&str], label: &str| env::run(git(env, &directory, args), label);

    let init = !directory.join(".git").exists();
    if init {
        run(&["init", "-q"], "git init")?;
    }

    // `--untracked-files` overrides the config, which can hide the new files.
    let changed = !run(
        &["status", "--porcelain", "--untracked-files=all"],
        "git status",
    )?
    .is_empty();
    let staged = if changed {
        run(&["add", "-A"], "git add")?;
        // Another writer can change a file after `git add`: the message names only the staged files.
        let status = run(
            &["status", "--porcelain", "--untracked-files=no"],
            "git status",
        )?;
        String::from_utf8_lossy(&status)
            .lines()
            .filter(|line| !line.starts_with(' '))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        String::new()
    };

    if !staged.is_empty() {
        run(&["commit", "-q", "-m", &staged], "git commit")?;
    } else if init {
        run(
            &["commit", "-q", "--allow-empty", "-m", "init"],
            "git commit",
        )?;
    }

    Ok(())
}

/// The end of a Git step of the folder of `project`: its error, or none when it succeeded.
#[derive(Debug)]
pub struct Tracked {
    pub project: String,
    pub error: Option<String>,
}

/// A job of the `Writer`.
#[derive(Debug)]
enum Job {
    /// Make the folder of the project.
    Make(String),
    /// Write `rules.md` of the vault of the project from the lists.
    Write(String, Lists),
    /// Commit the changes of the folder of the project.
    Commit(String),
}

/// The thread that makes the folders of the projects, writes their `rules.md` and commits their changes, one job at a
/// time in order, so that an older text never replaces a newer one. Its drop waits for the job that runs, so that no
/// write stops half way.
#[derive(Debug)]
pub struct Writer {
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    /// Starts the thread, which sends the error of a make or a write to `reports` as a failed note of its project.
    /// After each make or write that succeeds, and for each commit job, it commits the changes of the folder, and sends
    /// the end of the Git step to `reports`.
    pub fn start<M: From<Noted> + From<Tracked> + Send + 'static>(
        env: Env,
        reports: Sender<M>,
    ) -> Writer {
        let (jobs, received) = mpsc::channel();

        let thread = thread::spawn(move || {
            for job in received {
                let (done, project) = match job {
                    Job::Make(project) => (make(&env, &project), project),
                    Job::Write(project, lists) => (write(&env, &project, &lists), project),
                    Job::Commit(project) => (Ok(()), project),
                };

                // The send fails only when the app ended, and then no one waits for the report.
                let _ = match done {
                    Ok(()) => {
                        let error = commit(&env, &project).err();
                        reports.send(M::from(Tracked { project, error }))
                    }
                    Err(error) => reports.send(M::from(Noted {
                        project,
                        note: Note::Failed(error),
                    })),
                };
            }
        });

        Writer {
            jobs: Some(jobs),
            thread: Some(thread),
        }
    }

    /// Makes the folder of `project` on the thread.
    pub fn make(&self, project: &str) {
        self.send(Job::Make(project.to_owned()));
    }

    /// Writes `rules.md` of the vault of `project` from `store` on the thread.
    pub fn write(&self, project: &str, store: &Store) {
        self.send(Job::Write(project.to_owned(), Lists::of(store)));
    }

    /// Commits the changes of the folder of `project` on the thread.
    pub fn commit(&self, project: &str) {
        self.send(Job::Commit(project.to_owned()));
    }

    fn send(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            // The send fails only when the thread panicked, and then no job can run.
            let _ = jobs.send(job);
        }
    }
}

impl Drop for Writer {
    /// Ends the jobs, then waits for the thread to do those that it has.
    fn drop(&mut self) {
        self.jobs = None;

        if let Some(thread) = self.thread.take() {
            // A thread that panicked has nothing more to write.
            let _ = thread.join();
        }
    }
}
