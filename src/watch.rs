//! The skeleton of a watch of the host: the state of its link, and the thread that opens the watch, follows its events,
//! and tries again `RETRY` after it ends. A watch starts the host when none listens, at most once in `RETRY`, and
//! opens again at once after a start. The thread sends its reports with the ID of its `Watcher`, and sends
//! nothing after the drop of the `Watcher`.

use std::ops::ControlFlow;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::env::Env;
use crate::follow::{self, Handle, Post};
use crate::host::{self, Connection, Error};

/// The time from the end of a watch to the next try, and the shortest time between two starts of the host by one
/// watch.
const RETRY: Duration = Duration::from_secs(5);

/// The open of a watch of a project: the connection, and the reply that starts the watch.
pub type Open<S> = fn(&Env, &str) -> Result<(Connection, S), Error>;

/// The state of a watch of the host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Link<T> {
    /// No host listens, or the connection ended. The watch starts one.
    #[default]
    Absent,
    /// The watch runs, with what it gives.
    Watched(T),
    /// The error that ended the watch, such as a reply that does not parse.
    Error(String),
    /// No host listens, and the last start of the host by the watch failed with this error.
    Unstarted(String),
}

impl<T> Link<T> {
    /// What the watch gives, while it runs.
    pub fn watched(&self) -> Option<&T> {
        match self {
            Link::Watched(value) => Some(value),
            Link::Absent | Link::Error(_) | Link::Unstarted(_) => None,
        }
    }

    /// The error that ended the watch.
    pub fn error(&self) -> Option<&str> {
        match self {
            Link::Error(error) => Some(error),
            Link::Absent | Link::Watched(_) | Link::Unstarted(_) => None,
        }
    }

    /// The state after a watch that ended with `error`: no host when there is none or when it closed the connection,
    /// else the error.
    fn down(error: Error) -> Link<T> {
        match error {
            Error::Absent | Error::Closed => Link::Absent,
            Error::Failed(error) => Link::Error(error),
            Error::Unserved(unserved) => Link::Error(unserved.to_string()),
        }
    }
}

/// What a watch reports: a state of its link, and maybe more.
pub trait Update: From<Link<Self::Value>> {
    /// What the link gives while the watch runs.
    type Value: Clone + PartialEq + Send + 'static;
}

impl<T: Clone + PartialEq + Send + 'static> Update for Link<T> {
    type Value = T;
}

/// An update of the watch of the `Watcher` with the ID `watcher`.
#[derive(Debug)]
pub struct Report<U> {
    pub watcher: u64,
    pub update: U,
}

/// Where the thread of a `Watcher` sends its reports, with the last state of the link that it sent.
pub struct Outbox<M, U: Update> {
    post: Post<M>,
    last: Link<U::Value>,
}

impl<M: From<Report<U>>, U: Update> Outbox<M, U> {
    /// Sends `link`, except no host, an error or a start that failed equal to the last state of the link. It breaks
    /// after the drop of the `Watcher`, or when the app is gone.
    pub fn send(&mut self, link: Link<U::Value>) -> ControlFlow<()> {
        if link == self.last && !matches!(link, Link::Watched(_)) {
            return ControlFlow::Continue(());
        }
        self.last = link.clone();

        self.post(U::from(link))
    }

    /// Sends `update` as it is. It breaks after the drop of the `Watcher`, or when the app is gone.
    pub fn post(&self, update: U) -> ControlFlow<()> {
        self.post.send(M::from(Report {
            watcher: self.post.id(),
            update,
        }))
    }
}

/// The thread of a watch of one project. It starts with no host, and ends with its `Watcher`.
#[derive(Debug)]
pub struct Watcher {
    handle: Handle,
    /// Its drop ends the wait before the next try.
    _stop: Sender<()>,
}

impl Watcher {
    /// Starts the watch of `project`, which sends its reports to `reports`. Each try opens the watch with `open`, then
    /// `follow` takes the connection and the reply, and gives the error that ends the watch. The watch starts
    /// the host when none listens.
    pub fn start<M, U, S, F>(
        env: Env,
        project: String,
        reports: Sender<M>,
        open: Open<S>,
        mut follow: F,
    ) -> Watcher
    where
        M: From<Report<U>> + Send + 'static,
        U: Update + 'static,
        S: 'static,
        F: FnMut(&Env, &str, Connection, S, &mut Outbox<M, U>) -> ControlFlow<(), Error>
            + Send
            + 'static,
    {
        let (handle, post) = follow::pair(reports);
        let (stop, stopped) = mpsc::channel();
        let mut outbox = Outbox {
            post,
            last: Link::Absent,
        };

        thread::spawn(move || {
            let watch = Watch {
                env: &env,
                project: &project,
                stop: &stopped,
            };
            let _ = watch.run(open, &mut follow, &mut outbox);
        });

        Watcher {
            handle,
            _stop: stop,
        }
    }

    /// The ID that its reports carry.
    pub fn id(&self) -> u64 {
        self.handle.id()
    }

    /// The update of `report` when it is of this `Watcher`, else nothing.
    pub fn take<U>(&self, report: Report<U>) -> Option<U> {
        (report.watcher == self.id()).then_some(report.update)
    }
}

/// What the thread of a `Watcher` keeps: the env, the project, and the receiver of the stop.
struct Watch<'a> {
    env: &'a Env,
    project: &'a str,
    stop: &'a Receiver<()>,
}

impl Watch<'_> {
    /// Watches the project until the drop of the `Watcher`, and then breaks.
    fn run<M, U, S, F>(
        &self,
        open: Open<S>,
        follow: &mut F,
        outbox: &mut Outbox<M, U>,
    ) -> ControlFlow<()>
    where
        M: From<Report<U>>,
        U: Update,
        F: FnMut(&Env, &str, Connection, S, &mut Outbox<M, U>) -> ControlFlow<(), Error>,
    {
        let mut started: Option<Instant> = None;

        loop {
            let down = Link::down(once(self.env, self.project, open, follow, outbox)?);

            if down == Link::Absent {
                self.start(&mut started, outbox)?;
            } else {
                outbox.send(down)?;
                self.wait(RETRY)?;
            }
        }
    }

    /// Starts the host after a watch that found none, at least `RETRY` after the start before, `started`. It sends no
    /// host, except after a start that failed, so that the failure stays until a start succeeds. After a start that
    /// failed, it sends its error and waits `RETRY`. It breaks after the drop of the `Watcher`.
    fn start<M, U>(
        &self,
        started: &mut Option<Instant>,
        outbox: &mut Outbox<M, U>,
    ) -> ControlFlow<()>
    where
        M: From<Report<U>>,
        U: Update,
    {
        if !matches!(outbox.last, Link::Unstarted(_)) {
            outbox.send(Link::Absent)?;
        }
        if let Some(started) = started {
            self.wait(RETRY.saturating_sub(started.elapsed()))?;
        }

        *started = Some(Instant::now());
        match host::start(self.env, self.project) {
            Ok(()) => ControlFlow::Continue(()),
            Err(error) => {
                outbox.send(Link::Unstarted(error))?;
                self.wait(RETRY)
            }
        }
    }

    /// Waits `time`, and breaks after the drop of the `Watcher`.
    fn wait(&self, time: Duration) -> ControlFlow<()> {
        match self.stop.recv_timeout(time) {
            Err(RecvTimeoutError::Timeout) => ControlFlow::Continue(()),
            Ok(()) | Err(RecvTimeoutError::Disconnected) => ControlFlow::Break(()),
        }
    }
}

/// One watch: it opens the watch, keeps its socket for the drop of the `Watcher`, and follows it. It gives the error
/// that ends the watch, and breaks after the drop of the `Watcher`.
fn once<M, U, S, F>(
    env: &Env,
    project: &str,
    open: Open<S>,
    follow: &mut F,
    outbox: &mut Outbox<M, U>,
) -> ControlFlow<(), Error>
where
    M: From<Report<U>>,
    U: Update,
    F: FnMut(&Env, &str, Connection, S, &mut Outbox<M, U>) -> ControlFlow<(), Error>,
{
    let (connection, reply) = match open(env, project) {
        Ok(opened) => opened,
        Err(error) => return ControlFlow::Continue(error),
    };

    outbox.post.hold(connection.socket().ok())?;

    follow(env, project, connection, reply, outbox)
}
