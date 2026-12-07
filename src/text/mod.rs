//! Editing and drawing text in cells.
//!
//! [`TextInput`] is the single-line engine - a value, a cursor resting on
//! grapheme-cluster boundaries and the selection's other end - shared by
//! every host of a field: the cell [`TextField`] here and the upstream
//! `TextInput` node in [`ui::node`](crate::ui::node). [`TextRow`] draws it in
//! one row, and [`TextOverflow`] is the one rule every cell widget cuts text
//! by. [`TextEditor`] is the multi-line box, its text in a ratatui-textarea
//! engine, stepping by the same clusters and typing by the same
//! [`unbound_text`] rule.

mod edit;
mod editor;
mod editor_keys;
mod field;
mod grapheme;
mod keys;
mod overflow;
mod pointer;
mod row;
mod state;
mod word;

pub use editor::{TextChanged, TextEditor, text_editor};
pub use editor_keys::{TextEditorAction, TextEditorKeys};
pub use field::{Submit, TextField, TextMask, TextPlaceholder, text_field};
pub use grapheme::{cluster_len_after, cluster_len_before};
pub use keys::{TextInputAction, TextInputKeys, unbound_text};
pub use overflow::TextOverflow;
pub use row::{DrawnRow, TextRow};
pub use state::TextInput;

use bevy_app::{App, PreUpdate, Update};
use bevy_ecs::prelude::IntoScheduleConfigs;

use crate::ui::UiSystems;
use crate::widgets::WidgetSystems;

/// Registers the text widgets' systems and observers;
/// [`WidgetsPlugin`](crate::widgets::WidgetsPlugin) calls it.
pub(crate) fn install(app: &mut App) {
    app.add_systems(
        PreUpdate,
        editor::install_editor_views.before(UiSystems::Areas),
    );
    app.add_systems(
        Update,
        field::style_text_inputs.in_set(WidgetSystems::Style),
    );
    app.add_observer(field::text_input_key);
    app.add_observer(field::text_input_paste);
    app.add_observer(field::text_input_blur);
    app.add_observer(pointer::text_input_press);
    app.add_observer(pointer::text_input_drag);
    app.add_observer(field::release_text_input_caret);
    app.add_observer(editor::text_editor_key);
    app.add_observer(editor::text_editor_paste);
    app.add_observer(editor::text_editor_scrolled);
}
