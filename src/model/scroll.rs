//! The rows that show of a view that scrolls: the agent view, or the log of a call, and the scroll after `↑` or `↓`.

use super::map::Move;

/// The rows that show of a view that scrolls: the agent view, or the log of a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scroll {
    /// From this row, which stops when the last row shows.
    Row(usize),
    /// The last rows, whatever their number.
    Last,
}

impl Scroll {
    /// The scroll after `↑` or `↓` from `first`, the first row that shows, from the top to `overflow`, the rows that do
    /// not fit. When the last row shows, it follows the end.
    pub fn moved(to: Move, first: usize, overflow: usize) -> Scroll {
        let row = to.scroll(first, overflow);

        if overflow > 0 && row == overflow {
            Scroll::Last
        } else {
            Scroll::Row(row)
        }
    }
}
