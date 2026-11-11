//! The `hc` command: the labels of the hc terminal of Orda, and the commands that run in hc terminals beside it.

use std::collections::BTreeMap;
use std::process::Stdio;

use serde::Deserialize;

use crate::env::{self, Env};

/// The label that puts an hc terminal in a space of herdr-app.
const SPACE_LABEL: &str = "herdr.space";

/// The label that puts an hc terminal in a tab of herdr-app, to the right of the last pane of that tab.
const TAB_LABEL: &str = "herdr.tab";

/// The output of `hc get --json`: the labels of the terminal.
#[derive(Deserialize)]
struct Terminal {
    labels: BTreeMap<String, String>,
}

/// The `--label` flags of `hc run` with the `herdr.space` and `herdr.tab` labels of the hc terminal `terminal`. A label
/// that it does not have, or has empty, is an error.
pub fn labels(env: &Env, terminal: &str) -> Result<Vec<String>, String> {
    let output = run(env, &["get", "--json", terminal].map(String::from))?;
    let Ok(Terminal { labels }) = serde_json::from_str(&output) else {
        return Err(format!("hc get gave no labels: {}", output.trim()));
    };
    let mut flags = Vec::new();

    for label in [SPACE_LABEL, TAB_LABEL] {
        match labels.get(label) {
            Some(value) if !value.is_empty() => {
                flags.extend(["--label".to_owned(), format!("{label}={value}")]);
            }
            _ => return Err(format!("The hc terminal {terminal} has no {label} label")),
        }
    }

    Ok(flags)
}

/// Runs `hc` with `args` and no input, and gives its output. A command that fails gives its error line.
pub fn run(env: &Env, args: &[String]) -> Result<String, String> {
    let command = format!("hc {}", args.join(" "));
    let output = env
        .command("hc")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{command}: {error}"))?;

    if !output.status.success() {
        return Err(env::failure(&command, &output));
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
