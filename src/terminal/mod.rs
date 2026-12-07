//! The terminal itself: its size and cell shape, its caret, and what an app
//! asks of it.
//!
//! [`TerminalSize`] and [`CellSize`] are what every camera and buffer
//! resolves against; [`TerminalResized`] is a backend reporting a new size.
//! [`TerminalCursor`] places the terminal's own caret and
//! [`TerminalCursorStyle`] shapes it. [`TerminalRequest`] is the one-shot
//! side effects an app asks of whichever backend is installed, with
//! [`LastCopied`] the state derived from it and [`Clipboard`] the system
//! parameter over both.

mod clipboard;
mod cursor;
mod cursor_style;
mod request;
mod resize;
mod size;

pub use clipboard::Clipboard;
pub use cursor::TerminalCursor;
pub use cursor_style::TerminalCursorStyle;
pub use request::{ClipboardTarget, LastCopied, RequestSystems, TerminalRequest};
pub use resize::TerminalResized;
pub use size::{CellSize, TerminalSize};

use bevy_app::{App, Last, PreUpdate};
use bevy_ecs::prelude::IntoScheduleConfigs;

use crate::render::CameraSystems;

/// Registers the terminal's state, its messages, resizing and the clipboard
/// echo; [`TermPlugin`](crate::input::TermPlugin) calls it.
pub(crate) fn install(app: &mut App) {
    app.init_resource::<TerminalCursorStyle>();
    app.init_resource::<LastCopied>();
    app.add_message::<TerminalRequest>();
    app.add_message::<TerminalResized>();
    // Into the cameras' own set, so a resize reported this frame reaches the
    // cameras that resolve against it in the same frame.
    app.add_systems(
        PreUpdate,
        (resize::apply_terminal_resize, resize::size_virtual_window)
            .chain()
            .in_set(CameraSystems::SyncSize),
    );
    app.add_systems(
        Last,
        request::echo_clipboard_writes.in_set(RequestSystems::Echo),
    );
}
