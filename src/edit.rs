//! The I/O of the changes of a map before a run: the table of the models of the roles of its folder, the editor of a
//! prompt or a script of its folder, copied from the package of workflows when no folder has it, in the terminal of Orda
//! or in an hc terminal beside it, the read of a changed script, and the save of the changes into the saved folder.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Weak};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::env::{self, Env, Program};
use crate::model::Project;
use crate::model::agent::{Note, Noted};
use crate::model::edit::{Changes, Part};
use crate::model::preview::{Fields, Script};
use crate::preview::{self, Folder, WORKFLOWS};
use crate::{hc, workflows};

/// The wait between two reads of a file that the editor of an hc terminal has open.
const POLL: Duration = Duration::from_millis(200);

/// The file of the table of the models of the roles in a `.workflows` folder.
const AGENTS: &str = "agents.json";

/// What a change of `part` in the folder of the map before a run `id` gives: for a script, its new entry of `outline`.
#[derive(Debug)]
pub struct Edited {
    pub project: String,
    pub id: u64,
    pub part: Part,
    pub read: Result<Option<Script>, String>,
}

/// The table of the file `path` as JSON, with the order of its keys. A missing file is an empty table.
fn read_table(path: &Path) -> Result<Map<String, Value>, String> {
    let Some(text) = preview::read_optional(path)? else {
        return Ok(Map::new());
    };

    match serde_json::from_str(&text) {
        Ok(Value::Object(table)) => Ok(table),
        Ok(_) => Err(format!("{}: not an object", path.display())),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// Writes `table` to the file `path` as pretty JSON, and makes its folder when it is missing.
fn write_table(path: &Path, table: Map<String, Value>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&Value::Object(table)).unwrap_or_default();

    preview::write_file(path, |path| fs::write(path, format!("{text}\n")))
}

/// Sets the entry of `role` in the table of `folder` to `fields`, and keeps the other entries.
pub fn write_role(folder: &Folder, role: &str, fields: &Fields) -> Result<(), String> {
    let path = folder.path.join(WORKFLOWS).join(AGENTS);
    let mut table = read_table(&path)?;
    table.insert(
        role.to_owned(),
        json!({ "model": fields.model, "thinking": fields.thinking }),
    );

    write_table(&path, table)
}

/// The folder of the package of `workflows`: the parent of the parent of the real path of the last word of its command
/// line, such as `<package>/dist/cli.js` or `<package>/src/cli.ts`. A word with no `/` is found on the `PATH` of `env`,
/// such as the link `bin/workflows` to `<package>/dist/cli.js`.
pub fn package(env: &Env) -> Option<PathBuf> {
    let last = env.workflows.args.last().unwrap_or(&env.workflows.name);
    let path = if last.contains('/') {
        PathBuf::from(last)
    } else {
        std::env::split_paths(env.path.as_ref()?)
            .map(|dir| dir.join(last))
            .find(|path| path.is_file())?
    };
    let real = fs::canonicalize(path).ok()?;

    Some(real.parent()?.parent()?.to_path_buf())
}

/// The path of `part` in `folder`, to open in the editor: the copy of the folder, else a copy from the saved folder,
/// else from the package of workflows. None when no folder has it.
pub fn prepare(env: &Env, folder: &Folder, part: &Part) -> Result<Option<PathBuf>, String> {
    let path = folder.path.join(WORKFLOWS).join(part.path());

    if path.is_file() {
        return Ok(Some(path));
    }
    let sources = [
        Some(preview::saved(env)),
        package(env).map(|package| package.join("workflows")),
    ];
    let Some(source) = sources
        .into_iter()
        .flatten()
        .map(|dir| dir.join(part.path()))
        .find(|source| source.is_file())
    else {
        return Ok(None);
    };

    preview::write_file(&path, |path| fs::copy(&source, path).map(drop))?;

    Ok(Some(path))
}

/// Runs the editor on `path` in the terminal of Orda, in `folder`, and gives whether the file changed. The exit status
/// of the editor is not read.
pub fn here(env: &Env, editor: &Program, folder: &Path, path: &Path) -> Result<bool, String> {
    let before = fs::read(path).ok();

    env::spawn(
        env.command(&editor.name)
            .args(&editor.args)
            .arg(path)
            .current_dir(folder),
    )
    .and_then(|mut child| child.wait())
    .map_err(|error| format!("{}: {error}", editor.name))?;

    Ok(fs::read(path).is_ok_and(|after| Some(after) != before))
}

/// The hint when `EDITOR` is not set.
pub const UNSET: &str = "EDITOR is not set";

/// A file of the folder of the map before a run `id` that the editor opens: its part, and its path.
#[derive(Clone, Debug)]
pub struct File {
    pub id: u64,
    pub part: Part,
    pub path: PathBuf,
}

/// The editor of an hc terminal: the editor, and the ID of the hc terminal of Orda.
#[derive(Clone, Debug)]
pub struct Beside {
    pub editor: Program,
    pub terminal: String,
}

/// Runs the editor on `path` in a new hc terminal beside Orda, in `folder`, on a thread of its own, and sends its error
/// as a note.
pub fn beside<M: From<Noted> + Send + 'static>(
    env: Env,
    project: String,
    beside: Beside,
    folder: PathBuf,
    path: PathBuf,
    sender: Sender<M>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        if let Err(error) = open_beside(&env, &beside, &folder, &path) {
            // The send fails only when the app ended, and then no one waits for the note.
            let _ = sender.send(M::from(Noted {
                project,
                note: Note::Failed(error),
            }));
        }
    })
}

/// Reads `file` every 200 ms on a thread of its own while the folder lives, and sends each change with the new entry of
/// `outline` of a script. A missing file is no change. The thread holds the folder only while it reads a change.
pub fn poll<M: From<Edited> + Send + 'static>(
    env: Env,
    project: Project,
    folder: Weak<Folder>,
    file: File,
    sender: Sender<M>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let File { id, part, path } = file;
        let mut before = fs::read(&path).ok();

        loop {
            thread::sleep(POLL);
            let Some(folder) = folder.upgrade() else {
                return;
            };
            let Ok(now) = fs::read(&path) else {
                continue;
            };
            if before.as_ref() == Some(&now) {
                continue;
            }
            before = Some(now);
            let read = reread(&env, &project, &folder.path, &part);
            drop(folder);
            let edited = Edited {
                project: project.name.clone(),
                id,
                part: part.clone(),
                read,
            };

            if sender.send(M::from(edited)).is_err() {
                return;
            }
        }
    })
}

/// `hc run --bg --rm --no-parent --cwd <folder> --label herdr.space=<space> --label herdr.tab=<tab> -- <editor>
/// <path>`.
fn open_beside(env: &Env, beside: &Beside, folder: &Path, path: &Path) -> Result<(), String> {
    let Beside { editor, terminal } = beside;
    let mut args: Vec<String> = ["run", "--bg", "--rm", "--no-parent", "--cwd"]
        .map(String::from)
        .into();
    args.push(folder.display().to_string());
    args.extend(hc::labels(env, terminal)?);
    args.push("--".to_owned());
    args.push(editor.name.clone());
    args.extend(editor.args.iter().cloned());
    args.push(path.display().to_string());

    hc::run(env, &args).map(|_| ())
}

/// What a change of `part` in `folder` gives: for a script, its entry of `workflows outline <workflow> --json`.
fn reread(
    env: &Env,
    project: &Project,
    folder: &Path,
    part: &Part,
) -> Result<Option<Script>, String> {
    match part {
        Part::Prompt(_) => Ok(None),
        Part::Script(workflow) => workflows::outline_of(env, project, folder, workflow)
            .map(Some)
            .map_err(|error| error.to_string()),
    }
}

/// Reads what the change of `part` in `folder` gives on a thread, and sends it to `sender`. The thread holds the folder
/// until the read ends.
pub fn changed<M: From<Edited> + Send + 'static>(
    env: Env,
    project: Project,
    id: u64,
    folder: Arc<Folder>,
    part: Part,
    sender: Sender<M>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let read = reread(&env, &project, &folder.path, &part);
        drop(folder);
        // The send fails only when the app ended, and then no one waits for the read.
        let _ = sender.send(M::from(Edited {
            project: project.name,
            id,
            part,
            read,
        }));
    })
}

/// Copies each changed part of `folder` into the saved folder, and makes the folders that are missing. Each changed
/// role gives its whole entry of the table of the folder to the saved table, which keeps its other entries.
pub fn save(env: &Env, folder: &Folder, changes: &Changes) -> Result<(), String> {
    let saved = preview::saved(env);
    let ours = folder.path.join(WORKFLOWS);

    for part in &changes.parts {
        let (from, to) = (ours.join(part.path()), saved.join(part.path()));

        preview::write_file(&to, |to| fs::copy(&from, to).map(drop))?;
    }
    if changes.roles.is_empty() {
        return Ok(());
    }
    let table = read_table(&ours.join(AGENTS))?;
    let path = saved.join(AGENTS);
    let mut kept = read_table(&path)?;

    for role in &changes.roles {
        if let Some(entry) = table.get(role) {
            kept.insert(role.clone(), entry.clone());
        }
    }

    write_table(&path, kept)
}
