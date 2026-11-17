//! The parley view: the open ask of a parley of the store, with its view and its options, the read-back or the contract
//! of the parley, each with its goal and its terms, or the wait of the parley for its kurultai; or an open ask with no
//! parley, the ask view. Also the last answer of its agent, a kurultai or khan, as the aside of the ask that it
//! answers, the rows of the view that show, and the keys that answer it: an answer, `ok` to the read-back included,
//! goes into the store, `?` and `A` go to the agent, and `enter` on the contract opens the new screen. Also the
//! selected link among the links of the view, whose note `enter` opens, and the open and the close of the view.

use super::agent::{Note, Target};
use super::ask::Ask;
use super::contract::{Parley, ParleyAsk, Stage};
use super::lone::LoneAsk;
use super::map::Move;
use super::reply::{Draft, Recipient, Reply, Submit, To};
use super::wiki;
use super::{Model, Open, Turn, View};
use crate::host::{AnswerPick, AskAnswer, AskRef};
use crate::workflows::Id;

/// The prompt of the draft of an answer in your own words, and the label of its key.
pub const OWN_WORDS: &str = "your own words";

/// The label of an answer in own words whose text gives no label.
const OWN_LABEL: &str = "own words";

/// The key that asks the kurultai for the page of its open asks.
const ARTIFACT: char = 'A';

/// The key that asks the kurultai to explain its question.
const EXPLAIN: char = '?';

/// The key that opens the draft of a correction on the read-back.
const CORRECT: char = 't';

/// An answer of an agent: the ID of its entry, and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub entry: Id,
    pub text: String,
}

/// The state of the watch of the agent of the parley view: a kurultai, or the khan of an ask.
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

/// The room of the body of the parley view, where the kurultai draws: its columns and its rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewSize {
    pub columns: u16,
    pub rows: u16,
}

impl ViewSize {
    /// The line that tells the kurultai the room of the view: `view: <columns>x<rows>`.
    pub fn line(self) -> String {
        format!("view: {}x{}", self.columns, self.rows)
    }
}

/// The words after the label of the plan.
pub const MY_PLAN: &str = "my plan";

/// The label of an answer in own words `text`, as plain text: its first line that is not blank, with no backtick and
/// no `**`, trimmed, else `own words`.
pub fn own_label(text: &str) -> String {
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .replace('`', "")
        .replace("**", "");
    let label = line.trim();

    if label.is_empty() {
        OWN_LABEL.to_owned()
    } else {
        label.to_owned()
    }
}

/// The answer that the parley view sent, until the next answer of the kurultai.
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

/// A key of the parley view that asks the kurultai for an answer that is not an answer to its ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// `?`, which asks the kurultai to explain its question.
    Explain,
    /// `A`, which asks the kurultai for the page of its open asks.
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

/// What the parley view took from its watch: the link of an answer to `A`, to open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Took {
    pub link: Option<String>,
}

/// What a key does in the parley view while its agent waits.
enum Answer {
    /// Sends this text to the kurultai, and keeps this answer as sent.
    Send(String, Sent),
    /// Writes this answer of this ask into the store, and keeps this answer as sent.
    Store(AskRef, AnswerPick, Sent),
    /// Opens a draft for this ask or this kurultai, with this text.
    Draft(To, String),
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

/// The aside of a parley view: the text of the last answer of the kurultai, and the key of the view, a `?` or an `A`,
/// that it answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aside {
    pub text: String,
    pub answers: Option<Asked>,
}

/// What the parley view answers: a parley of the store by its slug, with the parley once the store has it, or an open
/// ask with no parley.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    Parley {
        slug: String,
        parley: Option<Parley>,
    },
    Ask(LoneAsk),
}

/// Where the parley view is: at a stage of its parley, which waits while the store does not have it, or on its ask with
/// no parley.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewStage<'a> {
    Parley(Stage),
    Ask(&'a LoneAsk),
}

/// The parley view, which is the ask view on an ask with no parley.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParleyView {
    /// The handle of its agent: the kurultai of its parley, or the khan of its ask. None for a contract that home
    /// opened, and for an ask that no khan of home asks.
    pub agent: Option<String>,
    /// The work item that it opened with: the slug, the typed text or the todo of the start, or the work item of the
    /// khan of its ask, else the first line of the ask.
    pub work: String,
    pub subject: Subject,
    pub state: ParleyState,
    /// The last answer of the kurultai.
    pub aside: Option<Aside>,
    /// The entry of the last answer that the view took.
    shown: Option<Id>,
    /// The answer that the view sent since the last answer of the kurultai, until a send fails.
    pub sent: Option<Sent>,
    /// Whether the last send waits for its turn: from the send until a busy line, a new answer, the failure of the send
    /// or the end of the watch.
    pending: bool,
    /// The rows of the view that show.
    pub scroll: ParleyScroll,
    /// The number of the selected link among its links, from `tab` until `esc`, a new ask or a change of its links.
    pub link: Option<usize>,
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
    pub(super) fn new(agent: Option<String>, subject: Subject, work: String) -> ParleyView {
        ParleyView {
            agent,
            work,
            subject,
            state: ParleyState::Opening,
            aside: None,
            shown: None,
            sent: None,
            pending: false,
            scroll: ParleyScroll::Row(0),
            link: None,
        }
    }

    /// The slug of its parley, none for an ask.
    pub fn slug(&self) -> Option<&str> {
        match &self.subject {
            Subject::Parley { slug, .. } => Some(slug),
            Subject::Ask(_) => None,
        }
    }

    /// Its parley in the store, once the store has it.
    pub fn parley(&self) -> Option<&Parley> {
        match &self.subject {
            Subject::Parley { parley, .. } => parley.as_ref(),
            Subject::Ask(_) => None,
        }
    }

    /// Its ask with no parley.
    pub fn lone(&self) -> Option<&LoneAsk> {
        match &self.subject {
            Subject::Ask(ask) => Some(ask),
            Subject::Parley { .. } => None,
        }
    }

    /// The work item of its top line: the title of its parley, else the work item that it opened with.
    pub fn title(&self) -> &str {
        self.parley().map_or(&self.work, |parley| &parley.title)
    }

    /// Where it is: where its parley is, or on its ask.
    pub fn stage(&self) -> ViewStage<'_> {
        match &self.subject {
            Subject::Parley { parley, .. } => ViewStage::Parley(stage(parley.as_ref())),
            Subject::Ask(ask) => ViewStage::Ask(ask),
        }
    }

    /// Whether the key of `asked` goes to its agent on a question: both keys on a parley, and on an ask only `?`, when
    /// the view has an agent.
    pub fn takes(&self, asked: Asked) -> bool {
        match &self.subject {
            Subject::Parley { .. } => true,
            Subject::Ask(_) => asked == Asked::Explain && self.agent.is_some(),
        }
    }

    /// The question that it shows: the open ask with options of its parley, or its ask.
    pub fn ask(&self) -> Option<&Ask> {
        match &self.subject {
            Subject::Parley { parley, .. } => parley
                .as_ref()
                .and_then(Parley::question)
                .map(|question| &question.ask),
            Subject::Ask(ask) => Some(&ask.ask),
        }
    }

    /// The key of an answer in your own words: `a` with no question, else the key that its question gives.
    pub fn own(&self) -> Option<char> {
        self.ask().map_or(Some('a'), Ask::own)
    }

    /// The keys that answer: the keys of the options of its question, then the key of your own words.
    pub fn letters(&self) -> Vec<char> {
        let options = self.ask().into_iter().flat_map(|ask| &ask.options);

        options.map(|option| option.key).chain(self.own()).collect()
    }

    /// The notes of its links, in the order that the view draws them: on a question and on an ask, of the view and the
    /// title of the ask; on the read-back and the contract, of the goal and of the terms.
    pub fn links(&self) -> Vec<String> {
        let mut texts: Vec<String> = Vec::new();
        match self.stage() {
            ViewStage::Ask(_) | ViewStage::Parley(Stage::Question { .. }) => {
                if let Some(ask) = self.ask() {
                    texts.extend(ask.view.iter().cloned());
                    texts.push(ask.title.clone());
                }
            }
            ViewStage::Parley(Stage::Waiting) => {}
            ViewStage::Parley(Stage::ReadBack | Stage::Contract) => {
                if let Some(parley) = self.parley() {
                    texts.push(parley.goal.clone());
                    for term in parley.terms() {
                        texts.push(format!("{}: {}", term.title, term.label));
                        texts.extend(term.words);
                    }
                }
            }
        }

        texts.iter().flat_map(|text| wiki::notes(text)).collect()
    }

    /// `tab`: selects the next link, and the first one after the last one or with none selected. `shift tab`: selects
    /// the link before, and the last one before the first one or with none selected.
    pub(super) fn tab(&mut self, turn: Turn) {
        let count = self.links().len();
        if count > 0 {
            self.link = Some(match (self.link, turn) {
                (None, Turn::Next) => 0,
                (None, Turn::Back) => count - 1,
                (Some(link), Turn::Next) => (link + 1) % count,
                (Some(link), Turn::Back) => (link + count - 1) % count,
            });
        }
    }

    /// The target of the inputs, when it has an agent.
    fn handle(&self) -> Option<Recipient> {
        let handle = self.agent.clone()?;

        Some(Recipient::Agent(Target::Handle(handle)))
    }

    /// Who the answers are for, which names a failed write: its agent, else the conversation that asks its ask. None
    /// for a parley with no agent, which writes no answer.
    fn target(&self) -> Option<Recipient> {
        self.handle().or_else(|| {
            let asker = self.lone()?.asker.clone();
            Some(Recipient::Agent(Target::Conversation(asker)))
        })
    }

    /// Takes `parley`, its parley in the store. A new stage or a new question scrolls a question to its last rows, and
    /// the terms to their top, drops a sent answer to the ask before and the aside, so that no line of the new ask
    /// shows them, and clears the selected link. The aside belongs to the ask that it answers: the answer to an `A` on
    /// one question does not show under the next one.
    pub(super) fn take(&mut self, parley: Option<Parley>) {
        let Subject::Parley { parley: kept, .. } = &mut self.subject else {
            return;
        };
        let at = |parley: Option<&Parley>| {
            let question = parley.and_then(Parley::question);
            (stage(parley), question.map(|question| question.n))
        };
        let before = at(kept.as_ref());
        *kept = parley;
        let (stage, n) = at(kept.as_ref());

        if before != (stage, n) {
            self.link = None;
            self.aside = None;
            self.scroll = match stage {
                Stage::Question { .. } | Stage::Waiting => ParleyScroll::Last,
                Stage::ReadBack | Stage::Contract => ParleyScroll::Row(0),
            };
            if self
                .sent
                .as_ref()
                .is_some_and(|sent| sent.asked().is_none())
            {
                self.sent = None;
            }
        }
    }

    /// Keeps `sent` as the answer that it sent, and makes its agent busy until its turn ends.
    fn mark(&mut self, sent: Sent) {
        self.sent = Some(sent);
        self.state = ParleyState::Busy;
        self.pending = true;
    }

    /// Keeps `sent`, and gives the input `text` to its agent, which ends with the line of `size`, the room of the view.
    /// A view with no agent sends nothing.
    pub(super) fn send(&mut self, sent: Sent, text: &str, size: ViewSize) -> Option<Reply> {
        let to = self.handle()?;
        self.mark(sent);

        Some(Reply {
            to,
            text: format!("{text}\n{}", size.line()),
        })
    }

    /// Keeps `sent`, and gives the write of `pick` with `words` as the answer of the user to the ask `ask`. A parley
    /// view with no agent writes nothing.
    pub(super) fn answer(
        &mut self,
        sent: Sent,
        ask: AskRef,
        pick: AnswerPick,
        words: Vec<String>,
    ) -> Option<Submit> {
        let to = self.target()?;
        self.mark(sent);

        Some(Submit::Answer {
            to,
            answer: AskAnswer { ask, pick, words },
        })
    }
}

impl Model {
    /// `enter` or `t` on the kurultai `handle` of home: shows the parley view of its parley, with `title` on its top
    /// line, and gives the kurultai to watch.
    pub(super) fn show_kurultai(&mut self, handle: String, title: String) -> Open {
        let slug = self.kurultai_slug(&handle).unwrap_or_default().to_owned();
        self.show_parley(handle, slug, title)
    }

    /// Shows the parley view of the kurultai `handle`, of the parley `slug`, with `title` on its top line, and gives the
    /// kurultai to watch.
    pub(super) fn show_parley(&mut self, handle: String, slug: String, title: String) -> Open {
        let parley = self.parley(&slug).cloned();
        let subject = Subject::Parley { slug, parley: None };
        let mut view = ParleyView::new(Some(handle.clone()), subject, title);
        view.take(parley);
        self.view = View::Parley(Box::new(view));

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

    /// Takes the state of the watch of the kurultai of the parley view, and its answers in entry order, and gives what
    /// it took, or nothing when the view is not open. It takes the last answer of the reply of the watch, and then a new
    /// last answer only while the agent waits. That answer is the aside of the view, with the key of a `?` or an `A`
    /// that it answers. On a question and while the parley waits, a new answer scrolls the view to its last rows, and a
    /// new answer to a `?` or an `A` to its last rows from its label at most. An answer to `A` gives its link. After a
    /// send, an idle state with no new last answer comes before the turn of the send, so the view stays busy and takes
    /// nothing.
    pub fn heard(&mut self, state: ParleyState, answers: &[Said]) -> Option<Took> {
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
        let asked = sent.as_ref().and_then(Sent::asked);
        view.aside = Some(Aside {
            text: last.text.clone(),
            answers: asked,
        });
        if matches!(
            view.stage(),
            ViewStage::Parley(Stage::Question { .. } | Stage::Waiting) | ViewStage::Ask(_)
        ) {
            view.scroll = if asked.is_some() {
                ParleyScroll::FromLabel
            } else {
                ParleyScroll::Last
            };
        }

        Some(Took {
            link: (asked == Some(Asked::Page))
                .then(|| link(&last.text))
                .flatten(),
        })
    }

    /// `enter` in the parley view: the open of the note of the selected link, in every state. Else `ok` to the
    /// read-back while the agent waits, which makes the agent busy, and the new screen on the contract. It gives
    /// nothing on a question and while the parley waits.
    pub(super) fn parley_enter(&mut self) -> Option<Submit> {
        let View::Parley(view) = &mut self.view else {
            return None;
        };

        if let Some(link) = view.link {
            return view.links().get(link).cloned().map(Submit::Vault);
        }

        let Subject::Parley { slug, parley } = &view.subject else {
            return None;
        };

        match stage(parley.as_ref()) {
            Stage::ReadBack if view.state == ParleyState::Idle => {
                let ask = numbered(slug, parley.as_ref()?.read_back()?);
                view.answer(Sent::Ok, ask, AnswerPick::Ok { label: None }, Vec::new())
            }
            Stage::Contract => Some(Submit::Open(Open::Contract(slug.clone()))),
            Stage::Question { .. } | Stage::Waiting | Stage::ReadBack => None,
        }
    }

    /// `↑` or `↓` in the parley view: scrolls the view by a row from `first`, the first row that shows, from the top to
    /// `overflow`, the rows that do not fit.
    pub fn scroll_parley(&mut self, to: Move, first: usize, overflow: usize) {
        if let View::Parley(view) = &mut self.view {
            view.scroll = ParleyScroll::Row(to.scroll(first, overflow));
        }
    }

    /// What the key `key` does in the parley view, while its agent waits: on a question and on an ask, see
    /// `question_answer`; on the read-back, see `read_back_answer`; while the parley waits, see `waiting_answer`; on the
    /// contract, no key sends. A parley view with no agent takes no key, and an ask with no agent takes the keys that
    /// answer it. The view keeps the answer that it sent. A send makes the agent busy at once. Each input to the agent
    /// ends with the line of `size`, the room of the view, and a send of `?` or `A` on a question or an ask scrolls the
    /// view to its last rows.
    pub fn parley_key(&mut self, key: char, size: ViewSize) -> Option<Submit> {
        let View::Parley(view) = &mut self.view else {
            return None;
        };

        if view.state != ParleyState::Idle {
            return None;
        }
        let answer = match &view.subject {
            Subject::Ask(ask) => question_answer(view, AskRef::Id(ask.id), ask.id, key),
            Subject::Parley { slug, parley } => {
                let agent = view.handle()?;
                match stage(parley.as_ref()) {
                    Stage::Question { n, .. } => {
                        let ask = AskRef::Numbered {
                            slug: slug.clone(),
                            n,
                        };
                        question_answer(view, ask, n, key)
                    }
                    Stage::ReadBack => read_back_answer(slug, parley.as_ref(), key),
                    Stage::Waiting => waiting_answer(agent, key),
                    Stage::Contract => Answer::Nothing,
                }
            }
        };

        match answer {
            Answer::Send(text, sent) => {
                if matches!(
                    view.stage(),
                    ViewStage::Parley(Stage::Question { .. }) | ViewStage::Ask(_)
                ) {
                    view.scroll = ParleyScroll::Last;
                }
                view.send(sent, &text, size).map(Submit::Reply)
            }
            Answer::Store(ask, pick, sent) => view.answer(sent, ask, pick, Vec::new()),
            Answer::Draft(to, text) => {
                self.draft = Some(Draft::new(to, OWN_WORDS, text));
                None
            }
            Answer::Nothing => None,
        }
    }

    /// `enter` on the draft of an answer in own words to the ask `ask` of the parley view: marks it as sent, makes the
    /// agent busy, and gives the write of `text` with its label.
    pub(super) fn submit_own(&mut self, ask: AskRef, text: String) -> Option<Submit> {
        let View::Parley(view) = &mut self.view else {
            return None;
        };
        let label = own_label(&text);

        view.answer(
            Sent::Own(text.clone()),
            ask,
            AnswerPick::Own { label },
            vec![text],
        )
    }
}

/// What `key` does on the question `ask` of `view`, which `?` names by `number`: the key of an option writes it, `?`
/// sends `?<number>` and `A` sends, when the view takes them. The key of your own words opens an empty draft, another
/// letter opens a draft with that letter, and another character does nothing.
fn question_answer(view: &ParleyView, ask: AskRef, number: u64, key: char) -> Answer {
    match key {
        EXPLAIN if view.takes(Asked::Explain) => {
            Answer::Send(format!("?{number}"), Sent::Asked(Asked::Explain))
        }
        ARTIFACT if view.takes(Asked::Page) => {
            Answer::Send(ARTIFACT.to_string(), Sent::Asked(Asked::Page))
        }
        EXPLAIN | ARTIFACT => Answer::Nothing,
        key if view
            .ask()
            .into_iter()
            .flat_map(|ask| &ask.options)
            .any(|option| option.key == key) =>
        {
            Answer::Store(ask, AnswerPick::Key { key, label: None }, Sent::Option(key))
        }
        key if !key.is_ascii_alphabetic() => Answer::Nothing,
        key => {
            let text = if Some(key) == view.own() {
                String::new()
            } else {
                key.to_string()
            };
            Answer::Draft(To::Ask(ask), text)
        }
    }
}

/// What `key` does on the read-back of `parley`, the parley `slug`: `?` and `A` send, the key of a correction opens an
/// empty draft of an answer to the read-back, and another character does nothing.
fn read_back_answer(slug: &str, parley: Option<&Parley>, key: char) -> Answer {
    match key {
        EXPLAIN => Answer::Send(EXPLAIN.to_string(), Sent::Asked(Asked::Explain)),
        ARTIFACT => Answer::Send(ARTIFACT.to_string(), Sent::Asked(Asked::Page)),
        CORRECT => match parley.and_then(Parley::read_back) {
            Some(read_back) => Answer::Draft(To::Ask(numbered(slug, read_back)), String::new()),
            None => Answer::Nothing,
        },
        _ => Answer::Nothing,
    }
}

/// What `key` does while the parley waits: `?` and `A` send, `a` opens an empty draft to `kurultai`, another letter
/// opens a draft with that letter, and another character does nothing.
fn waiting_answer(kurultai: Recipient, key: char) -> Answer {
    match key {
        EXPLAIN => Answer::Send(EXPLAIN.to_string(), Sent::Asked(Asked::Explain)),
        ARTIFACT => Answer::Send(ARTIFACT.to_string(), Sent::Asked(Asked::Page)),
        'a' => Answer::Draft(To::Answer(kurultai), String::new()),
        key if key.is_ascii_alphabetic() => Answer::Draft(To::Answer(kurultai), key.to_string()),
        _ => Answer::Nothing,
    }
}

/// Where `parley` is: it waits while the store does not have it.
fn stage(parley: Option<&Parley>) -> Stage {
    parley.map_or(Stage::Waiting, Parley::stage)
}

/// The ask `ask` of the parley `slug` on the wire.
fn numbered(slug: &str, ask: &ParleyAsk) -> AskRef {
    AskRef::Numbered {
        slug: slug.to_owned(),
        n: ask.n,
    }
}
