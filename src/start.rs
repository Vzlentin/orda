//! The start of an agent from the new screen, on a thread of its own so that no request blocks a key or a draw: the
//! start of the host when none runs, the add of a typed work item of khan to the list of the project, the take of a
//! parley of the store, and the spawn of the child of the project agent.

use std::sync::mpsc::Sender;
use std::thread;

use crate::agents::{KHAN, KURULTAI};
use crate::env::{self, Env};
use crate::host::{self, Caller, Engine, Spawn};
use crate::model::new::{Begun, Khan, Start};
use crate::model::parley::ViewSize;
use crate::model::{Project, Role, Serves};
use crate::preview;

/// A prompt file of a role in the checkout of Orda: its path, and its text, which the binary holds.
struct Prompt {
    path: &'static str,
    text: &'static str,
}

const KURULTAI_PROMPT: Prompt = Prompt {
    path: concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/.workflows/prompts/kurultai.md"
    ),
    text: include_str!("../.workflows/prompts/kurultai.md"),
};

const SHOW_ME_PROMPT: Prompt = Prompt {
    path: concat!(env!("CARGO_MANIFEST_DIR"), "/.workflows/prompts/show-me.md"),
    text: include_str!("../.workflows/prompts/show-me.md"),
};

const KHAN_PROMPT: Prompt = Prompt {
    path: concat!(env!("CARGO_MANIFEST_DIR"), "/.workflows/prompts/khan.md"),
    text: include_str!("../.workflows/prompts/khan.md"),
};

/// The end of a start of the project `project`: the child that it spawned, or its error.
#[derive(Debug)]
pub struct Started {
    pub project: String,
    pub begun: Result<Begun, String>,
}

/// The first message of a child with the prompt files `prompts` and the work item `item`, as the `subagent` tool builds
/// it from files and a prompt: the text of each file in a `<file>` block, then `Task:` and the work item.
fn message(prompts: &[&Prompt], item: &str) -> String {
    let files: String = prompts
        .iter()
        .map(|prompt| {
            format!(
                "<file name=\"{}\">\n{}\n</file>\n",
                prompt.path, prompt.text
            )
        })
        .collect();

    format!("{files}Task:\n{item}")
}

/// Starts `start` on the host of `project` on a thread of its own, and sends its end to `sender`. A kurultai gets
/// `view`, the room of the parley view.
pub fn spawn<M: From<Started> + Send + 'static>(
    env: Env,
    project: Project,
    start: Start,
    view: ViewSize,
    sender: Sender<M>,
) {
    thread::spawn(move || {
        let begun = run(&env, &project, &start, view);
        // The send fails only when the app ended, and then no one waits for the start.
        let _ = sender.send(M::from(Started {
            project: project.name,
            begun,
        }));
    });
}

/// One start: the project agent as the caller, after a start of the host when no host listens, the todo of a typed
/// work item of khan, or the take of the parley of a kurultai that takes one, then the spawn. A kurultai gets its
/// prompt files, the slug of its parley, its question for a new parley, and the room `view` of the parley view. A
/// kurultai that takes a parley serves it, and khan on a work item of the store serves it. A child that the spawn gives
/// ended is an error.
fn run(env: &Env, project: &Project, start: &Start, view: ViewSize) -> Result<Begun, String> {
    let caller = match host::project_agent(env, &project.name) {
        Err(host::Error::Absent) => {
            launch_host(env, &project.name)?;
            host::project_agent(env, &project.name)
        }
        caller => caller,
    }
    .map_err(|error| error.to_string())?;
    let kurultai = |item: String| {
        message(
            &[&KURULTAI_PROMPT, &SHOW_ME_PROMPT],
            &format!("{item}\n{}", view.line()),
        )
    };
    let (role, name, prompt, serves) = match start {
        Start::Parley { slug, question, .. } => (
            Role::Parley,
            format!("{KURULTAI}{slug}"),
            kurultai(format!("slug: {slug}\nquestion: {question}")),
            None,
        ),
        Start::Take { slug, .. } => {
            host::take_parley(env, &project.name, host::CALLER, slug)
                .map_err(|error| error.to_string())?;
            (
                Role::Parley,
                format!("{KURULTAI}{slug}"),
                kurultai(format!("slug: {slug}")),
                Some(Serves::Parley(slug.clone())),
            )
        }
        Start::Khan(khan) => {
            let (item, serves) = match khan {
                Khan::Typed(text) => {
                    let todo = host::add_todo(env, &project.name, &caller, text)
                        .map_err(|error| error.to_string())?;
                    (format!("todo {}: {}", todo.id, todo.text), None)
                }
                Khan::Item { id, title } => {
                    (format!("item {id}: {title}"), Some(Serves::Item(*id)))
                }
            };
            (
                Role::Khan,
                KHAN.to_owned(),
                message(&[&KHAN_PROMPT], &item),
                serves,
            )
        }
    };

    let engine = engine(env, &caller, role)?;
    let spawn = Spawn {
        name: &name,
        cwd: &project.dir,
        prompt: &prompt,
        serves: serves.as_ref(),
    };
    let child = host::spawn(env, &project.name, &caller, &engine, &spawn)
        .map_err(|error| error.to_string())?;
    let state = child
        .state
        .agent()
        .ok_or_else(|| format!("The {} stopped", role.agent()))?;

    Ok(Begun {
        handle: child.handle,
        state,
    })
}

/// The model of a child of `role`: the model and the thinking level of `role` in the tables of the models of the roles,
/// the saved table first. A table model is `<provider>/<id>`, split on its first `/`. With no table model, the child
/// takes the provider and the model of `caller`. With no table thinking level, the spawn asks for none.
fn engine(env: &Env, caller: &Caller, role: Role) -> Result<Engine, String> {
    let roles = preview::roles(env, &preview::saved(env))?;
    let name = role.agent();
    let (provider, model) = match roles.engine(name)? {
        Some((provider, id)) => (provider.to_owned(), id.to_owned()),
        None => (caller.provider.clone(), caller.model.clone()),
    };

    Ok(Engine {
        provider,
        model,
        thinking: roles.thinking(name).map(str::to_owned),
    })
}

/// Starts the host of `project` with `<harness> --project <project> tree --json`, which starts it when none runs.
fn launch_host(env: &Env, project: &str) -> Result<(), String> {
    env::run_harness(env, &["--project", project, "tree", "--json"]).map(|_| ())
}
