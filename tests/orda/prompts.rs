//! The tests of the parley prompt, `.workflows/prompts/parley.md`.

use std::fs;

/// The section `## <heading>` of the parley prompt, up to the next section or the end.
fn parley_section(heading: &str) -> String {
    let text = fs::read_to_string(format!(
        "{}/.workflows/prompts/parley.md",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let start = text
        .find(&format!("\n## {heading}\n"))
        .unwrap_or_else(|| panic!("no section {heading}"))
        + 1;
    let section = &text[start..];
    let end = section.find("\n## ").unwrap_or(section.len());
    section[..end].to_owned()
}

#[test]
fn the_parley_prompt_writes_the_views_of_the_page_before_its_build() {
    let page = parley_section("The page");

    let write = page.find("page.html").unwrap();
    let build = page.find("build.mjs <slug>").unwrap();
    assert!(page.contains("<decision n=\"N\">"));
    assert!(write < build);
}

#[test]
fn the_parley_prompt_serves_the_page_and_loads_its_link_before_it_answers() {
    let page = parley_section("The page");

    let serve = page.find("harness inspect").unwrap();
    let load = page.find("GET").unwrap();
    let answer = page.find("Answer with `The page: <link>`").unwrap();
    assert!(page.contains("no server listens"));
    assert!(serve < load && load < answer);
}

#[test]
fn the_parley_prompt_stops_the_server_that_it_started_before_the_contract() {
    assert!(parley_section("The page").contains("& echo $!"));
    let contract = parley_section("The contract");

    let kill = contract.find("kill <pid>").unwrap();
    let status = contract.find("status: \"contract\"").unwrap();
    assert!(kill < status);
    assert!(contract.contains("Never stop a server that you did not start."));
}

#[test]
fn the_parley_prompt_asks_and_builds_the_page_from_the_views_files() {
    assert!(parley_section("The views").contains("parley/<slug>.views/"));
    assert!(parley_section("Ask").contains("<n>.txt"));
    let page = parley_section("The page");
    assert!(page.contains("<pre>"));
    assert!(page.contains("&lt;"));
}

#[test]
fn the_parley_prompt_keeps_the_goal_when_the_user_answers_in_his_own_words() {
    let rules = parley_section("Rules");
    assert!(
        rules.contains("Never change the goal, the title or the list of decisions by yourself")
    );
    assert!(rules.contains(
        "When his text at a question or at the read-back changes the goal, it is not an answer or a correction: add a goal decision to the file"
    ));
    assert!(rules.contains("Only his answer to that decision changes `goal`."));
    assert!(rules.contains("An `ok` at the read-back never changes the goal."));
}

#[test]
fn the_parley_prompt_changes_the_term_on_a_correction_at_the_read_back() {
    let rules = parley_section("Rules");
    assert!(rules.contains(
        "Text that the user types at the read-back is his correction: with it, he opens a decision again."
    ));
    assert!(rules.contains("Change the term of that decision to say what he wrote"));
    assert!(rules.contains("Keep its `title`: only the answer changes."));
    assert!(!rules.contains("its `title`, and `answer`"));
}
