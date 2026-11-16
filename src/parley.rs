//! The parley files: `<state>/parley/<slug>.json`, read only, and parsed with serde into the fields that Orda uses.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Instant;

use serde::Deserialize;

use crate::env::Env;
use crate::model::ask::{Answer, Ask, Choice};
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

/// A parley file: its status, its title, its goal, its project, and its decisions as asks.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(from = "RawFile")]
pub struct File {
    pub status: Option<String>,
    pub title: Option<String>,
    /// The goal of the parley: what its decisions are for.
    pub goal: Option<String>,
    /// The name of the harness project of the parley, which the parley tool writes.
    pub project: Option<String>,
    pub asks: Vec<Ask>,
}

/// A parley file as the parley tool writes it.
#[derive(Deserialize)]
struct RawFile {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    goal: Option<String>,
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    decisions: Vec<Decision>,
}

/// A decision of a parley: its number, its title, its options, the key of the plan, and its answer when it has one: the
/// key of an option, `ok`, or `own` with the `label` of the answer. The words of the user explain the answer.
#[derive(Deserialize)]
struct Decision {
    #[serde(default)]
    n: Option<u64>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    options: Vec<RawChoice>,
    #[serde(default)]
    plan: Option<String>,
    #[serde(default)]
    answer: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    words: Vec<String>,
}

/// An option of a decision: its key and its label.
#[derive(Deserialize)]
struct RawChoice {
    key: String,
    label: String,
}

/// The answer of `ok`.
const OK: &str = "ok";

/// The key of `text` when it is one letter from `a` to `z`.
fn key(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let key = chars.next().filter(char::is_ascii_lowercase)?;

    chars.next().is_none().then_some(key)
}

impl From<RawFile> for File {
    fn from(raw: RawFile) -> File {
        File {
            status: raw.status,
            title: raw.title,
            goal: raw.goal,
            project: raw.project,
            asks: raw.decisions.into_iter().map(Ask::from).collect(),
        }
    }
}

impl From<Decision> for Ask {
    /// The ask of `decision`: an option or a plan with a key that is not one letter is skipped. An answer of one letter
    /// is a key, `ok` is ok, and any other answer is in own words, with its label, else the answer.
    fn from(decision: Decision) -> Ask {
        let Decision {
            n,
            title,
            options,
            plan,
            answer,
            label,
            words,
        } = decision;
        let answer = answer.map(|answer| match (key(&answer), answer.as_str()) {
            (Some(key), _) => Answer::Key { key, label, words },
            (None, OK) => Answer::Ok { label, words },
            (None, _) => Answer::Own {
                label: label.unwrap_or(answer),
                words,
            },
        });

        Ask {
            n,
            title,
            options: options
                .into_iter()
                .filter_map(|option| {
                    Some(Choice {
                        key: key(&option.key)?,
                        label: option.label,
                    })
                })
                .collect(),
            plan: plan.as_deref().and_then(key),
            answer,
        }
    }
}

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
        let open = self.asks.iter().position(|ask| ask.answer.is_none());

        match open {
            Some(at) => Stage::Question {
                at: Some((at + 1, self.asks.len())),
            },
            None if self.status.as_deref() == Some(OPEN) && !self.asks.is_empty() => {
                Stage::ReadBack
            }
            None => Stage::Question { at: None },
        }
    }

    /// The terms of its asks that have an answer, in order. An ask with no `n` has its place.
    pub fn terms(&self) -> Vec<Term> {
        self.asks
            .iter()
            .zip(1..)
            .filter_map(|(ask, place)| {
                Some(Term {
                    label: ask.label()?,
                    n: ask.n.unwrap_or(place),
                    title: ask.title.clone(),
                    words: ask.words().to_vec(),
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

/// The parley files of the parley folder, in slug order: the slug, the path, the canonical path and the parse of each
/// file with a valid slug, with the time that the read started and the folder of the work item links of the contracts.
/// A folder that does not read has none.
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
            real: std::fs::canonicalize(&path).ok(),
            slug,
            path,
        })
        .collect();

    Parleys {
        started,
        dir,
        items: env.state().join("orda").join("items"),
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
