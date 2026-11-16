//! The parley view: the last question of a parley agent, with its sketch and its options, or the terms of its parley
//! file, the rows of the view that show, and the keys that answer it.

use super::agent::{Note, Target};
use super::ask::{Ask, Choice};
use super::map::Move;
use super::reply::{Draft, Recipient, Reply, Submit};
use super::{Agent, AgentPlace, Model, Open, View};
use crate::parley::{self, File, Stage};
use crate::workflows::Id;

/// The prompt of the draft of an answer in your own words, and the label of its key.
pub const OWN_WORDS: &str = "your own words";

/// The key that asks the parley agent for the page of its open questions.
const ARTIFACT: char = 'A';

/// The key that asks the parley agent to explain its question.
const EXPLAIN: char = '?';

/// The key that opens the draft of a correction on the read-back.
const CORRECT: char = 't';

/// The answer of `enter` on the read-back, which confirms the terms.
const OK: &str = "ok";

/// An answer of an agent: the ID of its entry, and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub entry: Id,
    pub text: String,
}

/// Where a parley view is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewStage {
    /// The parley file is on a question: the view shows the last question.
    Question,
    /// The parley file is on a question, and the line of its agent is at the read-back. The file reads again, and the
    /// view shows neither the old question nor its keys.
    Behind,
    /// The parley file is at the read-back: the view reads the terms back.
    ReadBack,
    /// The parley file is a contract.
    Contract,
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

/// The option of `line`: a letter from `a` to `z`, one or more spaces, and a label that is not empty, and whether it is
/// the plan: a label that ends with `my plan` after two or more spaces. The label of the option has no `my plan`.
fn choice(line: &str) -> Option<(Choice, bool)> {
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

    Some((
        Choice {
            key,
            label: label.to_owned(),
        },
        plan,
    ))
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

/// The question of the answer `text` of a parley agent, with no blank line at its ends. Its options are its last block
/// of lines that are not blank, when each line of it is an option; else it has no options. Its title is the other lines,
/// and the first option that ends with `my plan` is its plan.
pub fn ask(text: &str) -> Ask {
    let lines: Vec<&str> = text.lines().collect();
    let lines = trim_blank(&lines);

    let start = lines
        .iter()
        .rposition(|line| line.trim().is_empty())
        .map_or(0, |blank| blank + 1);
    let options: Option<Vec<(Choice, bool)>> =
        lines[start..].iter().map(|line| choice(line)).collect();

    let (title, options) = match options {
        Some(options) if !options.is_empty() => (trim_blank(&lines[..start]), options),
        _ => (lines, Vec::new()),
    };

    Ask {
        plan: options
            .iter()
            .find(|(_, plan)| *plan)
            .map(|(option, _)| option.key),
        options: options.into_iter().map(|(option, _)| option).collect(),
        ..Ask::new(title.join("\n"))
    }
}

/// The answer that the parley view sent to its agent, until the next answer of the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    /// The key of an option.
    Option(char),
    /// `?` or `A`.
    Asked(Asked),
    /// A draft in your own words, with its text.
    Own(String),
    /// `ok`, which confirms the terms of the read-back.
    Ok,
}

impl Sent {
    /// The key that it asks with: `?` or `A`, and none for another answer.
    pub fn asked(&self) -> Option<Asked> {
        match self {
            Sent::Asked(asked) => Some(*asked),
            Sent::Option(_) | Sent::Own(_) | Sent::Ok => None,
        }
    }

    /// The key of the line that it marks, with `own` as the key of your own words: the key of its option, `own` for
    /// your own words, and none for `?`, `A` and `ok`.
    pub fn key(&self, own: Option<char>) -> Option<char> {
        match self {
            Sent::Option(key) => Some(*key),
            Sent::Own(_) => own,
            Sent::Asked(_) | Sent::Ok => None,
        }
    }
}

/// A key of the parley view that asks the agent for an answer that is not an answer to its question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// `?`, which asks the agent to explain its question.
    Explain,
    /// `A`, which asks the agent for the page of its open questions.
    Page,
}

impl Asked {
    /// Its key: `?` or `A`.
    pub fn key(self) -> char {
        match self {
            Asked::Explain => EXPLAIN,
            Asked::Page => ARTIFACT,
        }
    }
}

/// What the parley view took from its watch: whether a new answer came, so that its parley file reads again, and the
/// link of an answer to `A`, to open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Took {
    pub load: bool,
    pub link: Option<String>,
}

/// What the parley view did with a read of a parley file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    /// The file is not of the parley view.
    No,
    /// The view keeps the file.
    Yes,
    /// The view keeps the file, which came to the contract: the parley of this handle stops.
    Stop(String),
}

/// What a key does in the parley view while its agent waits.
enum Answer {
    /// Sends this text, and keeps this answer as sent.
    Send(String, Sent),
    /// Opens a draft with this text.
    Draft(String),
    /// Nothing.
    Nothing,
}

/// The first link of `text`: the text from `http://` or `https://` to the next space, without the punctuation at its
/// end.
fn link(text: &str) -> Option<String> {
    text.split_whitespace().find_map(|word| {
        let at = word.find("http://").or_else(|| word.find("https://"))?;
        let url = word[at..].trim_end_matches(['.', ',', ';', ':', ')', ']', '>', '"', '\'', '`']);

        Some(url.to_owned())
    })
}

/// The question of a parley view: the entry of its answer, its ask, and the key of the view, a `?` or an `A`, that
/// it answers, when that answer is the question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub entry: Id,
    pub ask: Ask,
    pub answers: Option<Asked>,
}

/// The aside of a parley view: the text of the last answer, when it is not the question, such as the link of `A`, and
/// the key of the view, a `?` or an `A`, that it answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aside {
    pub text: String,
    pub answers: Option<Asked>,
}

/// The parley view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParleyView {
    /// Its line of home, or none for a contract that home opened from its file.
    pub agent: Option<Agent>,
    /// The work item that it opened with: the slug, the typed text or the todo of the start.
    pub work: String,
    /// The slug of its parley file.
    pub slug: String,
    pub state: ParleyState,
    /// Its last question, once an answer came.
    pub question: Option<Question>,
    /// The last answer, when it is not the question.
    pub aside: Option<Aside>,
    /// The entry of the last answer that the view took.
    shown: Option<Id>,
    /// The answer that the view sent since the last answer of the agent, until a send fails.
    pub sent: Option<Sent>,
    /// Whether the last send waits for its turn: from the send until a busy line, a new answer, the failure of the send
    /// or the end of the watch.
    pending: bool,
    /// Its parley file, at its last read.
    pub file: Option<File>,
    /// The rows of the view that show.
    pub scroll: ParleyScroll,
}

/// The rows of the parley view that show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParleyScroll {
    /// From this row, which stops when the last row shows.
    Row(usize),
    /// The last rows, whatever their number.
    Last,
    /// The last rows, but from the label of the last answer to a `?` or an `A` at most, so that the label is in view.
    FromLabel,
}

impl ParleyView {
    pub(super) fn new(
        agent: Option<Agent>,
        slug: String,
        work: String,
        file: Option<File>,
    ) -> ParleyView {
        ParleyView {
            agent,
            work,
            slug,
            state: ParleyState::Opening,
            question: None,
            aside: None,
            shown: None,
            sent: None,
            pending: false,
            file,
            scroll: ParleyScroll::Row(0),
        }
    }

    /// The work item of its top line: the title of its parley file, else the work item that it opened with.
    pub fn title(&self) -> &str {
        parley::title_or(self.file.as_ref(), &self.work)
    }

    /// Where the view is: the stage of its parley file, except that it is behind its agent when the file is on a
    /// question and the line of its agent is at the read-back.
    pub fn stage(&self) -> ViewStage {
        match Stage::of(self.file.as_ref()) {
            Stage::Question { .. }
                if self
                    .agent
                    .as_ref()
                    .is_some_and(|agent| agent.place == AgentPlace::ReadBack) =>
            {
                ViewStage::Behind
            }
            Stage::Question { .. } => ViewStage::Question,
            Stage::ReadBack => ViewStage::ReadBack,
            Stage::Contract => ViewStage::Contract,
        }
    }

    /// The ask of its last question, once an answer came.
    pub fn ask(&self) -> Option<&Ask> {
        self.question.as_ref().map(|question| &question.ask)
    }

    /// The key of an answer in your own words: `a` before the first question, else the key that its question gives.
    pub fn own(&self) -> Option<char> {
        self.ask().map_or(Some('a'), Ask::own)
    }

    /// The keys that answer: the keys of the options of its question, then the key of your own words.
    pub fn letters(&self) -> Vec<char> {
        let options = self.ask().into_iter().flat_map(|ask| &ask.options);

        options.map(|option| option.key).chain(self.own()).collect()
    }

    /// The target of its answers, when it has an agent.
    fn target(&self) -> Option<Recipient> {
        let agent = self.agent.as_ref()?;

        Some(Recipient::Agent(Target::Handle(agent.id.clone())))
    }

    /// Keeps `sent` as the answer that it sent, makes its agent busy until its turn ends, and gives the answer `text`
    /// to its agent, which ends with the line of `size`, the room of the view. A view with no agent sends nothing.
    pub(super) fn send(&mut self, sent: Sent, text: &str, size: ViewSize) -> Option<Reply> {
        let to = self.target()?;
        self.sent = Some(sent);
        self.state = ParleyState::Busy;
        self.pending = true;

        Some(Reply {
            to,
            text: format!("{text}\n{}", size.line()),
        })
    }
}

impl Model {
    /// Shows the parley view of `agent`, of the parley `slug`, with `title` on its top line, and gives the agent to
    /// watch and the parley file to read.
    pub(super) fn show_parley(&mut self, agent: Agent, slug: String, title: String) -> Open {
        let handle = agent.id.clone();
        self.view = View::Parley(Box::new(ParleyView::new(
            Some(agent),
            slug.clone(),
            title,
            None,
        )));

        Open::Parley { handle, slug }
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
            && view.target().as_ref() == Some(to)
        {
            view.sent = None;
            view.pending = false;
            if view.state == ParleyState::Busy {
                view.state = ParleyState::Idle;
            }
        }
        self.note = Some(Note::Failed(error));

        true
    }

    /// Takes the state of the watch of the parley of the parley view, and its answers in entry order, and gives what it
    /// took, or nothing when the view is not open. It takes the answers of the reply of the watch, and then a new last
    /// answer only while the agent waits. The question is the last answer with options, else the last answer. A last
    /// answer after the question, such as the link of `A`, is the aside of the view, with the key of a `?` or an `A` that
    /// it answers. A question of a new entry keeps that key only when it is the new last answer, and a question of the
    /// same entry keeps the key that it had. On a question, a new answer scrolls the view to its last rows, and a new
    /// answer to a `?` or an `A` to its last rows from its label at most. A new answer gives the parley file to read
    /// again, and an answer to `A` gives its link.
    /// After a send, an idle state with no new last answer comes before the turn of the send, so the view stays busy
    /// and takes nothing.
    pub fn heard(&mut self, state: ParleyState, answers: Vec<Said>) -> Option<Took> {
        let View::Parley(view) = &mut self.view else {
            return None;
        };
        let new = answers
            .last()
            .filter(|last| view.shown.as_ref() != Some(&last.entry));
        let first = view.state == ParleyState::Opening;
        view.pending &= state == ParleyState::Idle && new.is_none();
        if !view.pending {
            view.state = state;
        }

        let Some(last) = new.filter(|_| first || view.state == ParleyState::Idle) else {
            return Some(Took::default());
        };
        view.shown = Some(last.entry.clone());
        let sent = view.sent.take();

        let (said, ask) = answers
            .iter()
            .rev()
            .map(|said| (said, ask(&said.text)))
            .find(|(_, ask)| !ask.options.is_empty())
            .unwrap_or_else(|| (last, ask(&last.text)));

        let asked = sent.as_ref().and_then(Sent::asked);
        let answers = match &view.question {
            Some(question) if question.entry == said.entry => question.answers,
            _ => asked.filter(|_| said.entry == last.entry),
        };
        view.aside = (said.entry != last.entry).then(|| Aside {
            text: last.text.clone(),
            answers: asked,
        });
        view.question = Some(Question {
            entry: said.entry.clone(),
            ask,
            answers,
        });
        if matches!(view.stage(), ViewStage::Question | ViewStage::Behind) {
            view.scroll = if asked.is_some() {
                ParleyScroll::FromLabel
            } else {
                ParleyScroll::Last
            };
        }

        Some(Took {
            load: true,
            link: matches!(sent, Some(Sent::Asked(Asked::Page)))
                .then(|| link(&last.text))
                .flatten(),
        })
    }

    /// Takes the parley file `file` of `slug` for the parley view of that slug, and gives what it did with it: it stops
    /// the parley when the file goes from another stage to the contract. A new stage scrolls a question to its last
    /// rows, and the terms to their top.
    pub fn loaded(&mut self, slug: &str, file: Option<File>) -> Kept {
        let View::Parley(view) = &mut self.view else {
            return Kept::No;
        };
        if view.slug != slug {
            return Kept::No;
        }
        let before = view.file.is_some().then(|| view.stage());
        view.file = file;
        let stage = view.stage();
        if before != Some(stage) {
            view.scroll = match stage {
                ViewStage::Question | ViewStage::Behind => ParleyScroll::Last,
                ViewStage::ReadBack | ViewStage::Contract => ParleyScroll::Row(0),
            };
        }
        let contract = stage == ViewStage::Contract;

        match &view.agent {
            Some(agent) if contract && before.is_some_and(|stage| stage != ViewStage::Contract) => {
                Kept::Stop(agent.id.clone())
            }
            _ => Kept::Yes,
        }
    }

    /// `enter` in the parley view: `ok` on the read-back while the agent waits, which makes the agent busy and ends
    /// with the line of `size`, and the new screen on the contract. It gives nothing on a question.
    pub(super) fn parley_enter(&mut self, size: ViewSize) -> Option<Submit> {
        let View::Parley(view) = &mut self.view else {
            return None;
        };

        match view.stage() {
            ViewStage::ReadBack if view.state == ParleyState::Idle => {
                view.send(Sent::Ok, OK, size).map(Submit::Reply)
            }
            ViewStage::Contract => Some(Submit::Open(Open::Contract(view.slug.clone()))),
            ViewStage::Question | ViewStage::Behind | ViewStage::ReadBack => None,
        }
    }

    /// `↑` or `↓` in the parley view: scrolls the question or the terms by a row from `first`, the first row that shows,
    /// from the top to `overflow`, the rows that do not fit. While the view is behind its agent, it does nothing.
    pub fn scroll_parley(&mut self, to: Move, first: usize, overflow: usize) {
        let View::Parley(view) = &mut self.view else {
            return;
        };
        if view.stage() == ViewStage::Behind {
            return;
        }

        view.scroll = ParleyScroll::Row(to.scroll(first, overflow));
    }

    /// The answer of the key `key` in the parley view, while its agent waits: on a question, see `question_answer`; on
    /// the read-back, see `read_back_answer`; on the contract, no key sends. The view keeps the answer that it sent. A
    /// send makes the agent busy at once. Each send ends with the line of `size`, the room of the view. A send of `?`
    /// or `A` on a question scrolls the view to its last rows. While the view is behind its agent, no key answers.
    pub fn parley_key(&mut self, key: char, size: ViewSize) -> Option<Reply> {
        let View::Parley(view) = &mut self.view else {
            return None;
        };

        if view.state != ParleyState::Idle {
            return None;
        }

        let answer = match view.stage() {
            ViewStage::Contract | ViewStage::Behind => Answer::Nothing,
            ViewStage::Question => question_answer(view, key),
            ViewStage::ReadBack => read_back_answer(key),
        };

        match answer {
            Answer::Send(text, sent) => {
                if matches!(sent, Sent::Asked(_)) && view.stage() == ViewStage::Question {
                    view.scroll = ParleyScroll::Last;
                }
                view.send(sent, &text, size)
            }
            Answer::Draft(text) => {
                self.draft = Some(Draft::new(view.target()?, OWN_WORDS, text));
                None
            }
            Answer::Nothing => None,
        }
    }
}

/// What `key` does on the question of `view`: the key of an option, `?<n>` for `?` on the question `n`, and `A` send.
/// The key of your own words opens an empty draft, another letter opens a draft with that letter, and another character
/// does nothing.
fn question_answer(view: &ParleyView, key: char) -> Answer {
    match key {
        EXPLAIN => match view.agent.as_ref().map(|agent| &agent.place) {
            Some(AgentPlace::Question { n, .. }) => {
                Answer::Send(format!("?{n}"), Sent::Asked(Asked::Explain))
            }
            Some(AgentPlace::Doing(_) | AgentPlace::ReadBack | AgentPlace::State) | None => {
                Answer::Send("?".to_owned(), Sent::Asked(Asked::Explain))
            }
        },
        ARTIFACT => Answer::Send(ARTIFACT.to_string(), Sent::Asked(Asked::Page)),
        key if view
            .ask()
            .into_iter()
            .flat_map(|ask| &ask.options)
            .any(|option| option.key == key) =>
        {
            Answer::Send(key.to_string(), Sent::Option(key))
        }
        key if !key.is_ascii_alphabetic() => Answer::Nothing,
        key => {
            let text = if Some(key) == view.own() {
                String::new()
            } else {
                key.to_string()
            };
            Answer::Draft(text)
        }
    }
}

/// What `key` does on the read-back: `?` and `A` send, the key of a correction opens an empty draft, and another
/// character does nothing.
fn read_back_answer(key: char) -> Answer {
    match key {
        EXPLAIN => Answer::Send(EXPLAIN.to_string(), Sent::Asked(Asked::Explain)),
        ARTIFACT => Answer::Send(ARTIFACT.to_string(), Sent::Asked(Asked::Page)),
        CORRECT => Answer::Draft(String::new()),
        _ => Answer::Nothing,
    }
}
