//! The parley files: `<state>/parley/<slug>.json`, read only, and parsed with serde into the fields that Orda uses.

use std::path::PathBuf;

use serde::Deserialize;

use crate::env::Env;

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
    let text = std::fs::read_to_string(path(env, slug)?).ok()?;

    serde_json::from_str(&text).ok()
}
