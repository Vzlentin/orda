//! The harness hosts, with the rules of `src/protocol/hosts.ts` of harness, the folder that no host has, and the
//! create of its host with `harness create`.

use std::cmp::Reverse;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::env::{self, Env};
use crate::model::HarnessHost;

/// The host that has the home directory.
pub const MAIN: &str = "main";

/// An error of `hosts.json` or of a host name.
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
                "{} is not an object of host names to directories",
                path.display()
            ),
            Error::Invalid { path, name } => {
                write!(f, "{} has an invalid host: {name}", path.display())
            }
            Error::Unknown { name } => write!(f, "Unknown harness host: {name}"),
        }
    }
}

impl std::error::Error for Error {}

/// `$XDG_CONFIG_HOME/harness/hosts.json`, default `~/.config/harness/hosts.json`.
pub fn path(env: &Env) -> PathBuf {
    env.config().join("harness").join("hosts.json")
}

/// The hosts of `hosts.json` in creation order, then `main` with the home directory. A missing file gives only
/// `main`.
pub fn read(env: &Env) -> Result<Vec<HarnessHost>, Error> {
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

    let mut hosts = Vec::with_capacity(entries.len() + 1);

    for (name, dir) in entries {
        match dir.as_str().map(PathBuf::from) {
            Some(dir) if valid_name(&name) && name != MAIN && dir.is_absolute() => {
                hosts.push(HarnessHost { name, dir })
            }
            _ => return Err(Error::Invalid { path, name }),
        }
    }

    hosts.push(HarnessHost {
        name: MAIN.to_owned(),
        dir: env.home.clone(),
    });

    Ok(hosts)
}

/// 1 to 32 characters: `a-z` first, then `a-z`, `0-9` or `-`.
fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();

    name.len() <= 32
        && bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// The host of `orda [<host>]`: its index in `hosts`, and the current directory when `orda` falls back to `main`
/// for it.
#[derive(Debug)]
pub struct Resolved {
    pub current: usize,
    pub unhosted: Option<PathBuf>,
}

/// The host of `orda [<host>]`: `arg`, else `HARNESS_HOST`, else the host with the longest directory that is the
/// current directory or contains it, else `main`. It compares the directories with their symbolic links resolved, and
/// a path that does not resolve as written. When it falls back to `main` and the current directory is not the
/// directory of `main`, it gives the current directory as `unhosted`.
pub fn resolve(hosts: &[HarnessHost], arg: Option<&str>, env: &Env) -> Result<Resolved, Error> {
    let position = |name: &str| {
        hosts
            .iter()
            .position(|host| host.name == name)
            .ok_or_else(|| Error::Unknown {
                name: name.to_owned(),
            })
    };

    if let Some(name) = arg.or(env.harness_host.as_deref()) {
        return Ok(Resolved {
            current: position(name)?,
            unhosted: None,
        });
    }

    if let Some(host) = containing(hosts, &env.cwd) {
        return Ok(Resolved {
            current: position(&host.name)?,
            unhosted: None,
        });
    }

    let current = position(MAIN)?;
    let unhosted = (real(&env.cwd) != real(&hosts[current].dir)).then(|| env.cwd.clone());

    Ok(Resolved { current, unhosted })
}

/// The host other than `main` with the longest directory that is `cwd` or contains it, with the symbolic links of
/// both resolved.
fn containing<'a>(hosts: &'a [HarnessHost], cwd: &Path) -> Option<&'a HarnessHost> {
    let cwd = real(cwd);

    // `min_by_key` keeps the first of equal keys: the first host wins over a later one with the same directory.
    hosts
        .iter()
        .filter(|host| host.name != MAIN)
        .map(|host| (host, real(&host.dir)))
        .filter(|(_, dir)| cwd.starts_with(dir))
        .min_by_key(|(_, dir)| Reverse(dir.as_os_str().len()))
        .map(|(host, _)| host)
}

/// The end of the create of the host of a folder: the hosts that `hosts.json` gives after it, with the index of the
/// new host, or the error line of the create or of the read.
#[derive(Debug)]
pub struct Created {
    pub hosts: Result<(Vec<HarnessHost>, usize), String>,
}

/// Creates the host of the folder `cwd` with `harness create <name> --cwd <cwd>`, where the name is the name of the
/// folder in lowercase, and reads the hosts again. Harness checks the name. A create that adds no host of that name
/// fails.
pub fn create(env: &Env, cwd: &Path) -> Created {
    let name = cwd
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let cwd = cwd.to_string_lossy();
    let hosts = env::run_program(
        env,
        &env.harness,
        "harness",
        &["create", &name, "--cwd", &cwd],
    )
    .and_then(|_| read(env).map_err(|error| error.to_string()))
    .and_then(
        |hosts| match hosts.iter().position(|host| host.name == name) {
            Some(index) => Ok((hosts, index)),
            None => Err(format!("harness create added no host {name}")),
        },
    );

    Created { hosts }
}

/// `path` with its symbolic links resolved, else as written, such as when it does not exist.
fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// The current branch of the directory of `host`, `HEAD` when it is detached. Nothing for `main`, and nothing
/// when Git fails, such as outside a repository.
pub fn branch(host: &HarnessHost, env: &Env) -> Option<String> {
    if host.name == MAIN {
        return None;
    }

    let mut command = env.command("git");
    command
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(&host.dir);
    let stdout = env::run(command, "git").ok()?;
    let branch = String::from_utf8(stdout).ok()?.trim().to_owned();

    (!branch.is_empty()).then_some(branch)
}
