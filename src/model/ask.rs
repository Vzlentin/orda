//! The ask: the one question type of Orda, for a decision of a parley file, the question of a parley agent, and the input
//! of a waiting run, with the fields that Orda shows.

/// A question to the user: the number of its decision in its parley, its title, its options, the key of the plan of the
/// agent, and its answer when it has one. The title can have more than one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub n: Option<u64>,
    pub title: String,
    pub options: Vec<Choice>,
    pub plan: Option<char>,
    pub answer: Option<Answer>,
}

/// An option of an ask: its key and its label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub key: char,
    pub label: String,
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

/// The label of the answer `ok` with no label.
const OK: &str = "ok";

impl Ask {
    /// The ask of `title`, with no options, no plan and no answer.
    pub fn new(title: impl Into<String>) -> Ask {
        Ask {
            n: None,
            title: title.into(),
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
