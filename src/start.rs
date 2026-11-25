//! The start of an agent from the new screen, on a thread of its own so that no request blocks a key or a draw: the
//! start of the host when none runs, the add of a typed work item to the store, the create or the take of a parley of
//! the store, and the spawn of the child of the host agent.

use std::sync::mpsc::Sender;
use std::thread;

use crate::agents::{ENVOY, KHAN};
use crate::env::Env;
use crate::host::{self, Caller, Engine, Spawn};
use crate::model::new::{Begun, Khan, Start};
use crate::model::parley::ViewSize;
use crate::model::{HarnessHost, Role, Serves};
use crate::preview;

/// A prompt file of a role in the checkout of Orda: its path, and its text, which the binary holds.
struct Prompt {
    path: &'static str,
    text: &'static str,
}

const ENVOY_PROMPT: Prompt = Prompt {
    path: concat!(env!("CARGO_MANIFEST_DIR"), "/.workflows/prompts/envoy.md"),
    text: include_str!("../.workflows/prompts/envoy.md"),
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

/// Starts `start` on `harness_host` on a thread of its own, and sends its end to `sender`. An envoy gets
/// `view`, the room of the parley view.
pub fn spawn<M: From<Started> + Send + 'static>(
    env: Env,
    harness_host: HarnessHost,
    start: Start,
    view: ViewSize,
    sender: Sender<M>,
) {
    thread::spawn(move || {
        let begun = run(&env, &harness_host, &start, view);
        // The send fails only when the app ended, and then no one waits for the start.
        let _ = sender.send(M::from(Started {
            project: harness_host.name,
            begun,
        }));
    });
}

/// One start: the host agent as the caller, after a start of the host when no host listens, the add of a typed work
/// item to the store, the create of a new parley that shapes its work item, or the take of the parley of an envoy that
/// takes one, then the spawn. A create that fails drops the work item that the start added. An envoy gets its prompt
/// files, the slug of its parley, for a new parley the ID of its work item and its question, and the room `view` of
/// the parley view. An envoy serves its parley, and khan serves its work item. A child that the spawn gives ended is
/// an error.
fn run(
    env: &Env,
    harness_host: &HarnessHost,
    start: &Start,
    view: ViewSize,
) -> Result<Begun, String> {
    let caller = host::hosted(env, &harness_host.name, || {
        host::host_agent(env, &harness_host.name)
    })?;
    let add = |title: &str| {
        host::store::add_item(env, &harness_host.name, title).map_err(|error| error.to_string())
    };
    let envoy = |item: String| {
        message(
            &[&ENVOY_PROMPT, &SHOW_ME_PROMPT],
            &format!("{item}\n{}", view.line()),
        )
    };
    let (role, name, prompt, serves) = match start {
        Start::Parley {
            slug,
            question,
            item,
            ..
        } => {
            let create = |item: u64| {
                host::create_parley(env, &harness_host.name, &caller.id, slug, question, item)
                    .map_err(|error| error.to_string())
            };
            let item = match item {
                Some(id) => {
                    create(*id)?;
                    *id
                }
                None => {
                    let id = add(question)?.id;
                    create(id).map_err(|error| {
                        host::store::drop_typed(env, &harness_host.name, id, error)
                    })?;
                    id
                }
            };
            (
                Role::Parley,
                format!("{ENVOY}{slug}"),
                envoy(format!("slug: {slug}\nitem: {item}\nquestion: {question}")),
                Some(Serves::Parley(slug.clone())),
            )
        }
        Start::Take { slug, .. } => {
            host::take_parley(env, &harness_host.name, host::CALLER, slug)
                .map_err(|error| error.to_string())?;
            (
                Role::Parley,
                format!("{ENVOY}{slug}"),
                envoy(format!("slug: {slug}")),
                Some(Serves::Parley(slug.clone())),
            )
        }
        Start::Khan(khan) => {
            let (id, title) = match khan {
                Khan::Typed(text) => {
                    let item = add(text)?;
                    (item.id, item.title)
                }
                Khan::Item { id, title } => (*id, title.clone()),
            };
            (
                Role::Khan,
                KHAN.to_owned(),
                message(&[&KHAN_PROMPT], &format!("item {id}: {title}")),
                Some(Serves::Item(id)),
            )
        }
    };

    let engine = engine(env, &caller, role)?;
    let spawn = Spawn {
        name: &name,
        cwd: &harness_host.dir,
        prompt: &prompt,
        serves: serves.as_ref(),
    };
    let child = host::spawn(env, &harness_host.name, &caller, &engine, &spawn)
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
