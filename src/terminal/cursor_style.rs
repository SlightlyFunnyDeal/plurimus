//! The shape a terminal draws its caret with.
//!
//! No ratatui `Backend` method sets a *shape*, so where the presenter places
//! the cursor through any backend, the shape is served by each terminal
//! backend itself.

use bevy_ecs::prelude::Resource;

/// Shape a terminal draws its cursor with.
///
/// Best-effort: a backend with no way to set the shape ignores this, and
/// every terminal is free to. [`Default`](Self::Default) asks for whatever
/// the user configured, which is the polite choice for anything that is not
/// specifically a text caret.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum TerminalCursorStyle {
    /// The shape the user configured the terminal with.
    #[default]
    Default,
    /// A blinking filled cell.
    BlinkingBlock,
    /// A steady filled cell.
    SteadyBlock,
    /// A blinking line under the cell.
    BlinkingUnderline,
    /// A steady line under the cell.
    SteadyUnderline,
    /// A blinking bar between cells.
    BlinkingBar,
    /// A steady bar between cells.
    SteadyBar,
}
