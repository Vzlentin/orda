//! The app: its start, the update of its model by an event, the reads of the runs, and the watch of the tree.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::Event;

use crate::agents::{Report, Update, Watcher};
use crate::answer::{self, Heard, Listener};
use crate::env::Env;
use crate::keys::{self, Action};
use crate::model::agent::{Note, Noted};
use crate::model::reply::Reply;
use crate::model::{Host, Model, Open, View};
use crate::parley;
use crate::pi::{self, Looked};
use crate::preview::{self, Folder, Outlined, Previewed, Ran};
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
    /// The workflows of the new screen.
    Outline(Outlined),
    /// The read of a map before a run.
    Preview(Previewed),
    /// The end of the start of a run from a map before the run.
    Ran(Ran),
}

impl From<Outlined> for Message {
    fn from(outlined: Outlined) -> Message {
        Message::Outline(outlined)
    }
}

impl From<Previewed> for Message {
    fn from(previewed: Previewed) -> Message {
        Message::Preview(previewed)
    }
}

impl From<Ran> for Message {
    fn from(ran: Ran) -> Message {
        Message::Ran(ran)
    }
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
/// the selected project, the thread that watches the parley of the parley view, and the temporary folder of the map
/// before a run that shows, with the threads that use such folders.
#[derive(Debug)]
pub struct App {
    env: Env,
    model: Model,
    reader: Reader,
    watcher: Watcher,
    listener: Option<Listener>,
    /// The folder of the map before a run that shows, with the ID of the map.
    folder: Option<(u64, Arc<Folder>)>,
    /// The threads that read a map before a run or start its run, which the app waits for when it ends, so that their
    /// folders go.
    threads: Vec<JoinHandle<()>>,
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
            folder: None,
            threads: Vec::new(),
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
    /// a thread, and an answer is sent on a thread. `n` reads the parley files for the new screen, and its workflows on a
    /// thread. `enter` there starts its agent, or reads the map before a run of its workflow, on a thread. `R` on that
    /// map starts the run on a thread, and `enter` in its list of `+` and `-` write the script of its chain.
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
                    let project = self.model.project().clone();
                    preview::list(self.env.clone(), project, self.sender.clone());
                }
            }
            Some(Action::Run) => {
                let open = self.model.run();
                self.read(open);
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
            Some(Action::Add) => self.model.open_adding(),
            Some(Action::Remove) => {
                let open = self.model.remove_from_chain();
                self.read(open);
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
        self.keep_folder();

        Flow::Continue
    }

    /// Drops the folder of a map before a run that no longer shows.
    fn keep_folder(&mut self) {
        if self
            .folder
            .as_ref()
            .is_some_and(|(id, _)| Some(*id) != self.model.preview_id())
        {
            self.folder = None;
        }
    }

    /// Starts the read of what `open` opens: the map of a run, the look at an agent, the watch of a parley, or the start
    /// of an agent, which first starts the host when none runs. The script of a chain goes into the folder of its map at
    /// once, as the new screen reads the parley files.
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
            Some(Open::Preview { id, workflow }) => {
                let thread =
                    preview::read(self.env.clone(), project, id, workflow, self.sender.clone());
                self.keep(thread);
            }
            Some(Open::Chain { id, script }) => {
                if let Some((_, folder)) = self.folder.as_ref().filter(|(folder, _)| *folder == id)
                    && let Err(error) = preview::write_chain(folder, script.as_deref())
                {
                    self.model.noted(&project.name, Note::Failed(error));
                }
            }
            Some(Open::Run(launch)) => {
                if let Some((_, folder)) = self.folder.as_ref().filter(|(id, _)| *id == launch.id) {
                    let thread = preview::run(
                        self.env.clone(),
                        project,
                        launch.id,
                        Arc::clone(folder),
                        launch.args,
                        self.sender.clone(),
                    );
                    self.keep(thread);
                }
            }
            None => {}
        }
    }

    /// Keeps `thread`, which uses a folder, to wait for it when the app ends, and drops the threads that ended.
    fn keep(&mut self, thread: JoinHandle<()>) {
        self.threads.retain(|thread| !thread.is_finished());
        self.threads.push(thread);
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
                Message::Outline(outlined) => {
                    self.model.outlined(&outlined.project, outlined.workflows)
                }
                Message::Preview(previewed) => self.previewed(previewed),
                Message::Ran(ran) => {
                    let ok = ran.started.is_ok();
                    let took = self.model.ran(&ran.project, ran.id, ran.started);

                    if took && ok {
                        self.reader.ask(Ask::Again);
                    }
                    took
                }
            };
            self.keep_folder();
        }
    }

    /// Takes the read of a map before a run, and keeps its folder while the map shows.
    fn previewed(&mut self, previewed: Previewed) -> bool {
        let Previewed { project, id, read } = previewed;

        match read {
            Ok((folder, plan)) => {
                let took = self.model.previewed(&project, id, Ok(plan));

                if took {
                    self.folder = Some((id, folder));
                }
                took
            }
            Err(error) => self.model.previewed(&project, id, Err(error)),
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

impl Drop for App {
    /// Waits for the threads that use a folder of a map before a run, so that the folders go before the process ends.
    fn drop(&mut self) {
        self.folder = None;

        for thread in self.threads.drain(..) {
            // A thread that panicked has nothing more to remove.
            let _ = thread.join();
        }
    }
}
