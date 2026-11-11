//! The parley files: `<state>/parley/<slug>.json`, read only, and parsed with serde into the fields that Orda uses.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::env::Env;
use crate::model::new::{Contract, Parleys};

/// The status of a parley that ended with its contract.
pub const CONTRACT: &str = "contract";

/// A parley file: its status, its title, and its decisions.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct File {
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub decisions: Vec<Decision>,
}

/// A decision of a parley, with its answer when it has one: the key of an option, or `own`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Decision {
    #[serde(default)]
    pub answer: Option<String>,
}

/// Whether `slug` is lowercase words of letters and digits, joined by hyphens.
fn valid(slug: &str) -> bool {
    !slug.is_empty()
        && slug.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

/// The path of the parley file of `slug`, when `slug` is valid.
pub fn path(env: &Env, slug: &str) -> Option<PathBuf> {
    valid(slug).then(|| env.state().join("parley").join(format!("{slug}.json")))
}

/// The parley file of `slug`, or nothing when the slug is not valid, or the file does not read or does not parse.
pub fn read(env: &Env, slug: &str) -> Option<File> {
    parse(&path(env, slug)?)
}

/// The parley file at `path`, or nothing when it does not read or does not parse.
fn parse(path: &Path) -> Option<File> {
    let text = std::fs::read_to_string(path).ok()?;

    serde_json::from_str(&text).ok()
}

/// The parley files of the parley folder, in slug order: the slug of each file with a valid slug, and the contracts.
/// A folder that does not read has none.
pub fn shelf(env: &Env) -> Parleys {
    let dir = env.state().join("parley");
    let mut files: Vec<(String, PathBuf)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            let slug = name.strip_suffix(".json")?;

            valid(slug).then(|| (slug.to_owned(), entry.path()))
        })
        .collect();
    files.sort();

    let contracts = files
        .iter()
        .filter_map(|(slug, path)| {
            let file = parse(path)?;

            (file.status.as_deref() == Some(CONTRACT)).then(|| Contract {
                slug: slug.clone(),
                title: file.title.unwrap_or_else(|| slug.clone()),
                path: path.display().to_string(),
            })
        })
        .collect();
    let slugs = files.into_iter().map(|(slug, _)| slug).collect();

    Parleys { slugs, contracts }
}
