//! A flowchart of a note drawn with the rounded boxes of the maps: its nodes in layers by their longest path, joined by
//! lines with no arrowhead, and the text of each link muted beside the box that it enters.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::BorderType;
use unicode_width::UnicodeWidthStr;

use super::MUTED;
use super::boxes::{GAP, outline};
use super::wrap::breaks;
use crate::model::wiki::flowchart::{Direction, Flowchart};

/// The fewest columns of a note that draws its flowcharts.
const LEAST: usize = 60;

/// The most columns of a line of the text of a box, or the columns of its widest word when it is wider.
const WRAP: usize = 20;

/// The sides of a cell that a line joins.
const UP: u8 = 1;
const DOWN: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;

/// What a slot of a layer holds: a box with the lines of its text, at least one, or a lane where a link passes
/// through the layer.
enum Kind {
    Box(Vec<String>),
    Lane,
}

/// A place in a layer: what it holds, its place and its size across the layers, and the count of its links in and out.
struct Slot {
    kind: Kind,
    cross: u16,
    size: u16,
    ins: usize,
    outs: usize,
}

/// A link between the slot `from` of the layer `layer` and the slot `to` of the next layer, with its text. Its port
/// out of `from` and its port into `to`, by their places across the layers; the places along the layers of the cell
/// where it leaves `from` and of the cell where it reaches `to`; and the place of its bend in the gap.
struct Hop {
    layer: usize,
    from: usize,
    to: usize,
    label: Option<String>,
    exit: u16,
    entry: u16,
    leave: u16,
    reach: u16,
    bend: u16,
}

/// The place of a layer along the links, and its size there.
struct Layer {
    start: u16,
    size: u16,
}

/// The text of a link at the column `x` and the row `y`.
struct Label {
    x: u16,
    y: u16,
    text: String,
}

/// The values of a drawing that change with the direction of its flowchart.
struct Axis {
    right: bool,
    /// The cells between two slots of a layer.
    between: u16,
    /// The cells from the side of a box to its first port, and from one port to the next.
    first: u16,
    step: u16,
    /// The cells of a gap before its bends, and after them when no link of the gap has a text.
    lead: u16,
    /// The glyphs of the ports out of a box and into it.
    out: &'static str,
    into: &'static str,
}

/// The rows of `chart` drawn in `width` columns, with the lanes of each layer after its boxes, else before them, or
/// none: below 60 columns, with a cycle, when it is wider than `width`, when two lines run on the same cells, or when
/// the text of a link goes over a line.
pub fn draw(chart: &Flowchart, width: usize) -> Option<Vec<Line<'static>>> {
    if width < LEAST || chart.nodes.is_empty() {
        return None;
    }
    let axis = Axis::of(chart.direction);
    [false, true].into_iter().find_map(|lanes_first| {
        let (mut slots, mut hops) = measure(chart)?;
        let layers = place(&axis, &mut slots, &mut hops, lanes_first);
        let (grid, labels) = route(&axis, &slots, &hops, &layers, width)?;
        Some(lines(&paint(&axis, &slots, &hops, &layers, &grid, &labels)))
    })
}

/// The slots of each layer of `chart`, its boxes and then the lanes of the links that pass through it, and the hops of
/// its links from layer to layer, with the count of the links in and out of each slot. None with a cycle.
fn measure(chart: &Flowchart) -> Option<(Vec<Vec<Slot>>, Vec<Hop>)> {
    let layer = layers(chart)?;
    let mut slots: Vec<Vec<Slot>> = (0..=*layer.iter().max()?).map(|_| Vec::new()).collect();
    let mut place = Vec::new();

    for (node, &layer) in chart.nodes.iter().zip(&layer) {
        place.push((layer, slots[layer].len()));
        let wrap = node
            .text
            .iter()
            .flat_map(|line| line.split(' '))
            .map(UnicodeWidthStr::width)
            .fold(WRAP, usize::max);
        let mut lines: Vec<String> = node
            .text
            .iter()
            .flat_map(|line| {
                breaks(line, wrap, wrap)
                    .into_iter()
                    .map(|range| line[range].to_owned())
            })
            .collect();
        if lines.is_empty() {
            lines.push(String::new());
        }
        slots[layer].push(Slot::new(Kind::Box(lines)));
    }

    let mut hops = Vec::new();
    for edge in &chart.edges {
        let (mut layer, mut from) = place[edge.from];
        let (last, to) = place[edge.to];
        while layer + 1 < last {
            slots[layer + 1].push(Slot::new(Kind::Lane));
            hops.push(Hop::new(layer, from, slots[layer + 1].len() - 1, None));
            layer += 1;
            from = slots[layer].len() - 1;
        }
        hops.push(Hop::new(layer, from, to, edge.label.clone()));
    }
    for hop in &hops {
        slots[hop.layer][hop.from].outs += 1;
        slots[hop.layer + 1][hop.to].ins += 1;
    }
    Some((slots, hops))
}

/// Places the slots of each layer across the layers, the lanes after the boxes, or before them when `lanes_first`;
/// the ports of each hop, in the order of the places of the slots at its other end; and the gap after each layer, with
/// a bend for each hop that bends and the room of the texts. The place and the size of each layer along the links.
fn place(axis: &Axis, slots: &mut [Vec<Slot>], hops: &mut [Hop], lanes_first: bool) -> Vec<Layer> {
    let mut layers: Vec<Layer> = Vec::new();
    for layer in slots.iter_mut() {
        let size = layer
            .iter_mut()
            .filter_map(|slot| {
                let (main, cross) = slot.sizes(axis);
                slot.size = cross;
                main
            })
            .max()
            .unwrap_or(0);
        let mut order: Vec<&mut Slot> = layer.iter_mut().collect();
        order.sort_by_key(|slot| matches!(slot.kind, Kind::Box(_)) == lanes_first);
        let mut cross = 0;
        for slot in order {
            slot.cross = cross;
            cross += slot.size + axis.between;
        }
        layers.push(Layer { start: 0, size });
    }

    let outs = ranks(
        hops,
        |hop| (hop.layer, hop.from),
        |hop| slots[hop.layer + 1][hop.to].cross,
    );
    let ins = ranks(
        hops,
        |hop| (hop.layer + 1, hop.to),
        |hop| slots[hop.layer][hop.from].cross,
    );
    for (hop, (out, into)) in hops.iter_mut().zip(outs.into_iter().zip(ins)) {
        hop.exit = axis.port(&slots[hop.layer][hop.from], out);
        hop.entry = axis.port(&slots[hop.layer + 1][hop.to], into);
    }
    for index in 1..layers.len() {
        layers[index].start = gap(axis, hops, &layers[index - 1], index - 1);
    }
    for hop in hops {
        let layer = &layers[hop.layer];
        hop.leave = layer.start + layer.size - 1;
        hop.reach = layers[hop.layer + 1].start;
    }
    layers
}

/// Places the bends of the hops of the gap after `before`, the layer `index`, and gives the start of the next layer:
/// the lead of the gap, a bend for each hop that bends, and the room of the texts: the columns of the widest text from
/// the left, one row from the top.
fn gap(axis: &Axis, hops: &mut [Hop], before: &Layer, index: usize) -> u16 {
    let gap = before.start + before.size;
    let bends = bends(hops, index);
    let count = bends.len() as u16;
    for (at, hop) in bends.into_iter().enumerate() {
        hops[hop].bend = gap + 1 + at as u16;
    }
    let label = hops
        .iter()
        .filter(|hop| hop.layer == index)
        .filter_map(|hop| hop.label.as_deref())
        .map(|label| axis.labelled(label).width() as u16)
        .max();
    gap + count + axis.lead + label.map_or(0, |width| axis.at(width, 1).0)
}

/// The rank of each hop of `hops` among the hops of its slot `slot`, in the order of `key`, then of the hops.
fn ranks(
    hops: &[Hop],
    slot: impl Fn(&Hop) -> (usize, usize),
    key: impl Fn(&Hop) -> u16,
) -> Vec<usize> {
    let mut order: Vec<usize> = (0..hops.len()).collect();
    order.sort_by_key(|&hop| (slot(&hops[hop]), key(&hops[hop]), hop));
    let mut ranks = vec![0; hops.len()];
    for group in order.chunk_by(|&a, &b| slot(&hops[a]) == slot(&hops[b])) {
        for (rank, &hop) in group.iter().enumerate() {
            ranks[hop] = rank;
        }
    }
    ranks
}

/// The lines of the hops and the lanes on a grid, and the texts of the links, or none when the drawing is wider than
/// `width`, when two lines run on the same cells, or when a text goes over a line that crosses it.
fn route(
    axis: &Axis,
    slots: &[Vec<Slot>],
    hops: &[Hop],
    layers: &[Layer],
    width: usize,
) -> Option<(Grid, Vec<Label>)> {
    let labels: Vec<Label> = hops.iter().filter_map(|hop| axis.label(hop)).collect();
    let last = layers.last()?;
    let cross = slots
        .iter()
        .flatten()
        .map(|slot| slot.cross + slot.size)
        .max()?;
    let (columns, rows) = labels.iter().fold(
        axis.at(last.start + last.size, cross),
        |(columns, rows), label| {
            (
                columns.max(label.x + label.text.width() as u16),
                rows.max(label.y + 1),
            )
        },
    );
    if usize::from(columns) > width {
        return None;
    }

    let mut grid = Grid::new(columns, rows);
    for hop in hops {
        let bend = if hop.exit == hop.entry {
            hop.reach
        } else {
            hop.bend
        };
        grid.path(&[
            axis.at(hop.leave, hop.exit),
            axis.at(bend, hop.exit),
            axis.at(bend, hop.entry),
            axis.at(hop.reach, hop.entry),
        ])?;
    }
    for (layer, slots) in layers.iter().zip(slots) {
        for slot in slots.iter().filter(|slot| matches!(slot.kind, Kind::Lane)) {
            grid.path(&[
                axis.at(layer.start, slot.cross),
                axis.at(layer.start + layer.size - 1, slot.cross),
            ])?;
        }
    }
    let crossed = |label: &Label| {
        (label.x..label.x + label.text.width() as u16)
            .any(|x| grid.get(x, label.y) & (UP | DOWN) != 0)
    };
    if labels.iter().any(crossed) {
        return None;
    }
    Some((grid, labels))
}

/// The drawing of the lines of `grid`, the boxes of `slots` with their texts and ports, and the texts `labels`.
fn paint(
    axis: &Axis,
    slots: &[Vec<Slot>],
    hops: &[Hop],
    layers: &[Layer],
    grid: &Grid,
    labels: &[Label],
) -> Buffer {
    let mut buffer = Buffer::empty(Rect::new(0, 0, grid.columns, grid.rows));
    grid.paint(&mut buffer);
    for (layer, slots) in layers.iter().zip(slots) {
        for slot in slots {
            let Kind::Box(lines) = &slot.kind else {
                continue;
            };
            let (x, y) = axis.at(layer.start, slot.cross);
            let (width, height) = axis.at(layer.size, slot.size);
            outline(
                &mut buffer,
                Rect::new(x, y, width, height),
                BorderType::Rounded,
                Style::new(),
            );
            for (line, row) in lines.iter().zip(y + 1..) {
                buffer.set_string(x + 2, row, line, Style::new());
            }
        }
    }
    for hop in hops {
        if let Kind::Box(_) = slots[hop.layer][hop.from].kind {
            buffer[axis.at(hop.leave, hop.exit)].set_symbol(axis.out);
        }
        if let Kind::Box(_) = slots[hop.layer + 1][hop.to].kind {
            buffer[axis.at(hop.reach, hop.entry)].set_symbol(axis.into);
        }
    }
    for label in labels {
        buffer.set_string(label.x, label.y, &label.text, Style::new().fg(MUTED));
    }
    buffer
}

impl Axis {
    /// The values of the direction `direction`.
    fn of(direction: Direction) -> Self {
        match direction {
            Direction::Right => Self {
                right: true,
                between: 1,
                first: 1,
                step: 1,
                lead: 3,
                out: "├",
                into: "┤",
            },
            Direction::Down => Self {
                right: false,
                between: GAP,
                first: 2,
                step: 2,
                lead: 2,
                out: "┬",
                into: "┴",
            },
        }
    }

    /// The column and the row of the place `main` along the links and `cross` across them; also the place along the
    /// links and across them of a size of `main` columns and `cross` rows.
    fn at(&self, main: u16, cross: u16) -> (u16, u16) {
        if self.right {
            (main, cross)
        } else {
            (cross, main)
        }
    }

    /// The size across the links that a box needs for `ports` ports on a side, none for no port.
    fn room(&self, ports: usize) -> u16 {
        match ports {
            0 => 0,
            ports => 2 * self.first + self.step * (ports as u16 - 1) + 1,
        }
    }

    /// The place across the links of the port `port` of the slot `slot`.
    fn port(&self, slot: &Slot, port: usize) -> u16 {
        match slot.kind {
            Kind::Box(_) => slot.cross + self.first + self.step * port as u16,
            Kind::Lane => slot.cross,
        }
    }

    /// The text `label` of a link as it is drawn, with its spaces around it.
    fn labelled(&self, label: &str) -> String {
        if self.right {
            format!(" {label} ")
        } else {
            format!(" {label}")
        }
    }

    /// The text of the link of `hop` when it has one: from the left, on the line of the hop just before the box that it
    /// enters; from the top, on the row two rows above that box, after the line of the hop.
    fn label(&self, hop: &Hop) -> Option<Label> {
        let text = self.labelled(hop.label.as_deref()?);
        let (x, y) = if self.right {
            (hop.reach - 1 - text.width() as u16, hop.entry)
        } else {
            (hop.entry + 1, hop.reach - 2)
        };
        Some(Label { x, y, text })
    }
}

impl Slot {
    /// A slot that holds `kind`, with no place and no link yet.
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            cross: 0,
            size: 0,
            ins: 0,
            outs: 0,
        }
    }

    /// The size of the slot along the links and across them: a box holds its lines with a border and a space on each
    /// side, and the room of its ports; a lane takes one cell across, and no size of its own along the links.
    fn sizes(&self, axis: &Axis) -> (Option<u16>, u16) {
        match &self.kind {
            Kind::Box(lines) => {
                let width = lines
                    .iter()
                    .map(|line| line.width() as u16)
                    .max()
                    .unwrap_or(0);
                let (main, cross) = axis.at(width + 4, lines.len() as u16 + 2);
                (Some(main), cross.max(axis.room(self.ins.max(self.outs))))
            }
            Kind::Lane => (None, 1),
        }
    }
}

impl Hop {
    /// A hop with the text `label`, with no port, no place and no bend yet.
    fn new(layer: usize, from: usize, to: usize, label: Option<String>) -> Self {
        Self {
            layer,
            from,
            to,
            label,
            exit: 0,
            entry: 0,
            leave: 0,
            reach: 0,
            bend: 0,
        }
    }
}

/// The hops of `hops` after the layer `layer` that bend, in the order of their bends: the hops that go down, the
/// lowest port out first, then the hops that go up, the highest port out first, so that few lines cross. A hop that
/// leaves on the row where another hop enters bends before it, so that their lines do not run on the same cells.
fn bends(hops: &[Hop], layer: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..hops.len())
        .filter(|&hop| hops[hop].layer == layer && hops[hop].exit != hops[hop].entry)
        .collect();
    order.sort_by_key(|&hop| match hops[hop].entry > hops[hop].exit {
        true => (0, u16::MAX - hops[hop].exit),
        false => (1, hops[hop].exit),
    });
    for _ in 0..order.len() * order.len() {
        let late = (0..order.len())
            .flat_map(|first| (first + 1..order.len()).map(move |then| (first, then)))
            .find(|&(first, then)| hops[order[first]].entry == hops[order[then]].exit);
        let Some((first, then)) = late else { break };
        let hop = order.remove(then);
        order.insert(first, hop);
    }
    order
}

/// The layer of each node of `chart`: 0 for a node with no link in, else one more than the layer of the node before it
/// on its longest path. None when the links make a cycle.
fn layers(chart: &Flowchart) -> Option<Vec<usize>> {
    let mut before = vec![0; chart.nodes.len()];
    for edge in &chart.edges {
        before[edge.to] += 1;
    }
    let mut layer = vec![0; chart.nodes.len()];
    let mut ready: Vec<usize> = (0..before.len())
        .filter(|&node| before[node] == 0)
        .collect();
    let mut done = 0;

    while let Some(node) = ready.pop() {
        done += 1;
        for edge in chart.edges.iter().filter(|edge| edge.from == node) {
            layer[edge.to] = layer[edge.to].max(layer[node] + 1);
            before[edge.to] -= 1;
            if before[edge.to] == 0 {
                ready.push(edge.to);
            }
        }
    }
    (done == before.len()).then_some(layer)
}

/// The sides of each cell that the lines join.
struct Grid {
    columns: u16,
    rows: u16,
    sides: Vec<u8>,
}

impl Grid {
    fn new(columns: u16, rows: u16) -> Self {
        Self {
            columns,
            rows,
            sides: vec![0; usize::from(columns) * usize::from(rows)],
        }
    }

    /// The sides of the cell at `x` and `y` that the lines join, 0 out of the grid.
    fn get(&self, x: u16, y: u16) -> u8 {
        if x >= self.columns {
            return 0;
        }
        let at = usize::from(y) * usize::from(self.columns) + usize::from(x);
        self.sides.get(at).copied().unwrap_or(0)
    }

    /// Joins each cell of the straight lines between the points `points`, in order, to the cells next to it, or none
    /// when a line runs on a side of a cell that another line already joins.
    fn path(&mut self, points: &[(u16, u16)]) -> Option<()> {
        for pair in points.windows(2) {
            let [(mut x, mut y), (to_x, to_y)] = *pair else {
                continue;
            };
            while (x, y) != (to_x, to_y) {
                let (next, side, back) = if x < to_x {
                    ((x + 1, y), RIGHT, LEFT)
                } else if x > to_x {
                    ((x - 1, y), LEFT, RIGHT)
                } else if y < to_y {
                    ((x, y + 1), DOWN, UP)
                } else {
                    ((x, y - 1), UP, DOWN)
                };
                self.join(x, y, side)?;
                self.join(next.0, next.1, back)?;
                (x, y) = next;
            }
        }
        Some(())
    }

    /// Joins the cell at `x` and `y` on the side `side`, or none when a line already joins it there.
    fn join(&mut self, x: u16, y: u16, side: u8) -> Option<()> {
        let at = usize::from(y) * usize::from(self.columns) + usize::from(x);
        let joined = self.sides[at] & side == 0;
        self.sides[at] |= side;
        joined.then_some(())
    }

    /// Writes the glyph of each cell that a line joins in `buffer`.
    fn paint(&self, buffer: &mut Buffer) {
        for (at, &sides) in self.sides.iter().enumerate() {
            let glyph = match sides {
                0 => continue,
                UP | DOWN | 3 => "│",
                LEFT | RIGHT | 12 => "─",
                10 => "╭",
                6 => "╮",
                9 => "╰",
                5 => "╯",
                11 => "├",
                7 => "┤",
                14 => "┬",
                13 => "┴",
                _ => "┼",
            };
            let columns = usize::from(self.columns);
            buffer[((at % columns) as u16, (at / columns) as u16)].set_symbol(glyph);
        }
    }
}

/// The rows of `buffer` as lines: a muted cell keeps its color, the cells that a wide character before them hides
/// drop, and the spaces at the end of a row drop.
fn lines(buffer: &Buffer) -> Vec<Line<'static>> {
    let area = buffer.area;

    (0..area.height)
        .map(|y| {
            let mut spans: Vec<(String, Style)> = Vec::new();
            let mut hidden = 0;
            for x in 0..area.width {
                let cell = &buffer[(x, y)];
                if hidden > 0 {
                    hidden -= 1;
                    continue;
                }
                hidden = cell.symbol().width().saturating_sub(1);
                let style = if cell.fg == MUTED {
                    Style::new().fg(MUTED)
                } else {
                    Style::new()
                };
                match spans.last_mut() {
                    Some((text, last)) if *last == style => text.push_str(cell.symbol()),
                    _ => spans.push((cell.symbol().to_owned(), style)),
                }
            }
            if let Some((text, _)) = spans.last_mut() {
                text.truncate(text.trim_end().len());
            }
            Line::from(
                spans
                    .into_iter()
                    .map(|(text, style)| Span::styled(text, style))
                    .collect::<Vec<_>>(),
            )
        })
        .collect()
}
