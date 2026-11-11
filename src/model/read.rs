//! The read of a map: of the levels of a run, or of the plan before a run.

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
