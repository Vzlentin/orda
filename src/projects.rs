//! The harness projects, with the rules of `src/protocol/projects.ts` of harness.

use std::cmp::Reverse;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde_json::{Map, Value};

use crate::env::Env;
use crate::model::Project;

/// The project that has the home directory.
pub const MAIN: &str = "main";

/// An error of `projects.json` or of a project name.
#[derive(Debug)]
pub enum Error {
    Read {
        path: PathBuf,
        error: io::Error,
    },
    Json {
        path: PathBuf,
        error: serde_json::Error,
    },
    NotObject {
        path: PathBuf,
    },
    Invalid {
        path: PathBuf,
        name: String,
    },
    Unknown {
        name: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Read { path, error } => write!(f, "{}: {error}", path.display()),
            Error::Json { path, error } => write!(f, "{}: {error}", path.display()),
            Error::NotObject { path } => write!(
                f,
                "{} is not an object of project names to directories",
                path.display()
            ),
            Error::Invalid { path, name } => {
                write!(f, "{} has an invalid project: {name}", path.display())
            }
            Error::Unknown { name } => write!(f, "Unknown harness project: {name}"),
        }
    }
}

impl std::error::Error for Error {}

/// `$XDG_CONFIG_HOME/harness/projects.json`, default `~/.config/harness/projects.json`.
pub fn path(env: &Env) -> PathBuf {
    env.config().join("harness").join("projects.json")
}

/// The projects of `projects.json` in creation order, then `main` with the home directory. A missing file gives only
/// `main`.
pub fn read(env: &Env) -> Result<Vec<Project>, Error> {
    let path = path(env);

    let entries = match std::fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(Value::Object(entries)) => entries,
            Ok(_) => return Err(Error::NotObject { path }),
            Err(error) => return Err(Error::Json { path, error }),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Map::new(),
        Err(error) => return Err(Error::Read { path, error }),
    };

    let mut projects = Vec::with_capacity(entries.len() + 1);

    for (name, dir) in entries {
        match dir.as_str().map(PathBuf::from) {
            Some(dir) if valid_name(&name) && name != MAIN && dir.is_absolute() => {
                projects.push(Project { name, dir })
            }
            _ => return Err(Error::Invalid { path, name }),
        }
    }

    projects.push(Project {
        name: MAIN.to_owned(),
        dir: env.home.clone(),
    });

    Ok(projects)
}

/// 1 to 32 characters: `a-z` first, then `a-z`, `0-9` or `-`.
fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();

    name.len() <= 32
        && bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// The index in `projects` of the project of `orda [<project>]`: `arg`, else `HARNESS_PROJECT`, else the project with
/// the longest directory that is the current directory or contains it, else `main`. It compares the directories with
/// their symbolic links resolved, and a path that does not resolve as written.
pub fn resolve(projects: &[Project], arg: Option<&str>, env: &Env) -> Result<usize, Error> {
    let name = match arg.or(env.harness_project.as_deref()) {
        Some(name) => name,
        None => {
            let cwd = real(&env.cwd);

            // `min_by_key` keeps the first of equal keys: the first project wins over a later one with the same
            // directory.
            projects
                .iter()
                .filter(|project| project.name != MAIN)
                .map(|project| (project, real(&project.dir)))
                .filter(|(_, dir)| cwd.starts_with(dir))
                .min_by_key(|(_, dir)| Reverse(dir.as_os_str().len()))
                .map_or(MAIN, |(project, _)| project.name.as_str())
        }
    };

    projects
        .iter()
        .position(|project| project.name == name)
        .ok_or_else(|| Error::Unknown {
            name: name.to_owned(),
        })
}

/// `path` with its symbolic links resolved, else as written, such as when it does not exist.
fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// The current branch of the directory of `project`, `HEAD` when it is detached. Nothing for `main`, and nothing
/// when Git fails, such as outside a repository.
pub fn branch(project: &Project, env: &Env) -> Option<String> {
    if project.name == MAIN {
        return None;
    }

    let output = env
        .command("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(&project.dir)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;

    let branch = String::from_utf8(output.stdout).ok()?.trim().to_owned();

    (output.status.success() && !branch.is_empty()).then_some(branch)
}
