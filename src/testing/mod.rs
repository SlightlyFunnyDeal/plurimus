//! Test support, behind the `test-util` feature: input injection through the
//! same sink a backend reports to, the clipboard copies an app asked for, and
//! snapshots of the composed frame, so a test drives a whole app headlessly.
//!
//! Enable it for tests only, as a dev-dependency feature:
//!
//! ```toml
//! [dev-dependencies]
//! plurimus = { version = "1", features = ["test-util"] }
//! ```

mod frame;
mod input;
mod request;
mod widget;

pub use frame::{
    composed_buffer, composed_frame, composed_styled_frame, frame_to_string, frame_to_styled_string,
};
pub use input::{
    character, click, click_button, move_to, press_at, press_button_at, press_key, press_key_with,
    release_at, release_button_at, repeat_key, scroll_at, scroll_sideways, send_focus, send_paste,
    send_press_at, set_focus, write_focus, write_key, write_move_to, write_paste, write_press_at,
    write_press_at_with, write_release_at, write_repeat, write_scroll_at,
};
pub use request::clipboard_writes;
pub use widget::widget_content;
