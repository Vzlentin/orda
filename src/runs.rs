//! The runs of home and the library: one read of `workflows list` and `workflows show` with the Git checks of the runs
//! that ended, and the thread that reads them, so that a read blocks no key and no draw.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::env::Env;
use crate::model::{self, Ended, Mark, Project, Run, Runs, Status};
use crate::workflows::{self, Listed, Shown};

/// The time from the end of a read to the start of the next one.
const PERIOD: Duration = Duration::from_secs(5);

/// The most `workflows show` commands that run at the same time.
const SHOWS: usize = 4;

/// The last show of each run, by run ID, for the whole session. A run ID is unique across projects, so the shows
/// outlive a project change.
#[derive(Debug, Default)]
pub struct Cache(HashMap<String, Shown>);

impl Cache {
    /// The kept show of `run`, when the show ended and the list gives its status.
    fn get(&self, run: &Listed) -> Option<&Shown> {
        self.0
            .get(&run.run_id)
            .filter(|shown| shown.status.ended() && shown.status == run.status)
    }
}

/// The runs of `project`: home, with what needs you first, then the newest run first, and the runs that ended, the
/// newest first. It reads the show of each run whose place needs it, except a run that ended whose show `cache` has,
/// and keeps the new shows in `cache`. The status of a run is the one of its show when it has one, which is newer than
/// the one of the list.
pub fn read(env: &Env, project: &Project, cache: &mut Cache) -> Result<Runs, workflows::Error> {
    let listed = workflows::list(env, project)?;

    let missing: Vec<&str> = listed
        .iter()
        .filter(|run| {
            model::needs_show(&run.status, run.repository.is_some()) && cache.get(run).is_none()
        })
        .map(|run| run.run_id.as_str())
        .collect();

    let fresh = show_all(env, project, &missing)?;

    let mut runs = Runs::default();

    for run in listed {
        let shown = fresh.get(&run.run_id).or_else(|| cache.get(&run));
        let status = shown.map_or_else(|| run.status.clone(), |shown| shown.status.clone());

        if status.ended() {
            runs.ended.push(Ended {
                id: run.run_id.clone(),
                when: model::when(&run.run_id),
                workflow: run.workflow.clone(),
                title: run.title.clone(),
                status: status.clone(),
                folder: run
                    .repository
                    .as_deref()
                    .and_then(Path::file_name)
                    .map(|name| name.to_string_lossy().into_owned()),
            });
        }

        runs.home.extend(line(env, run, status, shown));
    }

    cache.0.extend(fresh);

    runs.home.sort_by(|a, b| {
        needs_you(b)
            .cmp(&needs_you(a))
            .then_with(|| b.id.cmp(&a.id))
    });
    runs.ended.sort_by(|a, b| b.id.cmp(&a.id));

    Ok(runs)
}

fn needs_you(run: &Run) -> bool {
    run.status.mark() == Mark::NeedsYou
}

/// The line of home of `run` with `status`, or nothing when it is not on home.
fn line(env: &Env, run: Listed, status: Status, shown: Option<&Shown>) -> Option<Run> {
    let (report, steps) = shown.map_or((&[][..], &[][..]), |shown| {
        (shown.report.as_slice(), shown.steps.as_slice())
    });

    let place = model::place(&status, report, steps, || {
        let branch = model::branch(report, &run.workflow, &run.run_id);
        on_main(env, run.repository.as_deref(), &branch)
    })?;

    Some(Run {
        id: run.run_id,
        workflow: run.workflow,
        title: run.title,
        status,
        place,
    })
}

/// Whether a run that ended is on main: it has no repository, or `branch` does not exist in its repository, or
/// `branch` is merged into `main` there.
pub fn on_main(env: &Env, repository: Option<&Path>, branch: &str) -> bool {
    let Some(dir) = repository else {
        return true;
    };
    let head = format!("refs/heads/{branch}");

    !git(env, dir, &["rev-parse", "--verify", "--quiet", &head])
        || git(env, dir, &["merge-base", "--is-ancestor", &head, "main"])
}

/// The shows of the runs `ids`, with at most `SHOWS` commands at the same time. The first error fails them all.
fn show_all(
    env: &Env,
    project: &Project,
    ids: &[&str],
) -> Result<HashMap<String, Shown>, workflows::Error> {
    let next = AtomicUsize::new(0);

    thread::scope(|scope| {
        let workers: Vec<_> = (0..SHOWS.min(ids.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut shows = Vec::new();

                    while let Some(id) = ids.get(next.fetch_add(1, Ordering::Relaxed)) {
                        shows.push((id.to_string(), workflows::show(env, project, id)));
                    }

                    shows
                })
            })
            .collect();

        workers
            .into_iter()
            .flat_map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .map(|(id, shown)| shown.map(|shown| (id, shown)))
            .collect()
    })
}

/// Runs Git with `args` in `dir`, with no input and no output, and gives whether it succeeded.
fn git(env: &Env, dir: &Path, args: &[&str]) -> bool {
    env.command("git")
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// A read of the runs of the project `project`: its runs, or the error line of the read.
#[derive(Debug)]
pub struct Read {
    pub project: String,
    pub runs: Result<Runs, String>,
}

/// What the app asks of the thread that reads the runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Read this project, and read it again on the timer.
    Project(Project),
    /// Read the project again.
    Again,
    /// Turn the timer on or off. It reads nothing at once.
    Timed(bool),
}

/// The thread that reads the runs: at its start, at a request, and `PERIOD` after the end of each read while its timer
/// is on. It ends with its `Reader`.
#[derive(Debug)]
pub struct Reader {
    asks: Sender<Ask>,
}

impl Reader {
    /// Starts the thread with a read of `project`, with the timer on. It sends its reads to `reads`.
    pub fn start<M: From<Read> + Send + 'static>(
        env: Env,
        project: Project,
        reads: Sender<M>,
    ) -> Reader {
        let (asks, asked) = mpsc::channel();
        thread::spawn(move || serve(&env, project, &asked, &reads));

        Reader { asks }
    }

    /// Asks `ask` of the thread. The asks that wait during a read count once, after it.
    pub fn ask(&self, ask: Ask) {
        // The send fails only after a panic of the thread, and then no read comes.
        let _ = self.asks.send(ask);
    }
}

fn serve<M: From<Read>>(env: &Env, mut project: Project, asks: &Receiver<Ask>, reads: &Sender<M>) {
    let mut cache = Cache::default();
    let mut timed = true;

    loop {
        let runs = read(env, &project, &mut cache).map_err(|error| error.to_string());
        let read = Read {
            project: project.name.clone(),
            runs,
        };

        if reads.send(M::from(read)).is_err() {
            return;
        }

        let mut deadline = Instant::now() + PERIOD;

        let first = loop {
            let ask = if timed {
                match asks.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(ask) => ask,
                    Err(RecvTimeoutError::Timeout) => break None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match asks.recv() {
                    Ok(ask) => ask,
                    Err(_) => return,
                }
            };

            match ask {
                Ask::Timed(on) => {
                    if on && !timed {
                        deadline = Instant::now() + PERIOD;
                    }
                    timed = on;
                }
                ask => break Some(ask),
            }
        };

        for ask in first.into_iter().chain(asks.try_iter()) {
            match ask {
                Ask::Project(asked) => {
                    project = asked;
                    timed = true;
                }
                Ask::Again => {}
                Ask::Timed(on) => timed = on,
            }
        }
    }
}
