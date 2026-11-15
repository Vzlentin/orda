//! The folder of a project, `<state>/orda/projects/<name>/`, with `vault/`, `memory/` and `.workflows/`, and the files
//! `vault/rules.md` and `vault/glossary.md` that Orda writes from the store, on a thread of its own.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use crate::day::Day;
use crate::env::{self, Env};
use crate::model::agent::{Note, Noted};
use crate::model::store::author_name;
use crate::project::{Person, Rule, RuleGroup, Store, Term, grouped};

/// The folders of the folder of a project.
const FOLDERS: [&str; 3] = ["vault", "memory", ".workflows"];

/// The lists of the store that the files of the vault show.
#[derive(Debug)]
pub struct Lists {
    pub persons: Vec<Person>,
    pub rules: Vec<Rule>,
    pub terms: Vec<Term>,
}

impl Lists {
    pub fn of(store: &Store) -> Lists {
        Lists {
            persons: store.persons.clone(),
            rules: store.rules.clone(),
            terms: store.terms.clone(),
        }
    }
}

/// The folder of `project`: `<state>/orda/projects/<project>`.
pub fn directory(env: &Env, project: &str) -> PathBuf {
    env.state().join("orda").join("projects").join(project)
}

/// Makes the folder of `project` and its folders that are missing. It changes nothing in a folder that exists.
pub fn make(env: &Env, project: &str) -> Result<(), String> {
    let directory = directory(env, project);

    FOLDERS.iter().try_for_each(|folder| {
        let path = directory.join(folder);
        fs::create_dir_all(&path).map_err(|error| format!("{}: {error}", path.display()))
    })
}

/// The first line of the files of the vault of `project`, then a blank line.
fn header(project: &str) -> String {
    format!(
        "Orda writes this file from the store of the project {project}. An edit by hand is lost at the next write.\n\n"
    )
}

/// The text of `rules.md` of `project`: the rules that are not retired in their groups, each in ID order, with their
/// value, who said it, the day of their change in UTC and their source. None when no rule is there.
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
            let _ = writeln!(
                text,
                "- **{}**: {} ({}, {}, message {})",
                rule.name,
                rule.value,
                author_name(rule.said_by, &lists.persons),
                Day::of(rule.at),
                rule.source
            );
        }
    }

    Some(text)
}

/// The text of `glossary.md` of `project`: the terms in ID order, with their meaning and the words to avoid. None when
/// no term is there.
pub fn glossary(project: &str, lists: &Lists) -> Option<String> {
    if lists.terms.is_empty() {
        return None;
    }

    let mut text = header(project);
    text.push_str("# Glossary\n\n");

    for term in &lists.terms {
        let _ = write!(text, "- **{}**: {}", term.name, term.meaning);
        if !term.avoid.is_empty() {
            let _ = write!(text, " Avoid: {}.", term.avoid.join(", "));
        }
        text.push('\n');
    }

    Some(text)
}

/// Makes the folder of `project`, then writes `rules.md` and `glossary.md` of its vault from `lists`. It stops at the
/// first error, which has the path.
pub fn write(env: &Env, project: &str, lists: &Lists) -> Result<(), String> {
    make(env, project)?;
    let vault = directory(env, project).join("vault");

    write_file(&vault.join("rules.md"), rules(project, lists).as_deref())?;
    write_file(
        &vault.join("glossary.md"),
        glossary(project, lists).as_deref(),
    )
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

/// A job of the `Writer`.
#[derive(Debug)]
enum Job {
    /// Make the folder of the project.
    Make(String),
    /// Write the files of the vault of the project from the lists.
    Write(String, Lists),
}

/// The thread that makes the folders of the projects and writes their vault files, one job at a time in order, so that
/// an older text never replaces a newer one. Its drop waits for the job that runs, so that no write stops half way.
#[derive(Debug)]
pub struct Writer {
    jobs: Option<Sender<Job>>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    /// Starts the thread, which sends the error of a job to `reports` as a failed note of its project.
    pub fn start<M: From<Noted> + Send + 'static>(env: Env, reports: Sender<M>) -> Writer {
        let (jobs, received) = mpsc::channel();

        let thread = thread::spawn(move || {
            for job in received {
                let (done, project) = match job {
                    Job::Make(project) => (make(&env, &project), project),
                    Job::Write(project, lists) => (write(&env, &project, &lists), project),
                };

                if let Err(error) = done {
                    // The send fails only when the app ended, and then no one waits for the note.
                    let _ = reports.send(M::from(Noted {
                        project,
                        note: Note::Failed(error),
                    }));
                }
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

    /// Writes the files of the vault of `project` from `store` on the thread.
    pub fn write(&self, project: &str, store: &Store) {
        self.send(Job::Write(project.to_owned(), Lists::of(store)));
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
