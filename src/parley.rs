//! The parley files: `<state>/parley/<slug>.json`, read only, and parsed with serde into the fields that Orda uses.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Instant;

use serde::Deserialize;

use crate::env::Env;
use crate::model::contract::{Parleys, Shelved};

/// The status of a parley that ended with its contract.
pub const CONTRACT: &str = "contract";

/// The status of a parley file whose decisions are open.
const OPEN: &str = "open";

/// Where a parley is, from its parley file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// A decision has no answer, or the file does not read: the view shows the last question. `at` is the place of the
    /// first decision with no answer from 1, and the count of decisions, when there is one.
    Question { at: Option<(usize, usize)> },
    /// The status is `open`, and each decision has an answer: the view reads the terms back.
    ReadBack,
    /// The status is `contract`: the terms are the contract.
    Contract,
}

impl Stage {
    /// The stage of the parley with the parley file `file`: a question with no place when the file does not read.
    pub fn of(file: Option<&File>) -> Stage {
        file.map_or(Stage::Question { at: None }, File::stage)
    }
}

/// The title of the parley file `file`, else `other`.
pub fn title_or<'a>(file: Option<&'a File>, other: &'a str) -> &'a str {
    file.and_then(|file| file.title.as_deref()).unwrap_or(other)
}

/// A parley file: its status, its title, its project, and its decisions.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct File {
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    /// The name of the harness project of the parley, which the parley tool writes.
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub decisions: Vec<Decision>,
}

/// A decision of a parley: its number, its title, its options, and its answer when it has one: the key of an option, or
/// `own` with the `label` of the answer. The words of the user explain the answer.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Decision {
    #[serde(default)]
    pub n: Option<u64>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub options: Vec<Choice>,
    #[serde(default)]
    pub answer: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub words: Vec<String>,
}

/// An option of a decision: its key and its label.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Choice {
    pub key: String,
    pub label: String,
}

/// The answer of `own` words.
const OWN: &str = "own";

/// A term of a contract: a decision with its answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    pub n: u64,
    pub title: String,
    /// The label of the option of the answer, or the label of an answer in own words.
    pub label: String,
    pub words: Vec<String>,
}

impl File {
    /// Where the parley of this file is.
    pub fn stage(&self) -> Stage {
        if self.status.as_deref() == Some(CONTRACT) {
            return Stage::Contract;
        }
        let open = self
            .decisions
            .iter()
            .position(|decision| decision.answer.is_none());

        match open {
            Some(at) => Stage::Question {
                at: Some((at + 1, self.decisions.len())),
            },
            None if self.status.as_deref() == Some(OPEN) && !self.decisions.is_empty() => {
                Stage::ReadBack
            }
            None => Stage::Question { at: None },
        }
    }

    /// The terms of its decisions that have an answer, in order. A decision with no `n` has its place.
    pub fn terms(&self) -> Vec<Term> {
        self.decisions
            .iter()
            .zip(1..)
            .filter_map(|(decision, place)| {
                let answer = decision.answer.as_deref()?;
                let option = decision
                    .options
                    .iter()
                    .find(|option| answer != OWN && option.key == answer)
                    .map(|option| option.label.clone());
                let label = option
                    .or_else(|| decision.label.clone())
                    .unwrap_or_else(|| answer.to_owned());

                Some(Term {
                    n: decision.n.unwrap_or(place),
                    title: decision.title.clone(),
                    label,
                    words: decision.words.clone(),
                })
            })
            .collect()
    }
}

/// The read of the parley file of `slug`, for the parley view.
#[derive(Debug)]
pub struct Loaded {
    pub slug: String,
    pub file: Option<File>,
}

/// Reads the parley file of `slug` on a thread of its own, and sends it to `sender`.
pub fn load<M: From<Loaded> + Send + 'static>(env: Env, slug: String, sender: Sender<M>) {
    thread::spawn(move || {
        let file = read(&env, &slug);
        // The send fails only when the app ended, and then no one waits for the file.
        let _ = sender.send(M::from(Loaded { slug, file }));
    });
}

/// Whether `slug` is lowercase words of letters and digits, joined by hyphens.
pub fn valid(slug: &str) -> bool {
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

/// The parley files of the parley folder, in slug order: the slug, the path and the parse of each file with a valid
/// slug, with the time that the read started. A folder that does not read has none.
pub fn shelf(env: &Env) -> Parleys {
    let started = Instant::now();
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

    let files = files
        .into_iter()
        .map(|(slug, path)| Shelved {
            file: parse(&path),
            slug,
            path,
        })
        .collect();

    Parleys {
        started,
        dir,
        files,
    }
}

/// Reads the parley files of the parley folder on a thread of its own, and sends them to `sender`.
pub fn shelve<M: From<Parleys> + Send + 'static>(env: Env, sender: Sender<M>) {
    thread::spawn(move || {
        // The send fails only when the app ended, and then no one waits for the files.
        let _ = sender.send(M::from(shelf(&env)));
    });
}
