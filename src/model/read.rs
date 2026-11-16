//! The read of a map, of the plan before a run or of a log, and the new reads of a view that follows its run.

/// The read of a map, and what it gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Read<T> {
    Reading,
    Failed(String),
    Ready(Box<T>),
}

impl<T> Read<T> {
    /// What the read gives, when it succeeded.
    pub fn ready(&self) -> Option<&T> {
        match self {
            Read::Ready(value) => Some(value),
            Read::Reading | Read::Failed(_) => None,
        }
    }

    pub fn ready_mut(&mut self) -> Option<&mut T> {
        match self {
            Read::Ready(value) => Some(value),
            Read::Reading | Read::Failed(_) => None,
        }
    }

    /// The error of the read, when it failed.
    pub fn error(&self) -> Option<&str> {
        match self {
            Read::Failed(error) => Some(error),
            Read::Reading | Read::Ready(_) => None,
        }
    }
}

impl<T> From<Result<T, String>> for Read<T> {
    fn from(result: Result<T, String>) -> Self {
        match result {
            Ok(value) => Read::Ready(Box::new(value)),
            Err(error) => Read::Failed(error),
        }
    }
}

/// A read that its view reads again while its run goes on: the read, and whether a new read of it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reread<T> {
    pub state: Read<T>,
    rereading: bool,
}

impl<T> Reread<T> {
    /// The first read, while it runs.
    pub fn reading() -> Self {
        Reread {
            state: Read::Reading,
            rereading: false,
        }
    }

    /// Asks for a new read, and gives whether it starts one: only after a first read that succeeded, and while no new
    /// read runs.
    pub fn reread(&mut self) -> bool {
        if self.rereading || self.state.ready().is_none() {
            return false;
        }
        self.rereading = true;

        true
    }

    /// Takes the reply of a read while one runs, and gives whether it took it. The reply of the first read gives the
    /// value `new` makes, or its error. The reply of a new read gives `renew` the value it succeeded with, and a new read
    /// that fails keeps the value.
    pub fn take<U>(
        &mut self,
        reply: Result<U, String>,
        new: impl FnOnce(U) -> T,
        renew: impl FnOnce(&mut T, U),
    ) -> bool {
        if !(matches!(self.state, Read::Reading) || self.rereading) {
            return false;
        }
        self.rereading = false;

        match (&mut self.state, reply) {
            (Read::Ready(value), Ok(reply)) => renew(value, reply),
            (Read::Ready(_), Err(_)) => {}
            (state, reply) => *state = reply.map(new).into(),
        }

        true
    }
}
