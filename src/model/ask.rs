//! The ask: the one question type of Orda, for an ask of the store and the input of a waiting run, with the fields that
//! Orda shows, and its parse from an ask of the store.

use crate::project::{AskState, StoreAsk};

/// A question to the user: its title, the text view that explains it, its options, the key of the plan of the agent, and
/// its answer when it has one. The title and the view can have more than one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub title: String,
    pub view: Option<String>,
    pub options: Vec<Choice>,
    pub plan: Option<char>,
    pub answer: Option<Answer>,
}

/// An option of an ask: its key, its label, and the text view that explains it, which can have more than one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub key: char,
    pub label: String,
    pub view: Option<String>,
}

/// The answer of an ask, with the words of the user that explain it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The key of an option, and the label that the answer gives, when it gives one.
    Key {
        key: char,
        label: Option<String>,
        words: Vec<String>,
    },
    /// `ok`, and its label when it has one.
    Ok {
        label: Option<String>,
        words: Vec<String>,
    },
    /// An answer in own words, with its label.
    Own { label: String, words: Vec<String> },
}

/// The answer `ok`, and the label of the answer `ok` with no label.
const OK: &str = "ok";

/// The key of `text` when it is one letter from `a` to `z`.
fn key(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let key = chars.next().filter(char::is_ascii_lowercase)?;

    chars.next().is_none().then_some(key)
}

impl Ask {
    /// The ask of `ask` of the store, or nothing for a dropped ask and an ask in a state that Orda does not know. An
    /// option or a plan with a key that is not one letter is skipped. An option view that is empty or only spaces is no
    /// view. An answer of one letter is a key, `ok` is ok, and any other answer is in own words, with its label, else
    /// the answer.
    pub fn of(ask: &StoreAsk) -> Option<Ask> {
        let answer = match &ask.state {
            AskState::Open => None,
            AskState::Answered {
                answer,
                label,
                words,
                ..
            } => {
                let (label, words) = (label.clone(), words.clone().unwrap_or_default());
                Some(match (key(answer), answer.as_str()) {
                    (Some(key), _) => Answer::Key { key, label, words },
                    (None, OK) => Answer::Ok { label, words },
                    (None, _) => Answer::Own {
                        label: label.unwrap_or_else(|| answer.clone()),
                        words,
                    },
                })
            }
            AskState::Dropped | AskState::Unknown => return None,
        };

        Some(Ask {
            title: ask.title.clone(),
            view: ask.view.clone(),
            options: ask
                .options
                .iter()
                .flatten()
                .filter_map(|option| {
                    Some(Choice {
                        key: key(&option.key)?,
                        label: option.label.clone(),
                        view: option.view.clone().filter(|view| !view.trim().is_empty()),
                    })
                })
                .collect(),
            plan: ask.plan.as_deref().and_then(key),
            answer,
        })
    }

    /// The ask of `title`, with no options, no plan and no answer.
    pub fn new(title: impl Into<String>) -> Ask {
        Ask {
            title: title.into(),
            view: None,
            options: Vec::new(),
            plan: None,
            answer: None,
        }
    }

    /// The first line of its title.
    pub fn line(&self) -> &str {
        self.title.lines().next().unwrap_or("")
    }

    /// The key of an answer in your own words: the letter after the last option, `a` with no options, and none after
    /// `z`.
    pub fn own(&self) -> Option<char> {
        match self.options.last() {
            None => Some('a'),
            Some(last) if last.key == 'z' => None,
            Some(last) => char::from_u32(u32::from(last.key) + 1),
        }
    }

    /// The label of its answer: for a key, the label of its option, else the label of the answer, else the key; for
    /// `ok`, its label, else `ok`; for own words, their label. None when it has no answer.
    pub fn label(&self) -> Option<String> {
        Some(match self.answer.as_ref()? {
            Answer::Key { key, label, .. } => self
                .options
                .iter()
                .find(|option| option.key == *key)
                .map(|option| option.label.clone())
                .or_else(|| label.clone())
                .unwrap_or_else(|| key.to_string()),
            Answer::Ok { label, .. } => label.clone().unwrap_or_else(|| OK.to_owned()),
            Answer::Own { label, .. } => label.clone(),
        })
    }

    /// The words of its answer, and none when it has no answer.
    pub fn words(&self) -> &[String] {
        match &self.answer {
            Some(
                Answer::Key { words, .. } | Answer::Ok { words, .. } | Answer::Own { words, .. },
            ) => words,
            None => &[],
        }
    }
}
