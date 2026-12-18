//! Keyboard focus model of the chooser window.
//!
//! Two groups take the focus: the application tiles and the window elements
//! of the bottom bar (menu, location entry, close button).
//! - Left / Right cycle (wrapping) inside the current group.
//! - Up / Down move between rows of tiles, and from the top/bottom row of
//!   tiles to the window elements and back.
//! - Tab / Shift+Tab go through every element: tiles…, menu, entry, close.

/// The element that has the keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Tile(usize),
    Menu,
    Entry,
    Close,
}

/// The window elements, in visual (and Tab) order.
const BAR: [Focus; 3] = [Focus::Menu, Focus::Entry, Focus::Close];

/// A navigation key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Left,
    Right,
    Up,
    Down,
    /// Tab
    Next,
    /// Shift+Tab
    Previous,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusState {
    pub focus: Focus,
    /// Tile to come back to from the window elements.
    last_tile: usize,
    /// Window element to come back to from the tiles.
    last_bar: Focus,
}

impl Default for FocusState {
    fn default() -> Self {
        Self {
            focus: Focus::Tile(0),
            last_tile: 0,
            last_bar: Focus::Menu,
        }
    }
}

impl FocusState {
    /// The tiles start out focused, or the window elements if there is none.
    pub fn new(tiles: usize) -> Self {
        let mut state = Self::default();
        if tiles == 0 {
            state.focus = Focus::Menu;
        }
        state
    }

    /// The tile that has, or last had, the focus (0 without tiles).
    pub fn last_tile(&self, tiles: usize) -> usize {
        self.last_tile.min(tiles.saturating_sub(1))
    }

    /// Focus an element directly (e.g. after a mouse click).
    pub fn set(&mut self, focus: Focus) {
        self.focus = focus;
        self.remember();
    }

    fn remember(&mut self) {
        match self.focus {
            Focus::Tile(index) => self.last_tile = index,
            bar => self.last_bar = bar,
        }
    }

    /// Move the focus for one key press; `tiles` is the number of tiles and
    /// `columns` the number of tiles per row.
    pub fn apply(&mut self, nav: Nav, tiles: usize, columns: usize) {
        self.focus = self.target(nav, tiles, columns.max(1));
        self.remember();
    }

    fn target(&self, nav: Nav, n: usize, columns: usize) -> Focus {
        // The focused tile may be gone after a reload.
        let focus = match self.focus {
            Focus::Tile(_) if n == 0 => Focus::Menu,
            Focus::Tile(i) => Focus::Tile(i.min(n - 1)),
            other => other,
        };
        let back_to_tiles = || {
            if n == 0 {
                focus
            } else {
                Focus::Tile(self.last_tile.min(n - 1))
            }
        };

        match (nav, focus) {
            (Nav::Next | Nav::Previous, _) => {
                // Tiles 0..n, then the bar elements.
                let total = n + BAR.len();
                let position = match focus {
                    Focus::Tile(i) => i,
                    bar => n + bar_index(bar),
                };
                let next = if nav == Nav::Next {
                    (position + 1) % total
                } else {
                    (position + total - 1) % total
                };
                if next < n {
                    Focus::Tile(next)
                } else {
                    BAR[next - n]
                }
            }
            (Nav::Left, Focus::Tile(i)) => Focus::Tile((i + n - 1) % n),
            (Nav::Right, Focus::Tile(i)) => Focus::Tile((i + 1) % n),
            (Nav::Up, Focus::Tile(i)) => {
                if i >= columns {
                    Focus::Tile(i - columns)
                } else {
                    self.last_bar
                }
            }
            (Nav::Down, Focus::Tile(i)) => {
                let rows = n.div_ceil(columns);
                if i / columns + 1 < rows {
                    Focus::Tile((i + columns).min(n - 1))
                } else {
                    self.last_bar
                }
            }
            (Nav::Left, bar) => BAR[(bar_index(bar) + BAR.len() - 1) % BAR.len()],
            (Nav::Right, bar) => BAR[(bar_index(bar) + 1) % BAR.len()],
            (Nav::Up | Nav::Down, _) => back_to_tiles(),
        }
    }
}

fn bar_index(focus: Focus) -> usize {
    BAR.iter().position(|f| *f == focus).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(state: &mut FocusState, keys: &[Nav], n: usize, columns: usize) -> Vec<Focus> {
        keys.iter()
            .map(|nav| {
                state.apply(*nav, n, columns);
                state.focus
            })
            .collect()
    }

    #[test]
    fn left_right_cycle_tiles() {
        let mut s = FocusState::new(3);
        assert_eq!(
            run(&mut s, &[Nav::Right, Nav::Right, Nav::Right], 3, 3),
            [Focus::Tile(1), Focus::Tile(2), Focus::Tile(0)]
        );
        assert_eq!(run(&mut s, &[Nav::Left], 3, 3), [Focus::Tile(2)]);
    }

    #[test]
    fn up_down_switch_groups() {
        let mut s = FocusState::new(2);
        s.set(Focus::Tile(1));
        assert_eq!(run(&mut s, &[Nav::Down], 2, 2), [Focus::Menu]);
        assert_eq!(s.last_tile(2), 1);
        assert_eq!(s.last_tile(1), 0);
        // Back to the tile that had the focus.
        assert_eq!(run(&mut s, &[Nav::Up], 2, 2), [Focus::Tile(1)]);
        assert_eq!(run(&mut s, &[Nav::Up], 2, 2), [Focus::Menu]);
        assert_eq!(run(&mut s, &[Nav::Down], 2, 2), [Focus::Tile(1)]);
    }

    #[test]
    fn left_right_cycle_window_elements() {
        let mut s = FocusState::new(2);
        s.set(Focus::Menu);
        assert_eq!(
            run(&mut s, &[Nav::Right, Nav::Right, Nav::Right], 2, 2),
            [Focus::Entry, Focus::Close, Focus::Menu]
        );
        assert_eq!(run(&mut s, &[Nav::Left], 2, 2), [Focus::Close]);
        // The tiles remember the last window element.
        assert_eq!(
            run(&mut s, &[Nav::Up, Nav::Down], 2, 2),
            [Focus::Tile(0), Focus::Close]
        );
    }

    #[test]
    fn tab_goes_through_everything() {
        let mut s = FocusState::new(2);
        assert_eq!(
            run(&mut s, &[Nav::Next; 5], 2, 2),
            [
                Focus::Tile(1),
                Focus::Menu,
                Focus::Entry,
                Focus::Close,
                Focus::Tile(0)
            ]
        );
        assert_eq!(
            run(&mut s, &[Nav::Previous; 5], 2, 2),
            [
                Focus::Close,
                Focus::Entry,
                Focus::Menu,
                Focus::Tile(1),
                Focus::Tile(0)
            ]
        );
    }

    #[test]
    fn several_rows() {
        // 7 tiles, 3 per row: rows [0 1 2] [3 4 5] [6]
        let mut s = FocusState::new(7);
        s.set(Focus::Tile(4));
        assert_eq!(
            run(&mut s, &[Nav::Down, Nav::Down], 7, 3),
            [Focus::Tile(6), Focus::Menu]
        );
        s.set(Focus::Tile(5));
        assert_eq!(run(&mut s, &[Nav::Down], 7, 3), [Focus::Tile(6)]);
        assert_eq!(
            run(&mut s, &[Nav::Up, Nav::Up, Nav::Up], 7, 3),
            [Focus::Tile(3), Focus::Tile(0), Focus::Menu]
        );
    }

    #[test]
    fn no_tiles() {
        let mut s = FocusState::new(0);
        assert_eq!(s.focus, Focus::Menu);
        assert_eq!(
            run(
                &mut s,
                &[Nav::Up, Nav::Down, Nav::Next, Nav::Previous],
                0,
                1
            ),
            [Focus::Menu, Focus::Menu, Focus::Entry, Focus::Menu]
        );
    }

    #[test]
    fn focus_clamped_after_reload() {
        let mut s = FocusState::new(5);
        s.set(Focus::Tile(4));
        assert_eq!(run(&mut s, &[Nav::Right], 2, 2), [Focus::Tile(0)]);
    }
}
