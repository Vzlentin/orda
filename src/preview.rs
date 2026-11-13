//! The I/O of the map before a run, on threads of their own so that no command blocks a key or a draw: the workflows
//! of the new screen, the temporary folder of a map and its read, and the start of `R` in that folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};

use crate::env::{self, Env};
use crate::meta;
use crate::model::Project;
use crate::model::chain::CHAIN;
use crate::model::preview::{Help, Plan, Roles, Table};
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

/// The end of the start of `R` of the map before a run `id`: the run ID of a run that started, else its error.
#[derive(Debug)]
pub struct Ran {
    pub project: String,
    pub id: u64,
    pub started: Result<String, String>,
}

/// A temporary folder of a map before a run, which goes when the last holder drops it.
#[derive(Debug)]
pub struct Folder {
    pub path: PathBuf,
}

impl Folder {
    /// A new folder in the temporary directory, with a copy of the saved folder as its `.workflows` when it exists.
    fn make(env: &Env) -> Result<Folder, String> {
        let path = env.temp.join(env::unique());
        fs::create_dir(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let folder = Folder { path };
        let saved = saved(env);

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
pub const WORKFLOWS: &str = ".workflows";

/// The saved folder, `$XDG_STATE_HOME/orda/.workflows`, which each map before a run copies, and where `s` saves.
pub fn saved(env: &Env) -> PathBuf {
    env.state().join("orda").join(WORKFLOWS)
}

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

/// Reads the map before a run `id` of `workflow`, or the empty map of `custom`, on a thread: it makes its folder, and
/// reads `outline` and the usage of the workflow in it, the meta of the workflows, and the tables of the models of the
/// roles. It sends the read to `sender`.
pub fn read<M: From<Previewed> + Send + 'static>(
    env: Env,
    project: Project,
    id: u64,
    workflow: Option<String>,
    sender: Sender<M>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let read = plan(&env, &project, workflow);
        // The send fails only when the app ended, and then the folder goes with the message.
        let _ = sender.send(M::from(Previewed {
            project: project.name,
            id,
            read,
        }));
    })
}

/// The folder of a map before a run of `workflow`, or of the empty map of `custom`, and what the map shows. The read of
/// the meta of a workflow that fails keeps its error, which shows only when the chain needs that meta.
fn plan(
    env: &Env,
    project: &Project,
    workflow: Option<String>,
) -> Result<(Arc<Folder>, Plan), String> {
    let folder = Folder::make(env)?;
    let outlines =
        workflows::outline(env, project, &folder.path).map_err(|error| error.to_string())?;
    let help = match workflow {
        Some(workflow) => Some(Help {
            usage: workflows::usage(env, project, &folder.path, &workflow)
                .map_err(|error| error.to_string())?,
            workflow,
        }),
        None => None,
    };
    let metas = outlines
        .iter()
        .map(|outline| outline.workflow.as_str())
        .chain(help.as_ref().map(|help| help.workflow.as_str()))
        .map(|workflow| (workflow.to_owned(), meta::read(env, &folder.path, workflow)))
        .collect();
    let roles = roles(env, &folder.path.join(WORKFLOWS))?;
    let dir = (project.name != MAIN).then(|| project.dir.clone());
    let shown = dir.as_deref().map(|dir| shown(env, dir));

    Ok((
        Arc::new(folder),
        Plan {
            outlines,
            help,
            metas,
            roles,
            dir,
            shown,
        },
    ))
}

/// The tables of the models of the roles: of the folder `workflows`, then of the user.
pub fn roles(env: &Env, workflows: &Path) -> Result<Roles, String> {
    Ok(Roles {
        folder: table(&workflows.join("agents.json"))?,
        user: table(&env.config().join("workflows").join("agents.json"))?,
    })
}

/// The table of the models of the roles in the file `path`. A missing file is an empty table.
fn table(path: &Path) -> Result<Table, String> {
    match read_optional(path)? {
        Some(text) => {
            serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
        }
        None => Ok(Table::new()),
    }
}

/// The text of the file `path`, or none when it is missing.
pub fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// Makes the folder of `path` when it is missing, then runs `write` on `path`. An error is `<path>: <error>`.
pub fn write_file(path: &Path, write: impl FnOnce(&Path) -> io::Result<()>) -> Result<(), String> {
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| write(path))
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// `dir` as the user reads it: with `~` for the home directory.
fn shown(env: &Env, dir: &Path) -> String {
    match dir.strip_prefix(&env.home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => dir.display().to_string(),
    }
}

/// Writes `script` as the script of the chain of `folder`, `.workflows/scripts/chain.js`, or removes that file when
/// `script` is none.
pub fn write_chain(folder: &Folder, script: Option<&str>) -> Result<(), String> {
    let path = folder
        .path
        .join(WORKFLOWS)
        .join("scripts")
        .join(format!("{CHAIN}.js"));

    match script {
        Some(script) => write_file(&path, |path| fs::write(path, script)),
        None => match fs::remove_file(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            done => done.map_err(|error| format!("{}: {error}", path.display())),
        },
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
            Ok(outcome) if outcome.status == "started" => Ok(outcome.run_id),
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
