//! The app: its start, the update of its model by an event, the keys held while a map reads, the reads of the runs, the
//! watches of the tree and of the store, the watch of the agent of the parley view, and the stop of the envoys that the
//! model gives. Also the requests, answers and writes that it gives to the queue, the reads of the vault and of the
//! done work items of the board, the create of the host of the current directory, and the temporary folder of the map
//! before a run. The editor is in `editor`, and the
//! messages of its threads are in `message`.

mod editor;
mod message;

pub use message::Message;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{Event, KeyEvent};
use ratatui::layout::Size;

use crate::agents::{self, Update};
use crate::answer::{self, Heard, Listener};
use crate::clipboard;
use crate::edit;
use crate::env::{Env, Program};
use crate::hosts::{self, Created, Error, MAIN};
use crate::keys::{self, Action};
use crate::link;
use crate::model::agent::Note;
use crate::model::knowledge::StoreView;
use crate::model::read::Read as State;
use crate::model::reply::{Reply, Submit};
use crate::model::{Host, Model, Open, View};
use crate::pi;
use crate::preview::{self, Folder, Previewed};
use crate::project::{self, Request, Served};
use crate::queue::Queue;
use crate::runs::{self, Ask, Read, Reader};
use crate::start::{self, Started};
use crate::vault::{self, Checked, Writer};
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
/// the store of the selected project, the thread that watches the envoy of the parley view, and the temporary folder of the map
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
    /// The app on the host of `orda [<host>]`, with its branch, the current directory when no host but `main` has it, a first read of its runs that runs, the watches
    /// of its tree and its store, and the make of its folder on the thread of the writer.
    pub fn start(env: Env, arg: Option<&str>) -> Result<App, Error> {
        let hosts = hosts::read(&env)?;
        let hosts::Resolved { current, unhosted } = hosts::resolve(&hosts, arg, &env)?;
        let branch = hosts::branch(&hosts[current], &env);
        let mut model = Model::new(hosts, current, branch, env.zone, env.clock.now());
        model.set_unhosted(unhosted);
        let (sender, messages) = mpsc::channel();
        let reader = Reader::start(env.clone(), model.selected_host().clone(), sender.clone());
        let watches = Watches::start(&env, &model.selected_host().name, &sender);
        let writer = Writer::start(env.clone(), sender.clone());
        writer.make(&model.selected_host().name);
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
    /// the host at its place and reads its branch, and does nothing when no host is there. A digit that changes
    /// the host asks for a read of its runs, watches its tree and its store, and makes its folder, and on the board
    /// reads its done work items on a thread. `b` on home opens the board and reads its done work items on a thread.
    /// `enter` on a run reads its map on a thread,
    /// `l` on a map and `enter` on a call line of a log read a log on a thread,
    /// `enter` on an agent looks at it on a thread, and `enter` or `t` on an envoy watches it on a thread until its
    /// view closes. `o` opens an agent in Pi on a thread, and an answer is sent, or written into the store, on the
    /// thread of the queue. `n` reads the workflows of the new screen on a thread. `enter` there starts its agent, or reads the map before a run
    /// of its workflow, on a thread. `R` on that map starts the run on a thread, `enter` in its list of `+` and `-`
    /// write the script of its chain, `enter` on the draft line of `m` writes the table of the models of its roles, and
    /// `s` saves its changes. `p` and `e` open a file of its folder in the editor beside Orda with a multiplexer, else they give
    /// `Flow::Edit`. `y`, `x` and `u` on a wait of home send its request to the store on the thread of
    /// the queue. `c` on the line of the folder with no host creates its host on the thread of the queue, and selects
    /// it as a digit does. `K`, and `enter` on an open rule of home, open the knowledge screen and read the names of the notes of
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
            if matches!(action, Some(Action::Move(_) | Action::Open | Action::Run)) {
                self.held.push(*key);
                return Flow::Continue;
            }
            self.held.clear();
        }

        match action {
            Some(Action::Quit) => return Flow::Quit,
            Some(Action::Host(index)) => {
                let Some(host) = self.model.hosts().get(index) else {
                    return Flow::Continue;
                };
                let branch = hosts::branch(host, &self.env);

                if self.model.select(index, branch) {
                    self.switched();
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
            Some(Action::Board) => {
                if self.model.toggle_board() {
                    self.read_done();
                }
            }
            Some(Action::New) => {
                if matches!(self.model.view(), View::Home | View::Board(_)) {
                    self.model.open_new();
                    let host = self.model.selected_host().clone();
                    preview::list(self.env.clone(), host, self.sender.clone());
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
                    let host = self.model.selected_host().clone();
                    pi::launch(self.env.clone(), host, pick, self.sender.clone());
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
                    let host = self.model.selected_host().name.clone();
                    clipboard::paste(self.env.clone(), host, thread, self.sender.clone());
                }
            }
            Some(Action::Create) => match self.model.create_host() {
                Some(cwd) => self.queue.run(move |env, sender| {
                    let _ = sender.send(hosts::create(env, &cwd).into());
                }),
                None => self.model.open_person_line(),
            },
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
                View::Store(stack) if let StoreView::Note(view) = stack.top() => {
                    let (first, overflow) = views::note::shown(&self.model, view, self.size);
                    self.model.scroll_note(to, first, overflow);
                }
                View::Log(view) => match views::log::shown(view, self.size) {
                    Some((first, overflow)) => self.model.scroll_call(to, first, overflow),
                    None => self.model.move_step(to),
                },
                View::Map(_) if views::short(self.size.width) => self.model.move_list(to),
                View::Board(_) if self.size.width < views::WIDE => self.model.move_board_list(to),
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

    /// Starts what a change of the selected host needs: a read of its runs, the watches of its tree and its store, the
    /// make of its folder, and on the board a read of its done work items.
    fn switched(&mut self) {
        let host = self.model.selected_host().clone();
        self.watches = Watches::start(&self.env, &host.name, &self.sender);
        self.writer.make(&host.name);
        self.reader.ask(Ask::Host(host));
        if matches!(self.model.view(), View::Board(_)) {
            self.read_done();
        }
    }

    /// Takes the end of the create of the host of the current directory: the new host is selected, with its branch, as
    /// a digit selects it, and an error is the note of `main`.
    fn created(&mut self, created: Result<Created, String>) -> bool {
        match created {
            Ok(created) => {
                let branch = hosts::branch(&created.hosts[created.index], &self.env);
                self.model.created(created, branch);
                self.switched();
                true
            }
            Err(error) => self.model.noted(MAIN, Note::Failed(error)),
        }
    }

    /// Reads the done work items of the selected project on a thread, for the board.
    fn read_done(&self) {
        let host = self.model.selected_host().name.clone();
        project::read_done(self.env.clone(), host, self.sender.clone());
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

    /// Starts the read of what `open` opens: the map of a run, the look at an agent, the watch of an envoy, the read of
    /// a thread, also for the source of a rule, the resume of a run, which asks the reader to read the runs again when
    /// it succeeds, or the start of an agent, which first starts the host when none runs. The new screen on a
    /// contract or on a work item of the board reads the workflows on a thread. The script of a chain goes into the folder of its map, the names of
    /// the notes of the vault with its index into the knowledge screen, and the text of a note into its view, at once,
    /// with an empty text for the note of a person page that the vault does not have. The add of a person to a thread
    /// goes to the queue.
    fn read(&mut self, open: Option<Open>) {
        let host = self.model.selected_host().clone();

        match open {
            Some(Open::Map(id)) => {
                runs::open(self.env.clone(), host, id, self.sender.clone());
            }
            Some(Open::Log(read)) => {
                runs::log(self.env.clone(), host, read, self.sender.clone());
            }
            Some(Open::Thread(id)) => {
                project::read(self.env.clone(), host.name, id, self.sender.clone());
            }
            Some(Open::Notes) => match vault::listing(&self.env, &host.name) {
                Ok((notes, index)) => self.model.set_notes(notes, index.as_deref()),
                Err(error) => {
                    self.model.noted(&host.name, Note::Failed(error));
                }
            },
            Some(Open::Note(name)) => {
                let text = vault::read(&self.env, &host.name, &name);
                self.model.set_note(&name, text);
            }
            Some(Open::Person) => {
                self.reread_person();
            }
            Some(Open::EditNote { name, text }) => self.open_note_editor(&host.name, &name, &text),
            Some(Open::Agent(target)) => {
                pi::look(self.env.clone(), host.name, target, self.sender.clone());
            }
            Some(Open::Parley(handle)) => {
                self.listener = Some(answer::listen(
                    self.env.clone(),
                    host.name,
                    handle,
                    self.sender.clone(),
                ));
            }
            Some(Open::Contract(slug)) => {
                self.model.open_contract(&slug);
                preview::list(self.env.clone(), host, self.sender.clone());
            }
            Some(Open::Item(id)) => {
                self.model.open_item(id);
                preview::list(self.env.clone(), host, self.sender.clone());
            }
            Some(Open::Start(begin)) => {
                start::spawn(
                    self.env.clone(),
                    host,
                    begin,
                    views::parley_size(self.size),
                    self.sender.clone(),
                );
            }
            Some(Open::Preview { id, workflow }) => {
                let thread =
                    preview::read(self.env.clone(), host, id, workflow, self.sender.clone());
                self.keep(thread);
            }
            Some(Open::Chain { id, script }) => {
                if let Some(folder) = self.folder(id)
                    && let Err(error) = preview::write_chain(folder, script.as_deref())
                {
                    self.model.noted(&host.name, Note::Failed(error));
                }
            }
            Some(Open::Role { id, role, fields }) => {
                if let Some(folder) = self.folder(id)
                    && let Err(error) = edit::write_role(folder, &role, &fields)
                {
                    self.model.noted(&host.name, Note::Failed(error));
                }
            }
            Some(Open::Edit { id, part }) => self.open_editor(host, id, part),
            Some(Open::ThreadFile(file)) => self.open_thread_editor(&host.name, file),
            Some(Open::Save { id, changes }) => {
                if let Some(folder) = self.folder(id) {
                    match edit::save(&self.env, folder, &changes) {
                        Ok(()) => self.model.saved(id),
                        Err(error) => {
                            self.model.noted(&host.name, Note::Failed(error));
                        }
                    }
                }
            }
            Some(Open::Resume(id)) => {
                let reader = self.reader.clone();
                self.queue.run(move |env, sender| {
                    runs::resume(env, host, &id, &reader, sender);
                });
            }
            Some(Open::Join { id, person }) => self.change(Some(Request::Join { id, person })),
            Some(Open::Land(id)) => {
                let reader = self.reader.clone();
                self.queue.run(move |env, sender| {
                    runs::land(env, host, &id, &reader, sender);
                });
            }
            Some(Open::Run(launch)) => {
                if let Some(folder) = self.folder(launch.id) {
                    let thread = preview::run(
                        self.env.clone(),
                        host,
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
                let host = self.model.selected_host().name.clone();
                self.queue
                    .run(move |env, sender| answer::answer(env, host, to, answer, sender));
            }
            Some(Submit::Open(open)) => self.read(Some(open)),
            Some(Submit::Request(request)) => self.change(Some(request)),
            Some(Submit::Requests(requests)) => self.change(requests),
            Some(Submit::Vault(name)) => {
                let host = self.model.selected_host().name.clone();
                match vault::listing(&self.env, &host) {
                    Ok((notes, index)) => {
                        let open = self.model.open_vault_note(&name, notes, index.as_deref());
                        self.read(open);
                    }
                    Err(error) => {
                        self.model.noted(&host, Note::Failed(error));
                    }
                }
            }
            None => {}
        }
    }

    /// Sends `requests`, when there are any, in order to the store of the selected project on one job of the queue.
    fn change(&self, requests: impl IntoIterator<Item = Request>) {
        let requests: Vec<Request> = requests.into_iter().collect();
        if requests.is_empty() {
            return;
        }
        let host = self.model.selected_host().name.clone();
        self.queue
            .run(move |env, sender| project::send_each(env, host, requests, sender));
    }

    /// Sends `reply`, when there is one, on the thread of the queue.
    fn send(&self, reply: Option<Reply>) {
        if let Some(reply) = reply {
            let host = self.model.selected_host().clone();
            self.queue
                .run(move |env, sender| answer::send(env, host, reply, sender));
        }
    }

    /// Takes a read of the runs, and gives whether it is of the selected project. Each read that it takes reads the map
    /// of a run that has not ended again, the agent of the agent view and the page of the log view, each on a thread.
    /// Each read, also a failed one, commits the changes of the folder of its project on the thread of the writer.
    fn read_runs(&mut self, read: Read) -> bool {
        self.writer.commit(&read.project);
        let took = self.model.read(&read.project, read.runs);

        if took && let Some(id) = self.model.follow() {
            let host = self.model.selected_host().clone();
            runs::open(self.env.clone(), host, id, self.sender.clone());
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
            let host = self.model.selected_host().name.clone();
            pi::look(self.env.clone(), host, target, self.sender.clone());
        }
        if let Some(read) = self.model.reread_log() {
            let host = self.model.selected_host().clone();
            runs::log(self.env.clone(), host, read, self.sender.clone());
        }
    }

    /// Applies the keys held while the map read, in order, when the map is ready, and drops them when its read failed.
    /// A held `R` that does not resume the run leaves a note on the key line that says why.
    fn release(&mut self) {
        let held = std::mem::take(&mut self.held);

        if matches!(self.model.view(), View::Map(map) if map.walk.state.ready().is_some()) {
            for key in held {
                let run = keys::action(&key, self.model.mode()) == Some(Action::Run);
                self.update(&Event::Key(key));
                if run {
                    self.model.refuse_resume();
                }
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
                Message::Done(read) => self.model.read_done(&read.project, read.read),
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
                    took | (project == self.model.selected_host().name && self.reread_person())
                }
                Message::Heard(heard) => self.heard(heard),
                Message::Created(created) => self.created(created),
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

    /// Takes what the watch of the envoy of the parley view says, when it is of the watch that runs, and gives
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

    /// Stops each envoy of `handles` on the thread of the queue.
    fn stop(&self, handles: Vec<String>) {
        for handle in handles {
            let host = self.model.selected_host().name.clone();
            self.queue
                .run(move |env, sender| answer::stop(env, host, &handle, sender));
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
    /// An envoy that started is watched for its view.
    fn started(&mut self, started: Started) -> bool {
        let ok = started.begun.is_ok();
        let open = self.model.started(&started.project, started.begun);

        if started.project != self.model.selected_host().name {
            return false;
        }
        if ok {
            self.rewatch(&started.project);
        }
        self.read(open);

        true
    }

    /// Starts again at once each watch of `project`, the tree and the store, that does not run, so that its next try
    /// comes with no wait.
    fn rewatch(&mut self, project: &str) {
        if self.model.host().watched().is_none() {
            self.watches.tree =
                agents::watch(self.env.clone(), project.to_owned(), self.sender.clone());
        }
        if self.model.store().watched().is_none() {
            self.watches.store =
                project::watch(self.env.clone(), project.to_owned(), self.sender.clone());
        }
    }

    /// Takes `report` when it is of the watcher of the selected project, and gives whether it took it. The runs are read
    /// on the timer only while no watch runs. Each report of the agents reads the agent of the agent view and the page of
    /// the log view again. An envoy whose parley is at its contract stops, as `derive` says.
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
    /// watched store writes `rules.md`, and the writer changes only a file whose text differs. An envoy whose parley
    /// came to its contract stops, as `derive` says.
    fn take_store(&mut self, report: Report<Link<Served>>) -> bool {
        let Some(store) = self.watches.store.take(report) else {
            return false;
        };

        if let Link::Watched(Served::Store(new)) = &store {
            self.writer.write(&self.model.selected_host().name, new);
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
