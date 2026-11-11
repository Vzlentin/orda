//! The parley view: the last question of a parley agent, with its sketch and its options, and the keys that answer it.

use super::agent::{Note, Target};
use super::reply::{Draft, Recipient, Reply};
use super::{Agent, AgentPlace, Model, Open, View};
use crate::workflows::Id;

/// The prompt of the draft of an answer in your own words, and the label of its key.
pub const OWN_WORDS: &str = "your own words";

/// The key that asks the parley agent for the page of its open questions.
const ARTIFACT: char = 'A';

/// The key that asks the parley agent to explain its question.
const EXPLAIN: char = '?';

/// An answer of an agent: the ID of its entry, and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub entry: Id,
    pub text: String,
}

/// The state of the watch of a parley agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParleyState {
    /// The reply of the watch has not come.
    Opening,
    /// The agent waits for an answer: it is idle, or its last turn failed.
    Idle,
    /// The agent works, or the view sent it an answer.
    Busy,
    /// The watch ended, with its error.
    Ended(String),
}

/// An option of a question: its key, its label, and whether it is the plan of the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub key: char,
    pub label: String,
    pub plan: bool,
}

/// A question of a parley agent: the lines of its sketch and its question, then its options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub text: Vec<String>,
    pub options: Vec<Choice>,
}

/// The room of the body of the parley view, where the parley agent draws: its columns and its rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewSize {
    pub columns: u16,
    pub rows: u16,
}

impl ViewSize {
    /// The line that tells the parley agent the room of the view: `view: <columns>x<rows>`.
    pub fn line(self) -> String {
        format!("view: {}x{}", self.columns, self.rows)
    }
}

/// The words after the label of the plan.
pub const MY_PLAN: &str = "my plan";

/// The option of `line`: a letter from `a` to `z`, one or more spaces, and a label that is not empty. A label that ends
/// with `my plan` after two or more spaces is the plan.
fn choice(line: &str) -> Option<Choice> {
    let mut chars = line.chars();
    let key = chars.next().filter(char::is_ascii_lowercase)?;
    let rest = chars.as_str();
    let label = rest.trim_start_matches(' ');

    if label.len() == rest.len() || label.trim().is_empty() {
        return None;
    }

    let label = label.trim_end();
    let (label, plan) = match label.strip_suffix(MY_PLAN) {
        Some(before) if before.ends_with("  ") && !before.trim().is_empty() => {
            (before.trim_end(), true)
        }
        _ => (label, false),
    };

    Some(Choice {
        key,
        label: label.to_owned(),
        plan,
    })
}

/// `lines` with no blank line at its ends.
fn trim_blank<'a>(lines: &'a [&'a str]) -> &'a [&'a str] {
    let first = lines.iter().position(|line| !line.trim().is_empty());
    let last = lines.iter().rposition(|line| !line.trim().is_empty());

    match (first, last) {
        (Some(first), Some(last)) => &lines[first..=last],
        _ => &[],
    }
}

impl Ask {
    /// The question of the answer `text`, with no blank line at its ends. Its options are its last block of lines that
    /// are not blank, when each line of it is an option; else it has no options.
    pub fn parse(text: &str) -> Ask {
        let lines: Vec<&str> = text.lines().collect();
        let lines = trim_blank(&lines);

        let start = lines
            .iter()
            .rposition(|line| line.trim().is_empty())
            .map_or(0, |blank| blank + 1);
        let options: Option<Vec<Choice>> = lines[start..].iter().map(|line| choice(line)).collect();

        let (text, options) = match options {
            Some(options) if !options.is_empty() => (trim_blank(&lines[..start]), options),
            _ => (lines, Vec::new()),
        };

        Ask {
            text: text.iter().map(|line| (*line).to_owned()).collect(),
            options,
        }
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
}

/// The answer that the parley view sent to its agent, until the next answer of the agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sent {
    /// The key of an option.
    Option(char),
    /// `?`, which asks the agent to explain its question.
    Explain,
    /// `A`, which asks the agent for the page of its open questions.
    Page,
    /// A draft in your own words.
    Own,
}

impl Sent {
    /// The key of the line that it marks, with `own` as the key of your own words: the key of its option, `own` for
    /// your own words, and none for `?` and `A`.
    pub fn key(self, own: Option<char>) -> Option<char> {
        match self {
            Sent::Option(key) => Some(key),
            Sent::Own => own,
            Sent::Explain | Sent::Page => None,
        }
    }
}

/// The parley view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParleyView {
    /// Its line of home.
    pub agent: Agent,
    pub state: ParleyState,
    /// Its last question, once an answer came.
    pub ask: Option<Ask>,
    /// The entry of the last answer that the view took.
    shown: Option<Id>,
    /// The answer that the view sent since the last answer of the agent, until a send fails.
    pub sent: Option<Sent>,
}

impl ParleyView {
    fn new(agent: Agent) -> ParleyView {
        ParleyView {
            agent,
            state: ParleyState::Opening,
            ask: None,
            shown: None,
            sent: None,
        }
    }

    /// The key of an answer in your own words: `a` before the first question, else the key that its question gives.
    pub fn own(&self) -> Option<char> {
        self.ask.as_ref().map_or(Some('a'), Ask::own)
    }

    /// The keys that answer: the keys of the options of its question, then the key of your own words.
    pub fn letters(&self) -> Vec<char> {
        let options = self.ask.iter().flat_map(|ask| &ask.options);

        options.map(|option| option.key).chain(self.own()).collect()
    }

    /// The target of its answers.
    fn target(&self) -> Recipient {
        Recipient::Agent(Target::Handle(self.agent.id.clone()))
    }

    /// Keeps `sent` as the answer that it sent, makes its agent busy until the watch tells otherwise, and gives the
    /// answer `text` to its agent, which ends with the line of `size`, the room of the view.
    pub(super) fn send(&mut self, sent: Sent, text: &str, size: ViewSize) -> Reply {
        self.sent = Some(sent);
        self.state = ParleyState::Busy;

        Reply {
            to: self.target(),
            text: format!("{text}\n{}", size.line()),
        }
    }
}

impl Model {
    /// Shows the parley view of `agent`, and gives the agent to watch.
    pub(super) fn show_parley(&mut self, agent: Agent) -> Open {
        let handle = agent.id.clone();
        self.view = View::Parley(Box::new(ParleyView::new(agent)));

        Open::Parley(handle)
    }

    /// Goes back from the parley view to home.
    pub(super) fn close_parley(&mut self) {
        if matches!(self.view, View::Parley(_)) {
            self.view = View::Home;
        }
    }

    /// Takes the failure of the send of an answer of `project` to `to`, and gives whether it took it. It notes the
    /// error. When the parley view answers `to`, it clears the sent answer of the view, and a busy agent waits again.
    pub fn unsent(&mut self, project: &str, to: &Recipient, error: String) -> bool {
        if project != self.project().name {
            return false;
        }
        if let View::Parley(view) = &mut self.view
            && view.target() == *to
        {
            view.sent = None;
            if view.state == ParleyState::Busy {
                view.state = ParleyState::Idle;
            }
        }
        self.note = Some(Note::Failed(error));

        true
    }

    /// Takes the state of the watch of the parley of the parley view, and its answers in entry order, and gives whether
    /// it took them. It takes the answers of the reply of the watch, and then a new last answer only while the agent
    /// waits. The question is the last answer with options, else the last answer. A last answer after the question,
    /// such as the link of `A`, goes to the key line.
    pub fn heard(&mut self, state: ParleyState, answers: Vec<Said>) -> bool {
        let View::Parley(view) = &mut self.view else {
            return false;
        };
        let first = view.state == ParleyState::Opening;
        view.state = state;

        let Some(last) = answers.last() else {
            return true;
        };

        if first || (view.state == ParleyState::Idle && view.shown.as_ref() != Some(&last.entry)) {
            view.shown = Some(last.entry.clone());
            view.sent = None;

            let (said, ask) = answers
                .iter()
                .rev()
                .map(|said| (said, Ask::parse(&said.text)))
                .find(|(_, ask)| !ask.options.is_empty())
                .unwrap_or_else(|| (last, Ask::parse(&last.text)));

            if said.entry != last.entry {
                self.note = Some(Note::Hint(last.text.clone()));
            }
            view.ask = Some(ask);
        }

        true
    }

    /// The answer of the key `key` in the parley view, while its agent waits: the key of an option, `?<n>` for `?` on
    /// the question `n`, and `A`. The view keeps the answer that it sent. The key of your own words opens an empty
    /// draft, and another letter opens a draft with that letter. A send makes the agent busy at once. Each send ends with
    /// the line of `size`, the room of the view.
    pub fn parley_key(&mut self, key: char, size: ViewSize) -> Option<Reply> {
        let View::Parley(view) = &mut self.view else {
            return None;
        };

        if view.state != ParleyState::Idle {
            return None;
        }

        let own = view.own();

        let (text, sent) = match key {
            EXPLAIN => match view.agent.place {
                AgentPlace::Question { n, .. } => (format!("?{n}"), Sent::Explain),
                AgentPlace::Doing(_) | AgentPlace::State => ("?".to_owned(), Sent::Explain),
            },
            ARTIFACT => (ARTIFACT.to_string(), Sent::Page),
            key if view
                .ask
                .iter()
                .flat_map(|ask| &ask.options)
                .any(|option| option.key == key) =>
            {
                (key.to_string(), Sent::Option(key))
            }
            key => {
                let text = if Some(key) == own {
                    String::new()
                } else {
                    key.to_string()
                };
                self.draft = Some(Draft::new(view.target(), OWN_WORDS, text));

                return None;
            }
        };
        Some(view.send(sent, &text, size))
    }
}
