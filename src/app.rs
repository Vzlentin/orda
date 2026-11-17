//! The app: its start, the update of its model by an event, the keys held while a map reads, the reads of the runs, the
//! watches of the tree and of the store, the watch of the agent of the parley view, and the stop of the kurultais that
//! the model gives. Also the requests, answers and writes that it gives to the queue, the reads of the vault, and the
//! temporary folder of the map before a run. The editor is in `editor`.

mod editor;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{Event, KeyEvent};
use ratatui::layout::Size;

use crate::agents::{self, Update};
use crate::answer::{self, Heard, Listener, Unsent};
use crate::clipboard;
use crate::edit::{self, Edited};
use crate::env::{Env, Program};
use crate::keys::{self, Action};
use crate::link;
use crate::model::agent::{Note, Noted};
use crate::model::knowledge::StoreView;
use crate::model::message::Pasted;
use crate::model::read::Read as State;
use crate::model::reply::{Reply, Submit};
use crate::model::{Host, Model, Open, View};
use crate::pi::{self, Looked};
use crate::preview::{self, Folder, Outlined, Previewed, Ran};
use crate::project::{self, AddedThread, LoggedMessage, ReadThread, Request, Store};
use crate::projects::{self, Error};
use crate::queue::Queue;
use crate::runs::{self, Ask, Logged, Opened, Read, Reader};
use crate::start::{self, Started};
use crate::vault::{self, Checked, Tracked, Writer};
use crate::views;
use crate::watch::{Link, Report, Watcher};

/// What the loop does after an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Quit,
    /// The editor runs in the terminal of Orda: the loop leaves the screen, calls `App::edit`, and draws again.
    Edit,
}

/// What the threads of the app send to it.
#[derive(Debug)]
pub enum Message {
    /// A read of the runs.
    Read(Read),
    /// An update of the watch of the tree.
    Agents(Report<Update>),
    /// A state of the watch of the store.
    Store(Report<Link<Store>>),
    /// The read of a thread of the store.
    Thread(ReadThread),
    /// A read of the map of a run.
    Map(Opened),
    /// A read of a log of a run.
    Log(Logged),
    /// What the host says of the agent of the agent view.
    Look(Looked),
    /// A note for the key line, such as the error of an `o` or of an editor.
    Note(Noted),
    /// What the watch of the kurultai of the parley view says.
    Heard(Heard),
    /// The failure of the send of an answer.
    Unsent(Unsent),
    /// The end of a start from the new screen.
    Started(Started),
    /// The workflows of the new screen.
    Outline(Outlined),
    /// The read of a map before a run.
    Preview(Previewed),
    /// The end of the start of a run from a map before the run.
    Ran(Ran),
    /// A change of a prompt or a script of a map before a run by the editor.
    Edited(Edited),
    /// The end of a Git step of the folder of a project.
    Git(Tracked),
    /// The end of a check of the structure of the vault of a project.
    Checked(Checked),
    /// A thread that a `thread add` started.
    Added(AddedThread),
    /// A thread where a `message log` added a message.
    Said(LoggedMessage),
    /// The end of the read of the clipboard of `ctrl-v`.
    Pasted(Pasted),
}

impl From<Pasted> for Message {
    fn from(pasted: Pasted) -> Message {
        Message::Pasted(pasted)
    }
}

impl From<LoggedMessage> for Message {
    fn from(logged: LoggedMessage) -> Message {
        Message::Said(logged)
    }
}

impl From<AddedThread> for Message {
    fn from(added: AddedThread) -> Message {
        Message::Added(added)
    }
}

impl From<Checked> for Message {
    fn from(checked: Checked) -> Message {
        Message::Checked(checked)
    }
}

impl From<Tracked> for Message {
    fn from(tracked: Tracked) -> Message {
        Message::Git(tracked)
    }
}

impl From<Edited> for Message {
    fn from(edited: Edited) -> Message {
        Message::Edited(edited)
    }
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

impl From<Unsent> for Message {
    fn from(unsent: Unsent) -> Message {
        Message::Unsent(unsent)
    }
}

impl From<Read> for Message {
    fn from(read: Read) -> Message {
        Message::Read(read)
    }
}

impl From<Logged> for Message {
    fn from(logged: Logged) -> Message {
        Message::Log(logged)
    }
}

impl From<Opened> for Message {
    fn from(opened: Opened) -> Message {
        Message::Map(opened)
    }
}

impl From<Report<Link<Store>>> for Message {
    fn from(report: Report<Link<Store>>) -> Message {
        Message::Store(report)
    }
}

impl From<ReadThread> for Message {
    fn from(read: ReadThread) -> Message {
        Message::Thread(read)
    }
}

impl From<Report<Update>> for Message {
    fn from(report: Report<Update>) -> Message {
        Message::Agents(report)
    }
}

/// The watches of the tree and of the store of one project, and the check of the structure of its vault.
#[derive(Debug)]
struct Watches {
    tree: Watcher,
    store: Watcher,
    _vault: vault::Checker,
}

impl Watches {
    /// Starts the watches of `project` and the check of its vault, which send their reports to `sender`.
    fn start(env: &Env, project: &str, sender: &Sender<Message>) -> Watches {
        Watches {
            tree: agents::watch(env.clone(), project.to_owned(), sender.clone()),
            store: project::watch(env.clone(), project.to_owned(), sender.clone()),
            _vault: vault::check(env.clone(), project.to_owned(), sender.clone()),
        }
    }
}

/// The model, the environment that its reads use, the thread that reads the runs, the threads that watch the tree and
/// the store of the selected project, the thread that watches the kurultai of the parley view, and the temporary folder of the map
/// before a run that shows, with the threads that use such folders.
#[derive(Debug)]
pub struct App {
    env: Env,
    model: Model,
    reader: Reader,
    watches: Watches,
    /// The thread that makes the folders of the projects and writes their `rules.md`.
    writer: Writer,
    /// The thread that sends the requests of the keys in order.
    queue: Queue<Message>,
    listener: Option<Listener>,
    /// The folder of the map before a run that shows, with the ID of the map.
    folder: Option<(u64, Arc<Folder>)>,
    /// The threads that read a map before a run, start its run, or edit a file of its folder, which the app waits for
    /// when it ends, so that their folders go.
    threads: Vec<JoinHandle<()>>,
    /// The file that the editor opens in the terminal of Orda at the next `edit`, with that editor.
    editing: Option<(editor::Editing, Program)>,
    /// The size of the terminal at the last resize, 0x0 before the first.
    size: Size,
    /// The keys of a move or `enter` that came while the map read, in order, which act when its read ends.
    held: Vec<KeyEvent>,
    /// The files of the folder that an editor beside Orda has open, each one read for its changes.
    watched: BTreeSet<PathBuf>,
    sender: Sender<Message>,
    messages: Receiver<Message>,
}

impl App {
    /// The app on the project of `orda [<project>]`, with its branch, a first read of its runs that runs, the watches
    /// of its tree and its store, and the make of its folder on the thread of the writer.
    pub fn start(env: Env, arg: Option<&str>) -> Result<App, Error> {
        let projects = projects::read(&env)?;
        let current = projects::resolve(&projects, arg, &env)?;
        let branch = projects::branch(&projects[current], &env);
        let model = Model::new(projects, current, branch, env.zone, env.clock.now());
        let (sender, messages) = mpsc::channel();
        let reader = Reader::start(env.clone(), model.project().clone(), sender.clone());
        let watches = Watches::start(&env, &model.project().name, &sender);
        let writer = Writer::start(env.clone(), sender.clone());
        writer.make(&model.project().name);
        let queue = Queue::start(env.clone(), sender.clone());

        Ok(App {
            env,
            model,
            reader,
            watches,
            writer,
            queue,
            listener: None,
            folder: None,
            threads: Vec::new(),
            editing: None,
            size: Size::default(),
            held: Vec::new(),
            watched: BTreeSet::new(),
            sender,
            messages,
        })
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    /// Keeps the terminal `size`: the room of the parley view, for the line that its answers and its start give, and
    /// the rows of the parley and agent views that do not fit, for their scroll.
    pub fn resize(&mut self, size: Size) {
        self.size = size;
    }

    /// Applies the action of `event`. A resize keeps the size of the terminal. A paste types in the open field, as
    /// `Model::paste` says, and is never held. A key clears the note. A digit selects
    /// the project at its place and reads its branch, and does nothing when no project is there. A digit that changes
    /// the project asks for a read of its runs, watches its tree and its store, and makes its folder. `enter` on a run reads its map on a thread,
    /// `l` on a map and `enter` on a call line of a log read a log on a thread,
    /// `enter` on an agent looks at it on a thread, and `enter` or `t` on a kurultai watches it on a thread until its
    /// view closes. `o` opens an agent in Pi on a thread, and an answer is sent, or written into the store, on the
    /// thread of the queue. `n` reads the workflows of the new screen on a thread. `enter` there starts its agent, or reads the map before a run
    /// of its workflow, on a thread. `R` on that map starts the run on a thread, `enter` in its list of `+` and `-`
    /// write the script of its chain, `enter` on the draft line of `m` writes the table of the models of its roles, and
    /// `s` saves its changes. `p` and `e` open a file of its folder in the editor beside Orda in hc, else they give
    /// `Flow::Edit`. `y`, `x` and `u` on a held action or a wait of home send its request to the store on the thread of
    /// the queue. `K`, and `enter` on an open rule of home, open the knowledge screen and read the names of the notes of
    /// the vault. `enter` on a wait or a thread reads the thread on a thread,
    /// and on a rule with a thread reads that thread for its source. On the rules of the knowledge screen, `y` and `x` decide and
    /// retire a rule, `d` then `y` deletes it, and `enter` on the edit field of `t` or `c` edits or creates it, each
    /// request to the store on the thread of the queue. On the people, `enter` on the edit field of `c` adds a person
    /// on the thread of the queue, and `enter` on a person reads its note. `e` on a person page opens its note in the
    /// editor, as `p` and `e` on a map before a run do. Each check of the vault reads the note of a person page again.
    /// `enter` on the edit field of `n` on a person starts a thread on the thread of the queue, and the thread that it
    /// starts opens and reads. `enter` in the list of `+` of a thread adds its person on the thread of the queue.
    /// `ctrl-v` in the field of a message reads the image of the clipboard on a thread, and an image that no field
    /// takes goes from the vault.
    /// A terminal key acts as the keys of `keys::split`, in order, until one gives a flow other than `Flow::Continue`.
    pub fn update(&mut self, event: &Event) -> Flow {
        let key = match event {
            Event::Key(key) => key,
            Event::Resize(columns, rows) => {
                self.resize(Size::new(*columns, *rows));
                return Flow::Continue;
            }
            Event::Paste(text) => {
                self.model.paste(text);
                return Flow::Continue;
            }
            _ => return Flow::Continue,
        };
        for key in keys::split(key) {
            let flow = self.key(&key);
            if flow != Flow::Continue {
                return flow;
            }
        }
        Flow::Continue
    }

    /// Updates the model by one key.
    fn key(&mut self, key: &KeyEvent) -> Flow {
        self.model.clear_note();
        let action = keys::action(key, self.model.mode());

        if matches!(self.model.view(), View::Map(map) if map.walk.state == State::Reading) {
            if matches!(action, Some(Action::Move(_) | Action::Open)) {
                self.held.push(*key);
                return Flow::Continue;
            }
            self.held.clear();
        }

        match action {
            Some(Action::Quit) => return Flow::Quit,
            Some(Action::Project(index)) => {
                let Some(project) = self.model.projects().get(index) else {
                    return Flow::Continue;
                };
                let branch = projects::branch(project, &self.env);

                if self.model.select(index, branch) {
                    let project = self.model.project().clone();
                    self.watches = Watches::start(&self.env, &project.name, &self.sender);
                    self.writer.make(&project.name);
                    self.reader.ask(Ask::Project(project));
                }
            }
            Some(Action::Tab(turn)) => self.model.tab(turn),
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
                    self.model.open_new();
                    let project = self.model.project().clone();
                    preview::list(self.env.clone(), project, self.sender.clone());
                } else {
                    self.model.open_thread_line();
                }
            }
            Some(Action::Run) => {
                let open = self.model.run().or_else(|| self.model.resume());
                self.read(open);
            }
            Some(Action::Submit) => {
                let submit = self.model.submit(views::parley_size(self.size));
                self.submit(submit);
            }
            Some(Action::Parley(key)) => {
                let submit = self.model.parley_key(key, views::parley_size(self.size));
                self.submit(submit);
            }
            Some(Action::Pi) => {
                if let Some(pick) = self.model.pi() {
                    let project = self.model.project().clone();
                    pi::launch(self.env.clone(), project, pick, self.sender.clone());
                }
            }
            Some(Action::Heard) => self.model.reply(),
            Some(Action::Add) => self.model.add(),
            Some(Action::Remove) => {
                let open = self.model.remove_from_chain();
                self.read(open);
            }
            Some(Action::Model) => self.model.open_model_line(),
            Some(Action::Prompt) => {
                let open = self.model.prompt();
                self.read(open);
            }
            Some(Action::Editor) => {
                let open = self.model.editor();
                self.read(open);
            }
            Some(Action::Image) => {
                if let Some(thread) = self.model.image_thread() {
                    let project = self.model.project().name.clone();
                    clipboard::paste(self.env.clone(), project, thread, self.sender.clone());
                }
            }
            Some(Action::Person) => self.model.open_person_line(),
            Some(Action::Save) => {
                let open = self.model.save();
                self.read(open);
            }
            Some(Action::Store(key)) => {
                let request = self.model.store_key(key);
                self.change(request);
            }
            Some(Action::Rule(key)) => {
                let request = self.model.rule_key(key);
                self.change(request);
            }
            Some(Action::Confirm(yes)) => {
                let submit = self.model.confirm(yes);
                self.submit(submit);
            }
            Some(Action::Land) => self.model.land(),
            Some(Action::Knowledge) => {
                let open = self.model.open_knowledge();
                self.read(open);
            }
            Some(Action::Index) if !views::short(self.size.width) => self.model.fold_index(),
            Some(Action::Index) => {}
            Some(Action::Log) => {
                let open = self.model.open_log();
                self.read(open);
            }
            Some(Action::Back) => self.model.back(),
            Some(Action::Move(to)) => match self.model.view() {
                View::Parley(view) => {
                    let room = views::parley_size(self.size);
                    let (first, overflow) = views::parley::shown(view, room);
                    self.model.scroll_parley(to, first, overflow);
                }
                View::Agent(view) => {
                    let (first, overflow) = views::agent::shown(view, self.size);
                    self.model.scroll_agent(to, first, overflow);
                }
                View::Store(view) if let StoreView::Note(view) = view.as_ref() => {
                    let (first, overflow) = views::note::shown(&self.model, view, self.size);
                    self.model.scroll_note(to, first, overflow);
                }
                View::Log(view) => match views::log::shown(view, self.size) {
                    Some((first, overflow)) => self.model.scroll_call(to, first, overflow),
                    None => self.model.move_step(to),
                },
                View::Map(_) if views::short(self.size.width) => self.model.move_list(to),
                View::Preview(_) if views::short(self.size.width) => {
                    self.model.move_preview_list(to);
                }
                _ => self.model.move_cursor(to),
            },
            Some(Action::Filter) => self.model.open_filter(),
            Some(Action::Edit(edit)) => self.model.edit(edit),
            None => {}
        }

        self.unlisten();
        self.keep_folder();

        if self.editing.is_some() {
            return Flow::Edit;
        }
        Flow::Continue
    }

    /// Drops the folder of a map before a run that no longer shows, and forgets the files that it had open.
    fn keep_folder(&mut self) {
        if self
            .folder
            .as_ref()
            .is_some_and(|(id, _)| Some(*id) != self.model.preview_id())
        {
            self.folder = None;
            self.watched.clear();
        }
    }

    /// The folder of the map before a run `id`, while it shows.
    fn folder(&self, id: u64) -> Option<&Arc<Folder>> {
        self.folder
            .as_ref()
            .filter(|(folder, _)| *folder == id)
            .map(|(_, folder)| folder)
    }

    /// Starts the read of what `open` opens: the map of a run, the look at an agent, the watch of a kurultai, the read of
    /// a thread, also for the source of a rule, the resume of a run, which asks the reader to read the runs again when
    /// it succeeds, or the start of an agent, which first starts the host when none runs. The new screen on a
    /// contract reads the workflows on a thread. The script of a chain goes into the folder of its map, the names of
    /// the notes of the vault with its index into the knowledge screen, and the text of a note into its view, at once,
    /// with an empty text for the note of a person page that the vault does not have. The add of a person to a thread
    /// goes to the queue.
    fn read(&mut self, open: Option<Open>) {
        let project = self.model.project().clone();

        match open {
            Some(Open::Map(id)) => {
                runs::open(self.env.clone(), project, id, self.sender.clone());
            }
            Some(Open::Log(read)) => {
                runs::log(self.env.clone(), project, read, self.sender.clone());
            }
            Some(Open::Thread(id)) => {
                project::read(self.env.clone(), project.name, id, self.sender.clone());
            }
            Some(Open::Notes) => match vault::listing(&self.env, &project.name) {
                Ok((notes, index)) => self.model.set_notes(notes, index.as_deref()),
                Err(error) => {
                    self.model.noted(&project.name, Note::Failed(error));
                }
            },
            Some(Open::Note(name)) => {
                let text = vault::read(&self.env, &project.name, &name);
                self.model.set_note(&name, text);
            }
            Some(Open::Person) => {
                self.reread_person();
            }
            Some(Open::EditNote { name, text }) => {
                self.open_note_editor(&project.name, &name, &text)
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
            Some(Open::Contract(slug)) => {
                self.model.open_contract(&slug);
                preview::list(self.env.clone(), project, self.sender.clone());
            }
            Some(Open::Start(begin)) => {
                start::spawn(
                    self.env.clone(),
                    project,
                    begin,
                    views::parley_size(self.size),
                    self.sender.clone(),
                );
            }
            Some(Open::Preview { id, workflow }) => {
                let thread =
                    preview::read(self.env.clone(), project, id, workflow, self.sender.clone());
                self.keep(thread);
            }
            Some(Open::Chain { id, script }) => {
                if let Some(folder) = self.folder(id)
                    && let Err(error) = preview::write_chain(folder, script.as_deref())
                {
                    self.model.noted(&project.name, Note::Failed(error));
                }
            }
            Some(Open::Role { id, role, fields }) => {
                if let Some(folder) = self.folder(id)
                    && let Err(error) = edit::write_role(folder, &role, &fields)
                {
                    self.model.noted(&project.name, Note::Failed(error));
                }
            }
            Some(Open::Edit { id, part }) => self.open_editor(project, id, part),
            Some(Open::ThreadFile(file)) => self.open_thread_editor(&project.name, file),
            Some(Open::Save { id, changes }) => {
                if let Some(folder) = self.folder(id) {
                    match edit::save(&self.env, folder, &changes) {
                        Ok(()) => self.model.saved(id),
                        Err(error) => {
                            self.model.noted(&project.name, Note::Failed(error));
                        }
                    }
                }
            }
            Some(Open::Resume(id)) => {
                let reader = self.reader.clone();
                self.queue.run(move |env, sender| {
                    runs::resume(env, project, &id, &reader, sender);
                });
            }
            Some(Open::Join { id, person }) => self.change(Some(Request::Join { id, person })),
            Some(Open::Land(id)) => {
                let reader = self.reader.clone();
                self.queue.run(move |env, sender| {
                    runs::land(env, project, &id, &reader, sender);
                });
            }
            Some(Open::Run(launch)) => {
                if let Some(folder) = self.folder(launch.id) {
                    let thread = preview::run(
                        self.env.clone(),
                        project,
                        Arc::clone(folder),
                        launch,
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

    /// Takes what `enter` or a key gives on the draft line or in the parley view: an answer to send, an answer to
    /// write into the store on the thread of the queue, what to open, or a note of the vault to open in the walk of the
    /// vault, which gives a hint when the vault does not have it.
    fn submit(&mut self, submit: Option<Submit>) {
        match submit {
            Some(Submit::Reply(reply)) => self.send(Some(reply)),
            Some(Submit::Answer { to, answer }) => {
                let project = self.model.project().name.clone();
                self.queue
                    .run(move |env, sender| answer::answer(env, project, to, answer, sender));
            }
            Some(Submit::Open(open)) => self.read(Some(open)),
            Some(Submit::Request(request)) => self.change(Some(request)),
            Some(Submit::Vault(name)) => {
                let project = self.model.project().name.clone();
                match vault::listing(&self.env, &project) {
                    Ok((notes, index)) => {
                        let open = self.model.open_vault_note(&name, notes, index.as_deref());
                        self.read(open);
                    }
                    Err(error) => {
                        self.model.noted(&project, Note::Failed(error));
                    }
                }
            }
            None => {}
        }
    }

    /// Sends `request`, when there is one, to the store of the selected project on the thread of the queue.
    fn change(&self, request: Option<Request>) {
        if let Some(request) = request {
            let project = self.model.project().name.clone();
            self.queue
                .run(move |env, sender| project::send(env, project, request, sender));
        }
    }

    /// Sends `reply`, when there is one, on the thread of the queue.
    fn send(&self, reply: Option<Reply>) {
        if let Some(reply) = reply {
            let project = self.model.project().clone();
            self.queue
                .run(move |env, sender| answer::send(env, project, reply, sender));
        }
    }

    /// Takes a read of the runs, and gives whether it is of the selected project. Each read that it takes reads the map
    /// of a run that has not ended again, the agent of the agent view and the page of the log view, each on a thread.
    /// Each read, also a failed one, commits the changes of the folder of its project on the thread of the writer.
    fn read_runs(&mut self, read: Read) -> bool {
        self.writer.commit(&read.project);
        let took = self.model.read(&read.project, read.runs);

        if took && let Some(id) = self.model.follow() {
            let project = self.model.project().clone();
            runs::open(self.env.clone(), project, id, self.sender.clone());
        }
        if took {
            self.reread();
        }
        took
    }

    /// Reads the agent of the agent view again, while it has not ended, and the page of the log view, while its run has
    /// not ended, each on a thread when no read of it runs.
    fn reread(&mut self) {
        if let Some(target) = self.model.reread_agent() {
            let project = self.model.project().name.clone();
            pi::look(self.env.clone(), project, target, self.sender.clone());
        }
        if let Some(read) = self.model.reread_log() {
            let project = self.model.project().clone();
            runs::log(self.env.clone(), project, read, self.sender.clone());
        }
    }

    /// Applies the keys held while the map read, in order, when the map is ready, and drops them when its read failed.
    fn release(&mut self) {
        let held = std::mem::take(&mut self.held);

        if matches!(self.model.view(), View::Map(map) if map.walk.state.ready().is_some()) {
            for key in held {
                self.update(&Event::Key(key));
            }
        }
    }

    /// Takes the messages that came, after a wait of at most `timeout` for a message of the selected project, and gives
    /// whether such a message came. While the watch of the tree runs, the runs are read
    /// again after an update of a run node or of a node under one, and not on the timer. It first sets the time now of
    /// the model.
    pub fn receive(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut taken = false;
        self.model.set_now(self.env.clock.now());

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
                Message::Read(read) => self.read_runs(read),
                Message::Agents(report) => self.take(report),
                Message::Store(report) => self.take_store(report),
                Message::Thread(read) => {
                    self.model
                        .read_thread(&read.project, read.thread, read.read)
                }
                Message::Added(added) => {
                    let open = self.model.added_thread(&added.project, &added.thread);
                    let took = open.is_some();
                    self.read(open);
                    took
                }
                Message::Said(logged) => {
                    let open = self.model.message_logged(&logged.project, logged.thread);
                    let took = open.is_some();
                    self.read(open);
                    took
                }
                Message::Pasted(pasted) => {
                    let took = self.model.pasted(&pasted);
                    if !took && let Ok(Some(name)) = &pasted.result {
                        clipboard::remove(&self.env, &pasted.project, name);
                    }
                    took
                }
                Message::Map(opened) => {
                    let took = self.model.opened(&opened.project, &opened.id, opened.tree);
                    if took {
                        self.release();
                    }
                    took
                }
                Message::Log(logged) => {
                    self.model
                        .logged(&logged.project, &logged.read, logged.lines)
                }
                Message::Look(looked) => {
                    self.model
                        .looked(&looked.project, &looked.target, looked.seen)
                }
                Message::Note(noted) => self.model.noted(&noted.project, noted.note),
                Message::Git(tracked) => self.model.vault_git(&tracked.project, tracked.error),
                Message::Checked(checked) => {
                    let Checked {
                        project,
                        breaks,
                        descriptions,
                    } = checked;
                    let took = self.model.checked(&project, breaks, descriptions);
                    took | (project == self.model.project().name && self.reread_person())
                }
                Message::Heard(heard) => self.heard(heard),
                Message::Unsent(unsent) => {
                    self.model.unsent(&unsent.project, &unsent.to, unsent.error)
                }
                Message::Started(started) => self.started(started),
                Message::Outline(outlined) => {
                    self.model.outlined(&outlined.project, outlined.scripts)
                }
                Message::Preview(previewed) => self.previewed(previewed),
                Message::Edited(edited) => {
                    self.model
                        .edited(&edited.project, edited.id, edited.part, edited.read)
                }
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

    /// Takes what the watch of the kurultai of the parley view says, when it is of the watch that runs, and gives
    /// whether it took it. The link of an answer to `A` opens.
    fn heard(&mut self, heard: Heard) -> bool {
        if !self
            .listener
            .as_ref()
            .is_some_and(|listener| listener.id() == heard.listener)
        {
            return false;
        }
        let Some(took) = self.model.heard(heard.state, &heard.answers) else {
            return false;
        };

        if let Some(url) = took.link {
            link::open(&self.env, url);
        }
        true
    }

    /// Stops each kurultai of `handles` on the thread of the queue.
    fn stop(&self, handles: Vec<String>) {
        for handle in handles {
            let project = self.model.project().name.clone();
            self.queue
                .run(move |env, sender| answer::stop(env, project, &handle, sender));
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
    /// of the tree or of the store runs starts that watch again at once, so that its agent shows without the wait before
    /// the next try.
    /// A kurultai that started is watched for its view.
    fn started(&mut self, started: Started) -> bool {
        let ok = started.begun.is_ok();
        let open = self.model.started(&started.project, started.begun);

        if started.project != self.model.project().name {
            return false;
        }
        if ok && self.model.host().watched().is_none() {
            self.watches.tree = agents::watch(
                self.env.clone(),
                started.project.clone(),
                self.sender.clone(),
            );
        }
        if ok && self.model.store().watched().is_none() {
            self.watches.store = project::watch(
                self.env.clone(),
                started.project.clone(),
                self.sender.clone(),
            );
        }
        self.read(open);

        true
    }

    /// Takes `report` when it is of the watcher of the selected project, and gives whether it took it. The runs are read
    /// on the timer only while no watch runs. Each report of the agents reads the agent of the agent view and the page of
    /// the log view again. A kurultai whose parley is at its contract stops, as `derive` says.
    fn take(&mut self, report: Report<Update>) -> bool {
        let Some(update) = self.watches.tree.take(report) else {
            return false;
        };

        match update {
            Update::Host(host) => {
                let watched = matches!(host, Host::Watched(_));

                if watched != matches!(self.model.host(), Host::Watched(_)) {
                    self.reader.ask(Ask::Timed(!watched));
                }
                let stops = self.model.set_host(host);
                self.stop(stops);
                self.reread();
                self.unlisten();
            }
            Update::Runs => self.reader.ask(Ask::Again),
        }

        true
    }

    /// Takes `report` when it is of the watcher of the store of the selected project, and gives whether it took it. Each
    /// watched store writes `rules.md`, and the writer changes only a file whose text differs. A kurultai whose parley
    /// came to its contract stops, as `derive` says.
    fn take_store(&mut self, report: Report<Link<Store>>) -> bool {
        let Some(store) = self.watches.store.take(report) else {
            return false;
        };

        if let Link::Watched(new) = &store {
            self.writer.write(&self.model.project().name, new);
        }
        let stops = self.model.set_store(store);
        self.stop(stops);
        self.unlisten();

        true
    }

    /// Ends the watch of the agent of the parley view once the view closed, such as an ask view whose ask the store
    /// shows answered.
    fn unlisten(&mut self) {
        if !matches!(self.model.view(), View::Parley(_)) {
            self.listener = None;
        }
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
