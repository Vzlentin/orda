//! The app: its start, the update of its model by an event, the reads of the runs, and the watch of the tree.

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use ratatui::crossterm::event::Event;

use crate::agents::{Report, Update, Watcher};
use crate::answer::{self, Heard, Listener};
use crate::env::Env;
use crate::keys::{self, Action};
use crate::model::agent::Noted;
use crate::model::reply::Reply;
use crate::model::{Host, Model, Open, View};
use crate::parley;
use crate::pi::{self, Looked};
use crate::projects::{self, Error};
use crate::runs::{self, Ask, Opened, Read, Reader};
use crate::start::{self, Started};

/// What the loop does after an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Quit,
}

/// What the threads of the app send to it.
#[derive(Debug)]
pub enum Message {
    /// A read of the runs.
    Read(Read),
    /// An update of the watch of the tree.
    Agents(Report),
    /// A read of the map of a run.
    Map(Opened),
    /// What the host says of the agent of the agent view.
    Look(Looked),
    /// A note for the key line, such as the error of an `o` or of a send.
    Note(Noted),
    /// What the watch of the parley of the parley view says.
    Heard(Heard),
    /// The end of a start from the new screen.
    Started(Started),
}

impl From<Started> for Message {
    fn from(started: Started) -> Message {
        Message::Started(started)
    }
}

impl From<Looked> for Message {
    fn from(looked: Looked) -> Message {
        Message::Look(looked)
    }
}

impl From<Noted> for Message {
    fn from(noted: Noted) -> Message {
        Message::Note(noted)
    }
}

impl From<Heard> for Message {
    fn from(heard: Heard) -> Message {
        Message::Heard(heard)
    }
}

impl From<Read> for Message {
    fn from(read: Read) -> Message {
        Message::Read(read)
    }
}

impl From<Opened> for Message {
    fn from(opened: Opened) -> Message {
        Message::Map(opened)
    }
}

impl From<Report> for Message {
    fn from(report: Report) -> Message {
        Message::Agents(report)
    }
}

/// The model, the environment that its reads use, the thread that reads the runs, the thread that watches the tree of
/// the selected project, and the thread that watches the parley of the parley view.
#[derive(Debug)]
pub struct App {
    env: Env,
    model: Model,
    reader: Reader,
    watcher: Watcher,
    listener: Option<Listener>,
    sender: Sender<Message>,
    messages: Receiver<Message>,
}

impl App {
    /// The app on the project of `orda [<project>]`, with its branch, a first read of its runs that runs, and the watch
    /// of its tree.
    pub fn start(env: Env, arg: Option<&str>) -> Result<App, Error> {
        let projects = projects::read(&env)?;
        let current = projects::resolve(&projects, arg, &env)?;
        let branch = projects::branch(&projects[current], &env);
        let model = Model::new(projects, current, branch);
        let (sender, messages) = mpsc::channel();
        let reader = Reader::start(env.clone(), model.project().clone(), sender.clone());
        let watcher = Watcher::start(env.clone(), model.project().name.clone(), sender.clone());

        Ok(App {
            env,
            model,
            reader,
            watcher,
            listener: None,
            sender,
            messages,
        })
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    /// Applies the action of `event`. A key clears the note. A digit selects the project at its place and reads its
    /// branch, and does nothing when no project is there. A digit that changes the project asks for a read of its
    /// runs, and watches its tree. `enter` on a run reads its map on a thread, `enter` on an agent looks at it on a
    /// thread, and `enter` or `t` on a parley watches it on a thread until its view closes. `o` opens an agent in Pi on
    /// a thread, and an answer is sent on a thread. `n` reads the parley files for the new screen, and `enter` there
    /// starts its agent on a thread.
    pub fn update(&mut self, event: &Event) -> Flow {
        let Event::Key(key) = event else {
            return Flow::Continue;
        };
        self.model.clear_note();

        match keys::action(key, self.model.mode()) {
            Some(Action::Quit) => return Flow::Quit,
            Some(Action::Project(index)) => {
                let Some(project) = self.model.projects().get(index) else {
                    return Flow::Continue;
                };
                let branch = projects::branch(project, &self.env);

                if self.model.select(index, branch) {
                    let project = self.model.project().clone();
                    self.watcher =
                        Watcher::start(self.env.clone(), project.name.clone(), self.sender.clone());
                    self.reader.ask(Ask::Project(project));
                }
            }
            Some(Action::Tab) => self.model.tab(),
            Some(Action::Open) => {
                let open = self.model.open();
                self.read(open);
            }
            Some(Action::Answer) => {
                let open = self.model.answer();
                self.read(open);
            }
            Some(Action::New) => {
                if *self.model.view() == View::Home {
                    self.model.open_new(parley::shelf(&self.env));
                }
            }
            Some(Action::Submit) => {
                let reply = self.model.submit();
                self.send(reply);
            }
            Some(Action::Parley(key)) => {
                let reply = self.model.parley_key(key);
                self.send(reply);
            }
            Some(Action::Pi) => {
                if let Some(pick) = self.model.pi() {
                    let project = self.model.project().clone();
                    pi::launch(self.env.clone(), project, pick, self.sender.clone());
                }
            }
            Some(Action::Back) => self.model.back(),
            Some(Action::Move(to)) => self.model.move_cursor(to),
            Some(Action::Filter) => self.model.open_filter(),
            Some(Action::Edit(edit)) => self.model.edit(edit),
            None => {}
        }

        if !matches!(self.model.view(), View::Parley(_)) {
            self.listener = None;
        }

        Flow::Continue
    }

    /// Starts the read of what `open` opens: the map of a run, the look at an agent, the watch of a parley, or the start
    /// of an agent, which first starts the host when none runs.
    fn read(&mut self, open: Option<Open>) {
        let project = self.model.project().clone();

        match open {
            Some(Open::Map(id)) => {
                runs::open(self.env.clone(), project, id, self.sender.clone());
            }
            Some(Open::Agent(target)) => {
                pi::look(self.env.clone(), project.name, target, self.sender.clone());
            }
            Some(Open::Parley(handle)) => {
                self.listener = Some(answer::listen(
                    self.env.clone(),
                    project.name,
                    handle,
                    self.sender.clone(),
                ));
            }
            Some(Open::Start(begin)) => {
                start::spawn(self.env.clone(), project, begin, self.sender.clone());
            }
            None => {}
        }
    }

    /// Sends `reply`, when there is one, on a thread.
    fn send(&self, reply: Option<Reply>) {
        if let Some(reply) = reply {
            let project = self.model.project().clone();
            answer::send(self.env.clone(), project, reply, self.sender.clone());
        }
    }

    /// Takes the messages that came, after a wait of at most `timeout` for a message of the selected project, and gives
    /// whether such a message came. While the watch of the tree runs, the runs are read again after an update of a run
    /// node and not on the timer.
    pub fn receive(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut taken = false;

        loop {
            let wait = if taken {
                Duration::ZERO
            } else {
                deadline.saturating_duration_since(Instant::now())
            };

            let Ok(message) = self.messages.recv_timeout(wait) else {
                return taken;
            };

            taken |= match message {
                Message::Read(read) => self.model.read(&read.project, read.runs),
                Message::Agents(report) => self.take(report),
                Message::Map(opened) => self.model.opened(&opened.project, &opened.id, opened.tree),
                Message::Look(looked) => looked
                    .seen
                    .is_some_and(|seen| self.model.looked(&looked.project, &looked.target, seen)),
                Message::Note(noted) => self.model.noted(&noted.project, noted.note),
                Message::Heard(heard) => {
                    self.listener
                        .as_ref()
                        .is_some_and(|listener| listener.id() == heard.listener)
                        && self.model.heard(heard.state, heard.said)
                }
                Message::Started(started) => self.started(started),
            };
        }
    }

    /// Takes the end of a start, and gives whether it is of the selected project. A start that succeeded while no watch
    /// of the tree runs starts the watch again at once, so that its agent shows without the wait before the next try.
    /// A parley that started is watched for its view.
    fn started(&mut self, started: Started) -> bool {
        let ok = started.begun.is_ok();
        let open = self.model.started(&started.project, started.begun);

        if started.project != self.model.project().name {
            return false;
        }
        if ok && !matches!(self.model.host(), Host::Watched(_)) {
            self.watcher = Watcher::start(
                self.env.clone(),
                started.project.clone(),
                self.sender.clone(),
            );
        }
        self.read(open);

        true
    }

    /// Takes `report` when it is of the watcher of the selected project, and gives whether it took it. The runs are read
    /// on the timer only while no watch runs.
    fn take(&mut self, report: Report) -> bool {
        if report.watcher != self.watcher.id() {
            return false;
        }

        match report.update {
            Update::Host(host) => {
                let watched = matches!(host, Host::Watched(_));

                if watched != matches!(self.model.host(), Host::Watched(_)) {
                    self.reader.ask(Ask::Timed(!watched));
                }
                self.model.set_host(host);
            }
            Update::Runs => self.reader.ask(Ask::Again),
        }

        true
    }
}
