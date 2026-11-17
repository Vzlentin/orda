use std::fs;

use orda::model::wiki::NoteText;
use orda::model::wiki::flowchart::{self, Direction, Flowchart};

use crate::support::fixture;

/// The flowchart of the block of the fixture `flowchart/<name>.md`, when the note reads one, and checks that its range
/// is every line of the block.
fn chart(name: &str) -> Option<Flowchart> {
    let text = fs::read_to_string(fixture(&format!("flowchart/{name}.md"))).unwrap();
    let mut charts = NoteText::read(&text).charts;
    assert!(charts.len() <= 1, "{name}: {charts:?}");
    let chart = charts.pop()?;
    assert_eq!(chart.lines, 0..text.lines().count(), "{name}");
    Some(chart.flowchart)
}

/// The lines of the text of each node of `chart`, in order.
fn texts(chart: &Flowchart) -> Vec<Vec<&str>> {
    chart
        .nodes
        .iter()
        .map(|node| node.text.iter().map(String::as_str).collect())
        .collect()
}

/// The ID of the node out of each link of `chart`, the ID of the node into it and its text, in order.
fn links(chart: &Flowchart) -> Vec<(&str, &str, Option<&str>)> {
    chart
        .edges
        .iter()
        .map(|edge| {
            (
                chart.nodes[edge.from].id.as_str(),
                chart.nodes[edge.to].id.as_str(),
                edge.label.as_deref(),
            )
        })
        .collect()
}

#[test]
fn reads_the_nodes_and_the_texts_of_the_links_of_a_flowchart_from_left_to_right() {
    let chart = chart("ipython-toolkit").expect("a flowchart");

    assert_eq!(chart.direction, Direction::Right);
    assert_eq!(
        texts(&chart),
        [
            ["the agent"],
            ["code, docs, config"],
            ["commands, tests and searches"],
            ["data in memory"],
            ["data files"],
            ["computed data: json, jsonl, csv, xlsx"],
        ]
    );
    assert_eq!(
        links(&chart),
        [
            ("agent", "files", Some("write, edit")),
            ("agent", "commands", Some("bash")),
            ("agent", "kernel", Some("ipython")),
            ("inputs", "kernel", Some("hs.charge")),
            ("kernel", "results", Some("hs.sauve")),
        ]
    );
}

#[test]
fn reads_a_flowchart_from_top_to_bottom_with_its_nodes_in_the_order_of_their_first_use() {
    let chart = chart("parley").expect("a flowchart");

    assert_eq!(chart.direction, Direction::Down);
    let ids: Vec<&str> = chart.nodes.iter().map(|node| node.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "rec", "render", "theme", "mods", "page", "radius", "claude", "local"
        ]
    );
    assert_eq!(texts(&chart)[1], ["render.mjs"]);
    assert!(chart.edges.iter().all(|edge| edge.label.is_none()));
    assert_eq!(chart.edges.len(), 7);
}

#[test]
fn reads_the_shapes_the_quotes_the_line_breaks_and_each_form_of_a_link_text() {
    let plan = chart("stack-delivery-plan").expect("a flowchart");
    assert_eq!(texts(&plan)[1], ["size"]);
    assert_eq!(texts(&plan)[3], ["workflow ship -> branch -> PR"]);
    assert_eq!(
        links(&plan)[..3],
        [
            ("I", "S", None),
            ("S", "P", Some("small fix")),
            ("S", "W", Some("one behavior, testable")),
        ]
    );

    let headstart = chart("headstart-v2").expect("a flowchart");
    assert_eq!(texts(&headstart)[0], ["pandas[excel], v1"]);
    assert_eq!(
        links(&headstart)[4],
        ("arrow", "parquet", Some("needed by"))
    );

    let push = chart("subagent-push").expect("a flowchart");
    assert_eq!(texts(&push)[0], ["a child finishes", "(subtree quiet)"]);
    assert_eq!(
        links(&push)[1],
        ("H", "C", Some("the parent is a child in the host"))
    );

    let forms = flowchart::read([
        "graph TD",
        "%% a comment",
        "",
        "A[(store)] -- one --- B(round)",
        "B -. two .- C",
        "C == three ==> D",
        "D -.- E",
        "E ---|\"five\"| F;",
    ])
    .expect("a flowchart");
    assert_eq!(forms.direction, Direction::Down);
    assert_eq!(texts(&forms)[..2], [["store"], ["round"]]);
    assert_eq!(
        links(&forms),
        [
            ("A", "B", Some("one")),
            ("B", "C", Some("two")),
            ("C", "D", Some("three")),
            ("D", "E", None),
            ("E", "F", Some("five")),
        ]
    );
}

#[test]
fn a_subgraph_another_kind_an_unknown_line_a_wiki_link_or_an_open_bracket_is_no_flowchart() {
    assert_eq!(chart("pi-install"), None);
    assert_eq!(chart("parley-sequence"), None);

    for line in [
        "click A call back()",
        "A[[[note]]] --> B",
        "A[open --> B",
        "A --> B & C",
    ] {
        assert_eq!(flowchart::read(["flowchart LR", line]), None, "{line}");
    }
    assert_eq!(flowchart::read(["flowchart RL", "A --> B"]), None);
}
