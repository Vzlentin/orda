//! The Mermaid flowcharts of a note: the ```` ```mermaid ```` blocks of its body that are flowcharts this reader
//! knows, with their direction, their nodes and their links.

use std::ops::Range;

/// The fence that opens a Mermaid block.
const OPEN: &str = "```mermaid";

/// The fence that closes a block.
const CLOSE: &str = "```";

/// The links that have no text inside them, longest first where one starts another.
const ARROWS: [&str; 5] = ["-.->", "-.-", "-->", "---", "==>"];

/// The shapes of a node: the mark that opens its text and the mark that closes it, `[(` before `[`.
const SHAPES: [(&str, &str); 4] = [("[(", ")]"), ("[", "]"), ("(", ")"), ("{", "}")];

/// A flowchart block of a body: the range of its lines, fences included, and its flowchart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chart {
    pub lines: Range<usize>,
    pub flowchart: Flowchart,
}

/// Where the links of a flowchart go: to the right, or down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Right,
    Down,
}

/// A node: its ID, and the lines of its text, its ID when it has no text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub id: String,
    pub text: Vec<String>,
}

/// A link from the node `from` to the node `to`, by their indexes, with its text when it has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub label: Option<String>,
}

/// A flowchart: its direction, its nodes in the order of their first use, and its links in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flowchart {
    pub direction: Direction,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

/// The flowcharts of the lines `body`: each block from a line ```` ```mermaid ```` to the next line ```` ``` ````
/// whose lines `read` reads.
pub fn charts(body: &[String]) -> Vec<Chart> {
    let mut charts = Vec::new();
    let mut at = 0;

    while at < body.len() {
        let end = (body[at].trim() == OPEN)
            .then(|| body[at + 1..].iter().position(|line| line.trim() == CLOSE))
            .flatten()
            .map(|length| at + 1 + length);
        let Some(end) = end else {
            at += 1;
            continue;
        };
        if let Some(flowchart) = read(body[at + 1..end].iter().map(String::as_str)) {
            charts.push(Chart {
                lines: at..end + 1,
                flowchart,
            });
        }
        at = end + 1;
    }
    charts
}

/// The flowchart of the lines of a Mermaid block, or none when it is no flowchart that this reader knows. Its first
/// line is `flowchart` or `graph` then `LR`, `TB` or `TD`. Each next line is a node, or nodes joined by links. A node
/// is an ID of letters, digits and `_`, then its text in `[ ]`, `( )`, `[( )]` or `{ }`, in quotes or with no bracket
/// and no quote, where `<br/>` breaks a line. A link is `-->`, `---`, `-.->`, `-.-` or `==>` with an optional text in
/// `| |`, or a text in `-- -->`, `-- ---`, `-. .->`, `-. .-` or `== ==>`. Blank lines and `%%` comments do not count.
/// Another line, a `[[` or a bracket with no end gives none.
pub fn read<'a>(lines: impl IntoIterator<Item = &'a str>) -> Option<Flowchart> {
    let mut lines = lines
        .into_iter()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("%%"));
    let mut chart = Flowchart {
        direction: direction(lines.next()?)?,
        nodes: Vec::new(),
        edges: Vec::new(),
    };

    for line in lines {
        if line.contains("[[") {
            return None;
        }
        chart.statement(line.strip_suffix(';').unwrap_or(line))?;
    }
    Some(chart)
}

/// The direction of the first line `line` of a flowchart, or none when it is no such line.
fn direction(line: &str) -> Option<Direction> {
    let mut words = line.split_whitespace();
    if !matches!(words.next()?, "flowchart" | "graph") {
        return None;
    }
    let direction = match words.next()? {
        "LR" => Direction::Right,
        "TB" | "TD" => Direction::Down,
        _ => return None,
    };
    words.next().is_none().then_some(direction)
}

impl Flowchart {
    /// Reads the line `line`: a node, then each link and the node after it.
    fn statement(&mut self, line: &str) -> Option<()> {
        let (mut from, mut rest) = self.node(line)?;

        loop {
            let left = rest.trim_start();
            if left.is_empty() {
                return Some(());
            }
            let (label, after) = arrow(left)?;
            let (to, after) = self.node(after.trim_start())?;
            self.edges.push(Edge { from, to, label });
            from = to;
            rest = after;
        }
    }

    /// The index of the node at the start of `text`, added on its first use, and the text after it. A text in a shape
    /// sets the text of the node.
    fn node<'a>(&mut self, text: &'a str) -> Option<(usize, &'a str)> {
        let end = text
            .find(|char: char| !char.is_ascii_alphanumeric() && char != '_')
            .unwrap_or(text.len());
        let (id, rest) = text.split_at(end);
        if id.is_empty() {
            return None;
        }
        let (shown, rest) = match SHAPES.iter().find(|(open, _)| rest.starts_with(open)) {
            Some((open, close)) => {
                let (shown, rest) = shape(&rest[open.len()..], close)?;
                (Some(shown), rest)
            }
            None => (None, rest),
        };
        let index = match self.nodes.iter().position(|node| node.id == id) {
            Some(index) => index,
            None => {
                self.nodes.push(Node {
                    id: id.to_owned(),
                    text: vec![id.to_owned()],
                });
                self.nodes.len() - 1
            }
        };
        if let Some(shown) = shown {
            self.nodes[index].text = shown
                .split('\n')
                .map(|line| line.trim().to_owned())
                .collect();
        }
        Some((index, rest))
    }
}

/// The text of a shape that `close` ends in `text`, with each `<br/>` as a line break, and the text after `close`:
/// a text in quotes, else a text with no bracket and no quote.
fn shape<'a>(text: &'a str, close: &str) -> Option<(String, &'a str)> {
    let (shown, rest) = match text.strip_prefix('"') {
        Some(quoted) => {
            let end = quoted.find('"')?;
            (&quoted[..end], quoted[end + 1..].strip_prefix(close)?)
        }
        None => {
            let end = text.find(close)?;
            let shown = &text[..end];
            if shown.contains(['[', ']', '(', ')', '{', '}', '"']) {
                return None;
            }
            (shown, &text[end + close.len()..])
        }
    };
    let shown = breaks(shown);

    (!shown.trim().is_empty()).then_some((shown, rest))
}

/// `text` with each `<br/>`, `<br />` or `<br>` as a line break.
fn breaks(text: &str) -> String {
    ["<br/>", "<br />", "<br>"]
        .iter()
        .fold(text.to_owned(), |text, mark| text.replace(mark, "\n"))
}

/// The text of the link at the start of `text`, when it has one, and the text after the link, or none when `text`
/// starts with no link.
fn arrow(text: &str) -> Option<(Option<String>, &str)> {
    if let Some(arrow) = ARROWS.iter().find(|arrow| text.starts_with(*arrow)) {
        let rest = &text[arrow.len()..];
        let Some(piped) = rest.trim_start().strip_prefix('|') else {
            return Some((None, rest));
        };
        let end = piped.find('|')?;
        return Some((label(&piped[..end]), &piped[end + 1..]));
    }
    let (inner, ends): (&str, &[&str]) = if let Some(inner) = text.strip_prefix("-.") {
        (inner, &[".->", ".-"])
    } else if let Some(inner) = text.strip_prefix("--") {
        (inner, &["-->", "---"])
    } else {
        (text.strip_prefix("==")?, &["==>"])
    };
    let (at, end) = ends
        .iter()
        .filter_map(|end| inner.find(end).map(|at| (at, end)))
        .min_by_key(|(at, _)| *at)?;

    Some((label(&inner[..at]), &inner[at + end.len()..]))
}

/// The text of a link, trimmed and with no quotes around it, on one line, or none when it is blank.
fn label(text: &str) -> Option<String> {
    let text = breaks(text.trim().trim_matches('"'));
    let text = text
        .split('\n')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ");

    (!text.is_empty()).then_some(text)
}
