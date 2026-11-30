//! The tests of the prompts of `.workflows/prompts/`: the envoy prompt `envoy.md` and the khan prompt `khan.md`.

use std::fs;

/// The text of the prompt file `.workflows/prompts/<file>`.
fn prompt(file: &str) -> String {
    fs::read_to_string(format!(
        "{}/.workflows/prompts/{file}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

/// The section `## <heading>` of the prompt file `file`, up to the next section or the end.
fn section(file: &str, heading: &str) -> String {
    let text = prompt(file);
    let start = text
        .find(&format!("\n## {heading}\n"))
        .unwrap_or_else(|| panic!("no section {heading} in {file}"))
        + 1;
    let section = &text[start..];
    let end = section.find("\n## ").unwrap_or(section.len());
    section[..end].to_owned()
}

#[test]
fn the_khan_prompt_keeps_exactly_one_todo_and_closes_it_last() {
    let plan = section("khan.md", "Your plan and the work item");

    assert!(plan.contains("exactly one todo of your work"), "{plan}");
    assert!(plan.contains("do not add a second todo"), "{plan}");
    assert!(!plan.contains("one todo for each"), "{plan}");
    assert!(
        plan.contains(
            "Your last act is to set this todo to `done`, or to `dropped` when you give up. When you give up, your answer gives the reason."
        ),
        "{plan}"
    );
}

#[test]
fn the_khan_prompt_closes_the_work_item_also_when_the_work_has_no_run() {
    let plan = section("khan.md", "Your plan and the work item");

    assert!(plan.contains("`item` tool"), "{plan}");
    assert!(plan.contains("`state`"), "{plan}");
    assert!(
        plan.contains("when the work has no run, when the work is done"),
        "{plan}"
    );
    assert!(
        plan.contains("Set it to `dropped` when you give up."),
        "{plan}"
    );
    assert!(
        plan.contains("before your last act on your own todo"),
        "{plan}"
    );
}

#[test]
fn the_khan_prompt_reads_a_contract_from_the_store_and_serves_it() {
    let item = section("khan.md", "The work item");

    assert!(item.contains("`item` tool"), "{item}");
    assert!(item.contains("`parley` tool"), "{item}");
    assert!(item.contains("action: \"read\""), "{item}");
    assert!(item.contains("parley:<slug> shapes item:<n>"), "{item}");
    assert!(item.contains("serves: \"item:<n>\""), "{item}");
    assert!(!item.contains("parley/<slug>"), "{item}");
    assert!(!item.contains("harness parley show"), "{item}");
}

#[test]
fn the_khan_prompt_never_names_the_project_list() {
    let text = prompt("khan.md");

    assert!(!text.contains("list: \"project\""), "{text}");
    assert!(!text.contains("project list"), "{text}");
    assert!(!text.contains("project todo"), "{text}");
}

#[test]
fn the_khan_prompt_leaves_the_end_of_a_contract_to_the_done_item() {
    let item = section("khan.md", "The work item");

    assert!(
        item.contains("the host ends the contract when you set the item `done`"),
        "{item}"
    );
    assert!(!item.contains("action: \"end\""), "{item}");
}

#[test]
fn the_envoy_prompt_takes_its_parley_before_anything_else() {
    let text = prompt("envoy.md");
    let intro = &text[..text.find("\n## ").unwrap()];

    assert!(intro.contains("The parley always exists"), "{intro}");
    assert!(
        intro.contains("Take it with the `take` action of the `parley` tool before anything else"),
        "{intro}"
    );
    assert!(!intro.contains("With no `question:` line"), "{intro}");
}

#[test]
fn the_envoy_prompt_writes_the_title_and_the_goal_of_a_new_parley_in_its_first_round() {
    let start = section("envoy.md", "Start");

    assert!(
        start.contains("the first round also sets the `title` and the `goal` of the parley"),
        "{start}"
    );
    assert!(!start.contains("also sends `item`"), "{start}");
}

#[test]
fn the_envoy_prompt_writes_the_page_serves_it_and_loads_its_link_before_it_answers() {
    let page = section("envoy.md", "The page");

    let head = page.find("`</head>`").unwrap();
    let send = page
        .find("`window.sendPrompt(text)` with one answer line")
        .unwrap();
    let serve = page.find("harness serve /tmp/pages/<slug>").unwrap();
    let load = page.find("GET").unwrap();
    let answer = page.find("Answer with `The page: <link>`").unwrap();
    assert!(
        head < send && send < serve && serve < load && load < answer,
        "{page}"
    );

    let rules = section("envoy.md", "Rules");
    assert!(
        rules.contains("Orda writes the answers of the user into the store, as the user."),
        "{rules}"
    );
}

#[test]
fn the_envoy_prompt_writes_the_answer_line_of_the_page_with_one_answer_call() {
    let answers = section("envoy.md", "The answers");

    let line = answers
        .find("An input that starts with `[<slug>]` and has no `view:` line")
        .unwrap();
    let write = answers
        .find("Write it with one `answer` call with the slug")
        .unwrap();
    let next = answers
        .find("write the next round, then do the save todos")
        .unwrap();
    assert!(line < write && write < next, "{answers}");
    assert!(
        answers.contains("with the exact words of the user"),
        "{answers}"
    );
}

#[test]
fn the_envoy_prompt_keeps_the_goal_and_the_title_and_never_writes_an_answer_of_the_user() {
    let rules = section("envoy.md", "Rules");

    assert!(rules.contains(
        "Never write an answer of the user yourself, except the answer line of the page of `A` and his correction at the read-back"
    ));
    assert!(rules.contains(
        "Only his answer to that ask, his answer to an ask whose options the goal names, or his correction of an answer that the goal names, changes the goal."
    ));
    assert!(rules.contains("An `ok` at the read-back never changes the goal."));
}

#[test]
fn the_envoy_prompt_writes_a_correction_on_the_ask_of_its_decision_and_asks_no_new_round() {
    let rules = section("envoy.md", "Rules");

    assert!(
        rules.contains("Never ask that decision again in a new round"),
        "{rules}"
    );
    assert!(!rules.contains("with the same title"), "{rules}");
    assert!(
        rules.contains("Write his new answer on the ask of that decision, with the `answer` action and the slug"),
        "{rules}"
    );
    assert!(
        rules.contains("always `words` with his exact words"),
        "{rules}"
    );
    assert!(
        rules.contains("so that the goal agrees with the terms"),
        "{rules}"
    );
}

#[test]
fn the_envoy_prompt_writes_the_new_goal_after_the_answer_to_the_goal_ask() {
    let rules = section("envoy.md", "Rules");

    assert!(
        rules.contains("When his answer to the goal ask is `b`, or his own words that change the goal, write the new goal with the `goal` field of your next `round`"),
        "{rules}"
    );
    assert!(
        rules.contains("so that the read-back and the contract show the new goal"),
        "{rules}"
    );
}

#[test]
fn the_envoy_prompt_finishes_its_save_todos_at_the_contract() {
    let rules = section("envoy.md", "Rules");
    assert!(!rules.contains("needs no todo of its own"), "{rules}");

    let contract = section("envoy.md", "The contract");
    assert!(
        contract.contains("finish each `Save to the vault` todo"),
        "{contract}"
    );
    assert!(
        contract.contains("each of your todos is `done` or `dropped`"),
        "{contract}"
    );
    assert!(contract.contains("set `design_sense`"), "{contract}");
}

#[test]
fn the_envoy_prompt_explains_on_a_question_mark_and_asks_the_same_ask_again() {
    let answers = section("envoy.md", "The answers");

    assert!(answers.contains("`?<n>` or `?`: explain"), "{answers}");
    assert!(
        answers.contains("Orda shows it beside the same ask"),
        "{answers}"
    );
    assert!(answers.contains("Save to the vault"), "{answers}");
}

#[test]
fn the_khan_prompt_asks_the_user_with_the_parley_tool() {
    let questions = section("khan.md", "The questions of your runs");

    assert!(
        questions.contains("ask it with the `parley` tool"),
        "{questions}"
    );
    assert!(questions.contains("no `slug`"), "{questions}");
    assert!(questions.contains("`?<id>`"), "{questions}");
    assert!(
        !questions.contains("end your turn with the question"),
        "{questions}"
    );

    let plan = section("khan.md", "Your plan and the work item");
    assert!(plan.contains("`Save to the vault: <title>`"), "{plan}");
}

#[test]
fn the_khan_prompt_closes_each_save_to_the_vault_todo_before_its_last_act() {
    // The host adds a `Save to the vault` todo with the answer of an ask, and an idle khan with an open todo has a line
    // on home that needs the user.
    let plan = section("khan.md", "Your plan and the work item");

    assert!(
        plan.contains("`action: \"list\"` after each answer"),
        "{plan}"
    );
    assert!(
        plan.contains("Close each one, `done` or `dropped`, before your last act"),
        "{plan}"
    );
}

#[test]
fn the_envoy_prompt_narrows_the_goal_to_the_chosen_answers_in_the_read_back_round() {
    let contract = section("envoy.md", "The contract");

    assert!(
        contract.contains(
            "when the goal names an option that the user did not choose, also set `goal`"
        ),
        "{contract}"
    );
    assert!(
        contract.contains("names only the answers that he chose, and change nothing else in it"),
        "{contract}"
    );
}

#[test]
fn the_khan_prompt_names_an_ask_by_its_title_and_never_by_its_id() {
    let questions = section("khan.md", "The questions of your runs");

    assert!(
        questions.contains("explain the tension of that ask"),
        "{questions}"
    );
    assert!(
        !questions.contains("explain the tension of the ask `<id>`"),
        "{questions}"
    );
    assert!(
        questions.contains(
            "Name the ask by its title, never by its ID or as `Ask <id>`, because the user does not see the ID."
        ),
        "{questions}"
    );
}

#[test]
fn the_khan_prompt_answers_a_question_mark_in_plain_text_and_keeps_the_ask_open() {
    let questions = section("khan.md", "The questions of your runs");

    assert!(questions.contains("Ask each new question"), "{questions}");
    assert!(
        questions.contains(
            "This is no new question: explain the tension of that ask and what each option gains and costs, in plain text that fits the view."
        ),
        "{questions}"
    );
    assert!(
        questions.contains("Write no round and drop no ask for a `?`"),
        "{questions}"
    );
    assert!(
        questions.contains("the ask stays open with the same ID until the user answers it."),
        "{questions}"
    );
}

#[test]
fn the_khan_prompt_never_asks_the_user_in_the_plain_text_of_its_last_message() {
    let questions = section("khan.md", "The questions of your runs");
    assert!(
        questions.contains(
            "Ask each new question of the user as an ask with the `parley` tool, never as the plain text of your last message, because home makes no line from the text of a message."
        ),
        "{questions}"
    );

    let land = section("khan.md", "Land a run");
    assert!(
        land.contains("do not change it: ask with the `parley` tool."),
        "{land}"
    );
}

#[test]
fn the_envoy_prompt_names_an_ask_by_its_title_and_never_by_its_id() {
    let answers = section("envoy.md", "The answers");

    assert!(
        answers.contains(
            "Name the ask by its title, never by its ID or as `Ask <n>`, because the user does not see the ID."
        ),
        "{answers}"
    );
}

#[test]
fn the_khan_prompt_sends_the_user_to_the_ask_view_and_never_to_home() {
    let questions = section("khan.md", "The questions of your runs");

    assert!(!questions.contains("answers it there"), "{questions}");
    assert!(
        !questions.contains("on home, and the user answers"),
        "{questions}"
    );
    assert!(
        questions.contains("the user answers it in the ask view"),
        "{questions}"
    );
    assert!(
        questions.contains("Never tell the user to answer on home"),
        "{questions}"
    );
}
