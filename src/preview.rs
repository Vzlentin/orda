//! The I/O of the map before a run, on threads of their own so that no command blocks a key or a draw: the workflows
//! of the new screen, the temporary folder of a map and its read, and the start of `R` in that folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};

use crate::env::{self, Env};
use crate::model::Project;
use crate::model::preview::{Plan, Roles, Table};
use crate::projects::MAIN;
use crate::workflows;

/// The workflows of `outline` in the directory of a project, or the error of the read.
#[derive(Debug)]
pub struct Outlined {
    pub project: String,
    pub workflows: Result<Vec<String>, String>,
}

/// The read of the map before a run `id`: its temporary folder and what it shows, or its error.
#[derive(Debug)]
pub struct Previewed {
    pub project: String,
    pub id: u64,
    pub read: Result<(Arc<Folder>, Plan), String>,
}

/// The end of the start of `R` of the map before a run `id`: nothing for a run that started, else its error.
#[derive(Debug)]
pub struct Ran {
    pub project: String,
    pub id: u64,
    pub started: Result<(), String>,
}

/// A temporary folder of a map before a run, which goes when the last holder drops it.
#[derive(Debug)]
pub struct Folder {
    pub path: PathBuf,
}

impl Folder {
    /// A new folder in the temporary directory, with a copy of the saved folder `$XDG_STATE_HOME/orda/.workflows` as its
    /// `.workflows` when it exists.
    fn make(env: &Env) -> Result<Folder, String> {
        let path = env.temp.join(env::unique());
        fs::create_dir(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let folder = Folder { path };
        let saved = env.state().join("orda").join(WORKFLOWS);

        if saved.is_dir() {
            copy(&saved, &folder.path.join(WORKFLOWS))
                .map_err(|error| format!("{}: {error}", saved.display()))?;
        }

        Ok(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // A folder that is already gone needs nothing.
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// The folder of the scripts, the prompts and the models of the roles, where workflows reads them.
const WORKFLOWS: &str = ".workflows";

/// Copies the directory `from` and what it holds to `to`.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;

    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());

        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }

    Ok(())
}

/// Reads the workflows of `outline` in the directory of `project` on a thread, and sends them to `sender`.
pub fn list<M: From<Outlined> + Send + 'static>(env: Env, project: Project, sender: Sender<M>) {
    thread::spawn(move || {
        let workflows = workflows::outline(&env, &project, &project.dir)
            .map(|outlines| {
                outlines
                    .into_iter()
                    .map(|outline| outline.workflow)
                    .collect()
            })
            .map_err(|error| error.to_string());
        // The send fails only when the app ended, and then no one waits for the read.
        let _ = sender.send(M::from(Outlined {
            project: project.name,
            workflows,
        }));
    });
}

/// Reads the map before a run `id` of `workflow` on a thread: it makes its folder, and reads `outline` and the usage of
/// the workflow in it, and the tables of the models of the roles. It sends the read to `sender`.
pub fn read<M: From<Previewed> + Send + 'static>(
    env: Env,
    project: Project,
    id: u64,
    workflow: String,
    sender: Sender<M>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let read = plan(&env, &project, &workflow);
        // The send fails only when the app ended, and then the folder goes with the message.
        let _ = sender.send(M::from(Previewed {
            project: project.name,
            id,
            read,
        }));
    })
}

/// The folder of a map before a run of `workflow`, and what the map shows.
fn plan(env: &Env, project: &Project, workflow: &str) -> Result<(Arc<Folder>, Plan), String> {
    let folder = Folder::make(env)?;
    let outlines =
        workflows::outline(env, project, &folder.path).map_err(|error| error.to_string())?;
    let usage = workflows::usage(env, project, &folder.path, workflow)
        .map_err(|error| error.to_string())?;
    let roles = Roles(vec![
        table(&folder.path.join(WORKFLOWS).join("agents.json"))?,
        table(&env.config().join("workflows").join("agents.json"))?,
    ]);
    let dir = (project.name != MAIN).then(|| project.dir.clone());
    let repo = dir
        .as_deref()
        .filter(|_| usage.repo)
        .map(|dir| shown(env, dir));

    Ok((
        Arc::new(folder),
        Plan {
            outlines,
            usage,
            roles,
            dir,
            repo,
        },
    ))
}

/// The table of the models of the roles in the file `path`. A missing file is an empty table.
fn table(path: &Path) -> Result<Table, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Table::new()),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };

    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// `dir` as the user reads it: with `~` for the home directory.
fn shown(env: &Env, dir: &Path) -> String {
    match dir.strip_prefix(&env.home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => dir.display().to_string(),
    }
}

/// Starts `workflows <args>` in `folder` on a thread, and sends its end to `sender`. The thread holds the folder until
/// the command returns.
pub fn run<M: From<Ran> + Send + 'static>(
    env: Env,
    project: Project,
    id: u64,
    folder: Arc<Folder>,
    args: Vec<String>,
    sender: Sender<M>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let started = match workflows::start(&env, &project, &folder.path, &args) {
            Ok(outcome) if outcome.status == "started" => Ok(()),
            Ok(outcome) => Err(outcome
                .error
                .unwrap_or_else(|| format!("The run {} is {}", outcome.run_id, outcome.status))),
            Err(error) => Err(error.to_string()),
        };
        drop(folder);
        // The send fails only when the app ended, and then no one waits for the start.
        let _ = sender.send(M::from(Ran {
            project: project.name,
            id,
            started,
        }));
    })
}
