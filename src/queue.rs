//! The queue: one thread that runs the jobs of the keys, one at a time, in the order of the keys, so that a later job
//! never comes before an earlier one, and no job blocks a key or a draw.

use std::fmt;
use std::sync::mpsc::{self, Sender};
use std::thread;

use crate::env::Env;

/// A job of the `Queue`: it gets the environment and the sender of the reports of the app.
type Job<M> = Box<dyn FnOnce(&Env, &Sender<M>) + Send>;

/// The thread that runs the jobs of the keys, one at a time in order: a job starts when the job before it ends. The
/// thread ends when the queue drops, after the jobs that it has.
pub struct Queue<M> {
    jobs: Sender<Job<M>>,
}

impl<M: Send + 'static> Queue<M> {
    /// Starts the thread, which gives `env` and `reports` to each job.
    pub fn start(env: Env, reports: Sender<M>) -> Queue<M> {
        let (jobs, received) = mpsc::channel::<Job<M>>();

        thread::spawn(move || {
            for job in received {
                job(&env, &reports);
            }
        });

        Queue { jobs }
    }

    /// Runs `job` on the thread, after the jobs before it.
    pub fn run(&self, job: impl FnOnce(&Env, &Sender<M>) + Send + 'static) {
        // The send fails only when the thread panicked, and then no job can run.
        let _ = self.jobs.send(Box::new(job));
    }
}

impl<M> fmt::Debug for Queue<M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Queue").finish_non_exhaustive()
    }
}
