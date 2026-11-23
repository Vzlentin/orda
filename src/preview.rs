//! The I/O of the map before a run, on threads of their own so that no command blocks a key or a draw: the workflows
//! of the new screen, the temporary folder of a map and its read, and the start of `R` in that folder, after the add of
//! a typed work item to the store or the read of the text of a contract, and the drop of that typed work item when the
//! start fails.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};

use crate::env::{self, Env};
use crate::host;
use crate::hosts::MAIN;
use crate::model::HarnessHost;
use crate::model::chain::CHAIN;
use crate::model::preview::{self, Launch, Plan, Roles, Script, Table, Work};
use crate::project::ItemEnd;
use crate::workflows;

/// The scripts of `outline` in the directory of a host, or the error of the read.
#[derive(Debug)]
pub struct Outlined {
    pub project: String,
    pub scripts: Result<Vec<Script>, String>,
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

/// Reads the scripts of `outline` in the directory of `harness_host` on a thread, and sends them to `sender`.
pub fn list<M: From<Outlined> + Send + 'static>(
    env: Env,
    harness_host: HarnessHost,
    sender: Sender<M>,
) {
    thread::spawn(move || {
        let scripts = workflows::outline(&env, &harness_host, &harness_host.dir)
            .map_err(|error| error.to_string());
        // The send fails only when the app ended, and then no one waits for the read.
        let _ = sender.send(M::from(Outlined {
            project: harness_host.name,
            scripts,
        }));
    });
}

/// Reads the map before a run `id` of `workflow`, or the empty map of `custom`, on a thread: it makes its folder, and
/// reads `outline` and the tables of the models of the roles in it. It sends the read to `sender`.
pub fn read<M: From<Previewed> + Send + 'static>(
    env: Env,
    harness_host: HarnessHost,
    id: u64,
    workflow: Option<String>,
    sender: Sender<M>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let read = plan(&env, &harness_host, workflow);
        // The send fails only when the app ended, and then the folder goes with the message.
        let _ = sender.send(M::from(Previewed {
            project: harness_host.name,
            id,
            read,
        }));
    })
}

/// The folder of a map before a run of `workflow`, or of the empty map of `custom`, and what the map shows. The read
/// fails when `outline` does not give `workflow`, or gives the error of its meta. The error of the meta of another
/// workflow shows only when the chain needs that meta.
fn plan(
    env: &Env,
    harness_host: &HarnessHost,
    workflow: Option<String>,
) -> Result<(Arc<Folder>, Plan), String> {
    let folder = Folder::make(env)?;
    let scripts =
        workflows::outline(env, harness_host, &folder.path).map_err(|error| error.to_string())?;

    if let Some(workflow) = &workflow {
        preview::outline_of(&scripts, workflow)?;
    }
    let roles = roles(env, &folder.path.join(WORKFLOWS))?;
    let dir = (harness_host.name != MAIN).then(|| harness_host.dir.clone());
    let shown = dir.as_deref().map(|dir| shown(env, dir));

    Ok((
        Arc::new(folder),
        Plan {
            scripts,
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

/// Starts the command of `launch` on a thread: adds a typed work item to the store, after a start of the host when no
/// host listens, or reads the text of its contract with `projects parley show`, with no blank at its end. Then it runs
/// `workflows <args>` in `folder` with `--serves` and the ID of the work item, and the work item on its stdin, and sends
/// its end to `sender`. An add or a read that fails ends the start with its error line. A start that fails after the
/// add of a typed work item drops that work item, and a drop that fails adds its error after the error of the start.
/// The thread holds the folder until the command returns.
pub fn run<M: From<Ran> + Send + 'static>(
    env: Env,
    harness_host: HarnessHost,
    folder: Arc<Folder>,
    launch: Launch,
    sender: Sender<M>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let typed = matches!(launch.work, Work::Typed(_));
        let item = match &launch.work {
            Work::Typed(text) => host::hosted(&env, &harness_host.name, || {
                host::store::add_item(&env, &harness_host.name, text.trim())
            })
            .map(|item| (item.id, text.trim().to_owned())),
            Work::Item {
                id,
                contract: Some(slug),
                ..
            } => host::parley_show(&env, &harness_host.name, slug)
                .map(|text| (*id, text.trim_end().to_owned())),
            Work::Item { id, title, .. } => Ok((*id, title.trim().to_owned())),
        };
        let started = item.and_then(|(id, item)| {
            let started =
                workflows::start(&env, &harness_host, &folder.path, &launch.with(id), &item)
                    .map_err(|error| error.to_string())
                    .and_then(|outcome| outcome.started());
            match started {
                Err(error) if typed => {
                    match host::store::set_item(&env, &harness_host.name, id, ItemEnd::Dropped) {
                        Ok(_) => Err(error),
                        Err(drop) => Err(format!("{error}; {drop}")),
                    }
                }
                started => started,
            }
        });
        drop(folder);
        // The send fails only when the app ended, and then no one waits for the start.
        let _ = sender.send(M::from(Ran {
            project: harness_host.name,
            id: launch.id,
            started,
        }));
    })
}
