//! The script of the drive, `.workflows/scripts/drive.js`: its syntax, its environment, the turn of its pending steps
//! and its report (run by `tests/fixtures/drive-run.mjs`), the store that it seeds from `tools/drive-store.json`, the
//! syntax of its stack check `tools/stack-check.mjs`, of its store reads `tools/store-read.mjs` and
//! `tools/ask-read.mjs`, and of their host connection `tools/host-client.mjs`, its checks of the projects checkout and
//! of the pins of `tools/stack.json` and the Pi agent folder that `tools/pi-agent.sh` makes for it.

use std::fs;
use std::process::Command;

use serde_json::{Value, json};

use crate::chain::node_check;
use crate::support::{Sandbox, output, safe_path};

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/.workflows/scripts/drive.js");
const PI_AGENT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/pi-agent.sh");
const STACK_CHECK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/stack-check.mjs");
const STORE_READ: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/store-read.mjs");
const ASK_READ: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/ask-read.mjs");
const HOST_CLIENT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/host-client.mjs");
const PATH_DOC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/drive.md");
const SEED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/drive-store.json");
const STACK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/stack.json");

#[test]
fn the_drive_script_parses() {
    let script = fs::read_to_string(SCRIPT).unwrap();
    node_check(&script, &Sandbox::new().temp);
}

#[test]
fn the_seed_store_of_the_drive_has_one_received_message() {
    let seed: Value = serde_json::from_str(&fs::read_to_string(SEED).unwrap()).unwrap();
    let keys = [
        "version",
        "persons",
        "threads",
        "rules",
        "lastRule",
        "held",
        "parleys",
        "asks",
        "todos",
        "callerTodos",
    ];
    let mut found: Vec<&str> = seed
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    found.sort_unstable();
    let mut wanted = keys.to_vec();
    wanted.sort_unstable();
    assert_eq!(found, wanted);
    assert_eq!(seed["version"], 1);
    assert_eq!(seed["lastRule"], 0);
    for list in ["rules", "held", "parleys", "asks", "todos", "callerTodos"] {
        assert_eq!(seed[list], json!([]), "{list}");
    }

    let persons = seed["persons"].as_array().unwrap();
    assert_eq!(persons.len(), 1);
    let person = &persons[0]["id"];
    let threads = seed["threads"].as_array().unwrap();
    assert_eq!(threads.len(), 1);
    let thread = &threads[0];
    assert_eq!(thread["persons"], json!([person]));
    let messages = thread["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 1);
    let message = &messages[0];
    assert_eq!(message["thread"], thread["id"]);
    assert_eq!(&message["from"], person);
    assert_eq!(message["direction"], "in");
    assert_eq!(message["state"], "received");
    assert!(message.get("changed").is_none());
    assert!(message.get("at").is_none());
}

#[test]
fn the_drive_seeds_the_store_before_the_stack_check() {
    let script = fs::read_to_string(SCRIPT).unwrap();
    assert!(script.contains("tools/drive-store.json"));
    let load = script
        .find("store load")
        .expect("drive.js runs no store load");
    let check = script
        .find("--host ${HOST} tree")
        .expect("drive.js starts no host");
    assert!(load < check, "the store load comes after the host starts");
}

/// Fails when `node --check` refuses the tool `file`.
fn node_check_tool(file: &str) {
    let checked = output(
        Command::new("node").arg("--check").arg(file),
        "node --check",
    );
    assert!(
        checked.status.success(),
        "{file}: {}",
        String::from_utf8_lossy(&checked.stderr)
    );
}

#[test]
fn the_stack_check_of_the_drive_parses() {
    node_check_tool(STACK_CHECK);
}

#[test]
fn the_store_read_of_the_drive_parses() {
    node_check_tool(STORE_READ);
}

#[test]
fn the_ask_read_of_the_drive_parses() {
    node_check_tool(ASK_READ);
}

#[test]
fn the_host_connection_of_the_drive_tools_parses() {
    node_check_tool(HOST_CLIENT);
}

#[test]
fn the_drive_and_its_path_name_no_store_json() {
    for file in [SCRIPT, PATH_DOC] {
        let text = fs::read_to_string(file)
            .unwrap()
            .replace("drive-store.json", "")
            .replace("models-store.json", "");
        assert!(!text.contains("store.json"), "{file} names store.json");
    }
}

#[test]
fn the_pi_agent_folder_of_the_drive_has_no_package() {
    let sandbox = Sandbox::new();
    let user = sandbox.home.join(".pi/agent");
    fs::create_dir_all(&user).unwrap();
    fs::write(
        user.join("auth.json"),
        "{\"claude-pool\":{\"key\":\"secret\"}}\n",
    )
    .unwrap();
    let settings = json!({
        "defaultProvider": "claude-pool",
        "packages": ["npm:@vzlentin/pi-workflows", "npm:@vzlentin/pi-agents", "git:github.com/Vzlentin/pi-black"],
    });
    fs::write(user.join("settings.json"), settings.to_string()).unwrap();
    let folder = sandbox.temp.join("pi-agent");
    let env_file = sandbox.temp.join("env.sh");
    fs::write(&env_file, "export XDG_STATE_HOME=/tmp/state\n").unwrap();

    let made = output(
        Command::new("sh")
            .arg(PI_AGENT)
            .arg(&folder)
            .arg(&env_file)
            .env("HOME", &sandbox.home)
            .env("XDG_CONFIG_HOME", &sandbox.config)
            .env("XDG_STATE_HOME", &sandbox.state)
            .env("PATH", safe_path())
            .env_remove("PI_CODING_AGENT_DIR"),
        "pi-agent.sh",
    );
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );

    let sourced = output(
        Command::new("sh")
            .arg("-c")
            .arg(". \"$1\" && printf '%s' \"$PI_CODING_AGENT_DIR\"")
            .arg("sh")
            .arg(&env_file)
            .env("HOME", &sandbox.home)
            .env("PATH", safe_path())
            .env_remove("PI_CODING_AGENT_DIR"),
        "sh",
    );
    assert_eq!(
        String::from_utf8_lossy(&sourced.stdout),
        folder.to_str().unwrap()
    );

    let written: Value =
        serde_json::from_str(&fs::read_to_string(folder.join("settings.json")).unwrap()).unwrap();
    assert_eq!(written["packages"], json!([]));
    assert_eq!(written["defaultProvider"], "claude-pool");

    let auth = folder.join("auth.json");
    assert!(
        fs::symlink_metadata(&auth)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_link(&auth).unwrap(), user.join("auth.json"));
    let models = folder.join("models.json");
    assert!(
        fs::symlink_metadata(&models)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(!models.exists());
}

const RUNNER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/drive-run.mjs");

/// The run of the drive script by `tests/fixtures/drive-run.mjs` on `scenario`, with its folders in `sandbox`: the
/// result, the prompts of the tester and the shell calls. The drive gets a temporary `--projects` folder unless the
/// scenario sets `args.projects`, and `null` there gives no `--projects`.
fn drive_run(sandbox: &Sandbox, mut scenario: Value) -> Value {
    scenario["folder"] = json!(sandbox.temp);
    if scenario.get("args").is_none() {
        scenario["args"] = json!({});
    }
    let args = scenario["args"].as_object_mut().unwrap();
    match args.get("projects") {
        None => {
            let projects = sandbox.temp.join("projects");
            fs::create_dir_all(&projects).unwrap();
            args.insert("projects".into(), json!(projects));
        }
        Some(Value::Null) => {
            args.remove("projects");
        }
        Some(_) => {}
    }
    let file = sandbox.temp.join("scenario.json");
    fs::write(&file, scenario.to_string()).unwrap();
    let done = output(
        Command::new("node")
            .arg(RUNNER)
            .arg(&file)
            .env("HOME", &sandbox.home)
            .env("XDG_CONFIG_HOME", &sandbox.config)
            .env("XDG_STATE_HOME", &sandbox.state)
            .env("PATH", safe_path()),
        "drive-run.mjs",
    );
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    serde_json::from_slice(&done.stdout).unwrap()
}

/// An answer of the tester with the step lines `steps`, `(step, word)`, and no finding.
fn answer(steps: &[(u32, &str)]) -> String {
    let lines: Vec<String> = steps
        .iter()
        .map(|(step, word)| format!("{step} {word}: evidence {step} `screen`"))
        .collect();
    format!(
        "## path\n{}\n## findings\nnone\n## not tested\nnone\n",
        lines.join("\n")
    )
}

/// An answer of the tester on the path of 11 steps, with the word of each step in order.
fn path(words: [&str; 11]) -> String {
    let steps: Vec<(u32, &str)> = (1..).zip(words).collect();
    answer(&steps)
}

/// The state of each step of the result of `run`.
fn states(run: &Value) -> Vec<String> {
    run["result"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["state"].as_str().unwrap().to_owned())
        .collect()
}

/// The evidence of the step `step` of the result of `run`.
fn evidence(run: &Value, step: usize) -> String {
    run["result"]["steps"][step - 1]["evidence"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The prompts that the tester got in `run`.
fn prompts(run: &Value) -> Vec<String> {
    run["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|prompt| prompt["prompt"].as_str().unwrap().to_owned())
        .collect()
}

/// The shell calls of `run` that contain `text`.
fn calls_with(run: &Value, text: &str) -> Vec<String> {
    run["calls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|call| call["cmd"].as_str().unwrap().to_owned())
        .filter(|cmd| cmd.contains(text))
        .collect()
}

/// The first line of the report of `run`.
fn header(run: &Value) -> String {
    run["result"]["report"][0].as_str().unwrap().to_owned()
}

const ORDA_CHECK: &str = "screen plain 2>/dev/null";

#[test]
fn a_drive_with_no_pending_step_asks_the_tester_once() {
    let sandbox = Sandbox::new();
    let run = drive_run(&sandbox, json!({ "answers": [path(["pass"; 11])] }));

    assert_eq!(prompts(&run).len(), 1);
    assert!(calls_with(&run, ORDA_CHECK).is_empty());
    assert!(
        prompts(&run)[0].contains("thread `7`, message `8`"),
        "{}",
        prompts(&run)[0]
    );
    assert_eq!(run["result"]["status"], "passed");
    assert_eq!(
        header(&run),
        "drive 11 passed · 0 failed · 0 pending · orda abc1234 · script def5678 · host qa"
    );
    let step = run["result"]["steps"][0].as_object().unwrap();
    let mut keys: Vec<&str> = step.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["evidence", "state", "step", "title"]);
    assert_eq!(
        run["result"]["report"][1],
        "✓ 1  Start a parley on a typed text: evidence 1 `screen`"
    );
}

#[test]
fn the_drive_takes_the_path_the_seed_and_the_tools_from_the_checkout_of_repo() {
    let sandbox = Sandbox::new();
    let copy = sandbox.temp.join("copy");
    fs::create_dir_all(copy.join("docs")).unwrap();
    fs::create_dir_all(copy.join("tools")).unwrap();
    let own = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/drive.md")).unwrap();
    let renamed = own.replacen(
        "1. Start a parley on a typed text",
        "1. Start a parley in the copy",
        1,
    );
    assert_ne!(renamed, own);
    fs::write(copy.join("docs/drive.md"), renamed).unwrap();
    fs::copy(SEED, copy.join("tools/drive-store.json")).unwrap();
    fs::copy(STACK, copy.join("tools/stack.json")).unwrap();
    let run = drive_run(
        &sandbox,
        json!({
            "args": { "repo": copy },
            "store": "absent",
            "answers": [path(["pass"; 11])],
            "clock": [1_700_000_123],
        }),
    );

    assert!(run["result"]["failure"].is_null(), "{}", run["result"]);
    assert_eq!(
        run["result"]["report"][1],
        "✓ 1  Start a parley in the copy: evidence 1 `screen`"
    );
    let copy = fs::canonicalize(&copy).unwrap();
    let copy = copy.to_str().unwrap();
    let facts = &prompts(&run)[0];
    assert!(
        facts.contains(&format!("`{copy}/docs/drive.md`")),
        "{facts}"
    );
    assert!(
        facts.contains(&format!("`{copy}/tools/term.py`")),
        "{facts}"
    );
    for tool in ["tools/store-read.mjs", "tools/ask-read.mjs"] {
        assert!(facts.contains(&format!("node '{copy}/{tool}' ")), "{facts}");
    }
    for tool in [
        "tools/pi-agent.sh",
        "tools/stack-check.mjs",
        "tools/store-read.mjs",
        "tools/drive-folder.sh",
        "tools/drive-store.json",
        "tools/stack.json",
        "tools/term.py",
        "tests/fixtures/vault",
    ] {
        let calls = calls_with(&run, tool);
        assert!(!calls.is_empty(), "{tool}");
        for call in calls {
            assert!(call.contains(&format!("{copy}/{tool}")), "{call}");
        }
    }
    for own in ["/tools/", "/docs/"] {
        let own = format!("{}{own}", env!("CARGO_MANIFEST_DIR"));
        assert!(calls_with(&run, &own).is_empty(), "{own}");
    }
}

#[test]
fn the_drive_seeds_an_absent_store_with_the_time_of_the_load() {
    let sandbox = Sandbox::new();
    let run = drive_run(
        &sandbox,
        json!({
            "store": "absent",
            "answers": [path(["pass"; 11])],
            "clock": [1_700_000_123],
        }),
    );

    assert!(run["result"]["failure"].is_null(), "{}", run["result"]);
    let file = sandbox.temp.join("drive/seed.json");
    let mut stamped: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    let message = stamped["threads"][0]["messages"][0]
        .as_object_mut()
        .unwrap();
    assert_eq!(message.remove("at"), Some(json!(1_700_000_123_000_u64)));
    let seed: Value = serde_json::from_str(&fs::read_to_string(SEED).unwrap()).unwrap();
    assert_eq!(stamped, seed);
    let loads = calls_with(&run, "store load");
    assert_eq!(loads.len(), 1);
    assert!(loads[0].contains("seed.json"), "{}", loads[0]);
    assert!(!loads[0].contains("tools/drive-store.json"), "{}", loads[0]);
}

#[test]
fn the_agents_of_the_drive_keep_their_memory_in_the_project_and_out_of_git() {
    let sandbox = Sandbox::new();
    let run = drive_run(
        &sandbox,
        json!({
            "environment": true,
            "answers": [path(["pass"; 11])],
        }),
    );

    assert!(run["result"]["failure"].is_null(), "{}", run["result"]);
    let repo = fs::canonicalize(sandbox.temp.join("drive"))
        .unwrap()
        .join("repo");
    let memory = repo.join(".optmem");
    assert!(memory.is_dir());
    let exclude = fs::read_to_string(repo.join(".git/info/exclude")).unwrap();
    assert!(exclude.lines().any(|line| line == ".optmem/"), "{exclude}");

    let sourced = output(
        Command::new("sh")
            .arg("-c")
            .arg(". \"$1\" && printf '%s' \"$MEMORY_DIR\"")
            .arg("sh")
            .arg(sandbox.temp.join("drive/env.sh"))
            .env("HOME", &sandbox.home)
            .env("PATH", safe_path())
            .env_remove("MEMORY_DIR"),
        "sh",
    );
    assert_eq!(
        String::from_utf8_lossy(&sourced.stdout),
        memory.to_str().unwrap()
    );
}

#[test]
fn the_drive_loads_no_seed_into_a_store_that_exists() {
    let sandbox = Sandbox::new();
    let run = drive_run(&sandbox, json!({ "answers": [path(["pass"; 11])] }));

    assert!(calls_with(&run, "store load").is_empty());
    assert!(!sandbox.temp.join("drive/seed.json").exists());
}

#[test]
fn the_drive_asks_again_in_the_same_orda_only_for_the_pending_steps_whose_needs_passed() {
    let sandbox = Sandbox::new();
    let first = path([
        "pass", "pass", "pass", "pass", "pass", "fail", "pending", "pending", "pass", "pass",
        "pending",
    ]);
    let second = answer(&[(8, "pass"), (11, "pending")]);
    let run = drive_run(
        &sandbox,
        json!({ "answers": [first, second], "running": [true] }),
    );

    let asked = prompts(&run);
    assert_eq!(asked.len(), 2);
    assert!(
        asked[1].contains("the steps 8, 11 of the path pending"),
        "{}",
        asked[1]
    );
    assert!(asked[1].contains("Orda still runs"), "{}", asked[1]);
    assert_eq!(calls_with(&run, "nohup").len(), 1);
    assert_eq!(
        states(&run),
        [
            "passed", "passed", "passed", "passed", "passed", "failed", "pending", "passed",
            "passed", "passed", "pending"
        ]
    );
    assert_eq!(
        evidence(&run, 7),
        "evidence 7 `screen`; not asked again: step 6 is failed"
    );
    assert_eq!(evidence(&run, 8), "evidence 8 `screen`");
    assert_eq!(run["result"]["status"], "failed");
    assert_eq!(
        header(&run),
        "drive 8 passed · 1 failed · 2 pending · orda abc1234 · script def5678 · host qa"
    );
    assert_eq!(
        run["result"]["report"][7],
        "○ 7  Read the ended ship: evidence 7 `screen`; not asked again: step 6 is failed"
    );
}

#[test]
fn a_pending_step_9_is_not_asked_again_when_step_8_failed() {
    let sandbox = Sandbox::new();
    let mut words = ["pass"; 11];
    words[7] = "fail";
    words[8] = "pending";
    words[10] = "pending";
    let second = answer(&[(11, "pass")]);
    let run = drive_run(
        &sandbox,
        json!({ "answers": [path(words), second], "running": [true] }),
    );

    let asked = prompts(&run);
    assert_eq!(asked.len(), 2);
    assert!(
        asked[1].contains("the steps 11 of the path pending"),
        "{}",
        asked[1]
    );
    assert_eq!(states(&run)[8], "pending");
    assert_eq!(
        evidence(&run, 9),
        "evidence 9 `screen`; not asked again: step 8 is failed"
    );
}

#[test]
fn an_ended_orda_starts_again_with_the_time_of_the_turn_and_asks_the_steps_of_the_parley_again() {
    let sandbox = Sandbox::new();
    let mut words = ["pending"; 11];
    words[0] = "pass";
    let again: Vec<(u32, &str)> = (2..=11).map(|step| (step, "pass")).collect();
    let run = drive_run(
        &sandbox,
        json!({ "answers": [path(words), answer(&again)], "running": [false] }),
    );

    let serves = calls_with(&run, "nohup");
    assert_eq!(serves.len(), 2);
    assert!(serves[0].contains("--deadline 1800 "), "{}", serves[0]);
    assert!(serves[1].contains("--deadline 1800 "), "{}", serves[1]);
    assert!(calls_with(&run, "' deadline ").is_empty());
    let asked = prompts(&run);
    // The parley of step 1 is in the store, so the steps that need it are asked again.
    assert!(
        asked[1].contains("the steps 2, 3, 4, 5, 6, 7, 8, 9, 10, 11 of the path pending"),
        "{}",
        asked[1]
    );
    assert!(asked[1].contains("started `orda qa` again"), "{}", asked[1]);
    assert!(
        asked[1].contains("The time of this turn: 30 min."),
        "{}",
        asked[1]
    );
    assert_eq!(states(&run), ["passed"; 11]);
}

#[test]
fn with_step_1_asked_again_the_steps_that_need_it_are_asked_again_too() {
    let sandbox = Sandbox::new();
    let mut words = ["pending"; 11];
    words[7..].fill("pass");
    let again: Vec<(u32, &str)> = (1..=7).map(|step| (step, "pass")).collect();
    let run = drive_run(
        &sandbox,
        json!({ "answers": [path(words), answer(&again)], "running": [false] }),
    );

    assert!(prompts(&run)[1].contains("the steps 1, 2, 3, 4, 5, 6, 7 of the path pending"));
    assert_eq!(states(&run), ["passed"; 11]);
    assert_eq!(run["result"]["status"], "passed");
}

#[test]
fn the_pending_turn_in_a_live_orda_moves_the_deadline_to_its_own_time() {
    let sandbox = Sandbox::new();
    let mut words = ["pass"; 11];
    words[7] = "pending";
    words[10] = "pending";
    let cases = [(json!({}), 960, 16), (json!({ "budget": 10 }), 600, 10)];
    for (args, seconds, minutes) in cases {
        let second = answer(&[(8, "pass"), (11, "pass")]);
        let run = drive_run(
            &sandbox,
            json!({ "args": args, "answers": [path(words), second], "running": [true] }),
        );

        assert_eq!(calls_with(&run, "nohup").len(), 1);
        let moves = calls_with(&run, "' deadline ");
        assert_eq!(moves.len(), 1);
        assert!(
            moves[0].contains(&format!("' deadline {seconds} ")),
            "{}",
            moves[0]
        );
        let asked = prompts(&run);
        assert!(
            asked[1].contains(&format!("The time of this turn: {minutes} min.")),
            "{}",
            asked[1]
        );
        assert_eq!(states(&run), ["passed"; 11]);
    }
}

#[test]
fn the_lines_after_a_step_line_are_more_evidence_of_that_step_in_both_turns() {
    let sandbox = Sandbox::new();
    let mut first = path(["pass"; 11]).replace(
        "1 pass: evidence 1 `screen`\n",
        "1 pass: evidence 1 `screen`\n- more `one`\n- and `two`\n",
    );
    first = first.replace("11 pass: evidence 11 `screen`", "11 pending: not reached");
    let second = "## path\n11 pending: I reached all but the last check:\n- the list `rules`\n## findings\nnone\n## not tested\nnone\n";
    let run = drive_run(
        &sandbox,
        json!({ "answers": [first, second], "running": [true] }),
    );

    assert!(run["result"]["failure"].is_null(), "{}", run["result"]);
    assert!(run["result"]["findings"].as_array().unwrap().is_empty());
    assert_eq!(
        evidence(&run, 1),
        "evidence 1 `screen` - more `one` - and `two`"
    );
    assert_eq!(evidence(&run, 2), "evidence 2 `screen`");
    assert_eq!(
        evidence(&run, 11),
        "I reached all but the last check: - the list `rules`"
    );
}

#[test]
fn a_bad_pending_turn_is_a_finding_and_the_contract_turn_still_comes() {
    let sandbox = Sandbox::new();
    let contract = sandbox.temp.join("contract.md");
    fs::write(&contract, "A user can press x.\n").unwrap();
    let mut words = ["pass"; 11];
    words[10] = "pending";
    let checked = "## findings\nnone\n## not tested\nnone\n";
    let cases = [
        (
            json!(answer(&[(10, "pass")])),
            "the pending turn of the tester does not follow the form: the path has a line for the step 10, which was not asked",
        ),
        (
            json!({ "error": "boom" }),
            "the pending turn of the tester failed: boom",
        ),
    ];
    for (second, finding) in cases {
        let run = drive_run(
            &sandbox,
            json!({
                "args": { "contract": contract },
                "answers": [path(words), second, checked],
                "running": [true],
            }),
        );

        assert_eq!(run["result"]["findings"], json!([finding]));
        assert_eq!(evidence(&run, 11), "evidence 11 `screen`");
        assert_eq!(states(&run)[10], "pending");
        let asked = prompts(&run);
        assert_eq!(asked.len(), 3);
        assert!(asked[2].starts_with("## drive contract"), "{}", asked[2]);
    }
}

#[test]
fn a_deadline_that_does_not_move_in_a_live_orda_is_a_finding_and_no_pending_turn() {
    let sandbox = Sandbox::new();
    let mut words = ["pass"; 11];
    words[10] = "pending";
    let run = drive_run(
        &sandbox,
        json!({
            "answers": [path(words)],
            "running": [true],
            "deadline": "no server\nat /tmp/term.sock",
        }),
    );

    assert_eq!(prompts(&run).len(), 1);
    assert_eq!(calls_with(&run, "' deadline ").len(), 1);
    assert_eq!(states(&run)[10], "pending");
    assert_eq!(evidence(&run, 11), "evidence 11 `screen`");
    assert_eq!(
        run["result"]["findings"],
        json!(["the pending turn did not start: the deadline of term.py did not move: no server"])
    );
}

#[test]
fn a_step_with_no_line_in_the_path_answer_is_pending_and_asked_again() {
    let sandbox = Sandbox::new();
    let first: Vec<(u32, &str)> = (1..=10).map(|step| (step, "pass")).collect();
    let run = drive_run(
        &sandbox,
        json!({
            "answers": [answer(&first), answer(&[(11, "pass")])],
            "running": [true],
        }),
    );

    let asked = prompts(&run);
    assert_eq!(asked.len(), 2);
    assert!(
        asked[1].contains("the steps 11 of the path pending"),
        "{}",
        asked[1]
    );
    assert_eq!(states(&run), ["passed"; 11]);
    assert_eq!(run["result"]["status"], "passed");
}

#[test]
fn a_step_with_no_line_in_the_pending_answer_stays_pending() {
    let sandbox = Sandbox::new();
    let mut words = ["pass"; 11];
    words[9] = "pending";
    words[10] = "pending";
    let run = drive_run(
        &sandbox,
        json!({
            "answers": [path(words), answer(&[(11, "pass")])],
            "running": [true],
        }),
    );

    assert!(prompts(&run)[1].contains("the steps 10, 11 of the path pending"));
    assert_eq!(states(&run)[9..], ["pending", "passed"]);
    assert_eq!(evidence(&run, 10), "no line in the answer");
    assert!(run["result"]["findings"].as_array().unwrap().is_empty());
    assert_eq!(
        header(&run),
        "drive 10 passed · 0 failed · 1 pending · orda abc1234 · script def5678 · host qa"
    );
}

#[test]
fn a_path_answer_in_another_form_fails_each_step_as_not_reached() {
    let sandbox = Sandbox::new();
    let cases = [
        (
            answer(&[(2, "pass"), (1, "pass")]),
            "the line for the step 1 comes after the line for the step 2",
        ),
        (
            answer(&[(1, "pass"), (1, "fail")]),
            "the line for the step 1 comes after the line for the step 1",
        ),
        (
            answer(&[(12, "pass")]),
            "the path has a line for the step 12, which was not asked",
        ),
        (
            answer(&[(1, "skip")]),
            "the line `1 skip: evidence 1 `screen`` is not `<n> pass|fail|pending: <evidence>`",
        ),
        (
            "## path\n- early\n1 pass: evidence\n## findings\nnone\n## not tested\nnone\n"
                .to_owned(),
            "the line `- early` is not `<n> pass|fail|pending: <evidence>`",
        ),
        (
            "## findings\nnone\n## path\nnone\n## not tested\nnone\n".to_owned(),
            "the section `## findings` comes where `## path` must come",
        ),
    ];
    for (first, why) in cases {
        let run = drive_run(&sandbox, json!({ "answers": [first] }));

        assert_eq!(prompts(&run).len(), 1);
        assert_eq!(states(&run), ["failed"; 11]);
        assert_eq!(evidence(&run, 3), "not reached");
        assert_eq!(
            header(&run),
            "drive 0 passed · 11 failed · 0 pending · orda abc1234 · script def5678 · host qa"
        );
        assert_eq!(
            run["result"]["failure"],
            format!("the answer of the tester does not follow the form: {why}")
        );
    }
}

/// The pin of `name` in `tools/stack.json`.
fn pin(name: &str) -> String {
    let stack: Value = serde_json::from_str(&fs::read_to_string(STACK).unwrap()).unwrap();
    stack[name].as_str().unwrap().to_owned()
}

#[test]
fn a_drive_with_no_projects_checkout_stops_before_the_build() {
    let sandbox = Sandbox::new();
    let run = drive_run(
        &sandbox,
        json!({ "args": { "projects": null }, "answers": [] }),
    );

    assert_eq!(
        run["result"]["failure"],
        "the drive needs --projects <checkout>"
    );
    assert_eq!(states(&run), ["failed"; 11]);
    assert_eq!(evidence(&run, 1), "not reached");
    assert!(prompts(&run).is_empty());
    assert!(calls_with(&run, "cargo build").is_empty());
}

#[test]
fn the_drive_names_its_host_loads_the_projects_entry_and_unsets_a_leaked_host() {
    let sandbox = Sandbox::new();
    let run = drive_run(
        &sandbox,
        json!({ "environment": true, "answers": [path(["pass"; 11])] }),
    );

    assert!(run["result"]["failure"].is_null(), "{}", run["result"]);
    let s = fs::canonicalize(sandbox.temp.join("drive")).unwrap();
    let harness = s.join("config/harness");
    let hosts: Value =
        serde_json::from_str(&fs::read_to_string(harness.join("hosts.json")).unwrap()).unwrap();
    assert_eq!(hosts, json!({ "qa": s.join("repo") }));
    assert!(!harness.join("projects.json").exists());
    let entries: Value =
        serde_json::from_str(&fs::read_to_string(harness.join("entries.json")).unwrap()).unwrap();
    let projects = fs::canonicalize(sandbox.temp.join("projects")).unwrap();
    assert_eq!(
        entries["projects"],
        json!(projects.join("dist/projects/index.js"))
    );

    let sourced = output(
        Command::new("sh")
            .arg("-c")
            .arg(". \"$1\" && printf '%s %s' \"${HARNESS_HOST-unset}\" \"${ORDA_PROJECTS-unset}\"")
            .arg("sh")
            .arg(s.join("env.sh"))
            .env("HOME", &sandbox.home)
            .env("PATH", safe_path())
            .env("HARNESS_HOST", "leaked")
            .env("ORDA_PROJECTS", "leaked"),
        "sh",
    );
    assert_eq!(String::from_utf8_lossy(&sourced.stdout), "unset unset");
}

#[test]
fn the_drive_builds_the_projects_checkout_and_runs_the_host_commands_with_host() {
    let sandbox = Sandbox::new();
    let run = drive_run(
        &sandbox,
        json!({
            "store": "absent",
            "answers": [path(["pass"; 11])],
            "clock": [1_700_000_123],
        }),
    );

    assert!(run["result"]["failure"].is_null(), "{}", run["result"]);
    let projects = fs::canonicalize(sandbox.temp.join("projects")).unwrap();
    let projects = projects.to_str().unwrap();
    let builds = calls_with(&run, "build-projects.log");
    assert_eq!(builds.len(), 1);
    assert!(
        builds[0].starts_with(&format!("cd '{projects}' && ")),
        "{}",
        builds[0]
    );
    let wrappers = calls_with(&run, "/bin/projects'");
    assert_eq!(wrappers.len(), 1);
    assert!(
        wrappers[0].contains(&format!("exec node '\\''{projects}/dist/cli.js'\\''")),
        "{}",
        wrappers[0]
    );
    assert_eq!(calls_with(&run, "projects --host qa store load").len(), 1);
    assert_eq!(calls_with(&run, "harness --host qa tree").len(), 1);
    assert_eq!(
        calls_with(&run, &format!("store-read.mjs' '{projects}' qa > ")).len(),
        1
    );
    let facts = &prompts(&run)[0];
    assert!(
        facts.contains("harness PATH, workflows PATH, projects abc1234"),
        "{facts}"
    );
    assert!(facts.contains("The host: `qa`"), "{facts}");
}

#[test]
fn a_checkout_off_its_pin_stops_the_drive() {
    let sandbox = Sandbox::new();
    let run = drive_run(
        &sandbox,
        json!({
            "heads": { "projects": "0123456789abcdef0123456789abcdef01234567" },
            "answers": [],
        }),
    );

    let projects = fs::canonicalize(sandbox.temp.join("projects")).unwrap();
    assert_eq!(
        run["result"]["failure"],
        format!(
            "--projects {} is at 0123456, not at the pin {} of tools/stack.json",
            projects.display(),
            &pin("projects")[..7]
        )
    );
    assert_eq!(states(&run), ["failed"; 11]);
    assert!(calls_with(&run, "cargo build").is_empty());
}

#[test]
fn a_workflows_checkout_that_bundles_another_harness_stops_the_drive() {
    let sandbox = Sandbox::new();
    let harness = sandbox.temp.join("harness");
    let workflows = sandbox.temp.join("workflows");
    fs::create_dir_all(&harness).unwrap();
    fs::create_dir_all(workflows.join("node_modules")).unwrap();
    let lock = |commit: &str| {
        let resolved = format!("git+https://github.com/Vzlentin/harness.git#{commit}");
        let text =
            json!({ "packages": { "node_modules/@vzlentin/harness": { "resolved": resolved } } });
        fs::write(
            workflows.join("node_modules/.package-lock.json"),
            text.to_string(),
        )
        .unwrap();
    };
    let args = json!({ "harness": harness, "workflows": workflows });

    lock("1111111111111111111111111111111111111111");
    let run = drive_run(&sandbox, json!({ "args": args, "answers": [] }));
    let workflows = fs::canonicalize(&workflows).unwrap();
    assert_eq!(
        run["result"]["failure"],
        format!(
            "the workflows checkout bundles harness 1111111, not the --harness checkout at {}: run npm ci in {}",
            &pin("harness")[..7],
            workflows.display()
        )
    );
    assert!(prompts(&run).is_empty());

    lock(&pin("harness"));
    let run = drive_run(
        &sandbox,
        json!({ "args": args, "answers": [path(["pass"; 11])] }),
    );
    assert!(run["result"]["failure"].is_null(), "{}", run["result"]);
}
