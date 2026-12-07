//! A file picker: one path field over a filtered listing of the directory it
//! names, drawn like any other widget.
//!
//! [`file_picker`] spawns one; [`Parts`] names the prompt, field, list and
//! placeholder it adds as children. What it lists comes from a [`Source`],
//! the disk by default, and [`Keys`] binds what a key does to it.

use bevy_app::{App, PreUpdate, Update};
use bevy_ecs::prelude::{IntoScheduleConfigs, any_with_component};
use bevy_input_focus::InputFocusSystems;

use crate::ui::UiSystems;
use crate::widgets::WidgetSystems;

mod field;
mod keys;
mod layout;
mod listing;
mod matching;
mod parts;
mod path;
mod picker;
mod source;
mod style;

pub use keys::{Action, Command, Keys};
pub use parts::{Field, List, Parts, Placeholder, Prompt};
pub use picker::{Decorator, FilePicker, Floor, Look, MatchStyle, RowDecoration, file_picker};
pub use source::{DirectorySource, Source, SourceEntry};

/// Registers the picker's systems and observers;
/// [`WidgetsPlugin`](crate::widgets::WidgetsPlugin) calls it.
pub(crate) fn install(app: &mut App) {
    app.add_systems(
        PreUpdate,
        (
            (
                parts::spawn_parts,
                parts::mirror_list_look,
                parts::mirror_field_keys,
                parts::redirect_focus,
            )
                .chain()
                .before(UiSystems::Areas)
                .before(InputFocusSystems::Dispatch)
                .run_if(any_with_component::<FilePicker>),
            // After a key edited the field, before the list's row passes and
            // the stylists, so a keystroke lands this frame.
            (listing::relist, listing::rebuild_rows, parts::place_parts)
                .chain()
                .after(InputFocusSystems::Dispatch)
                .after(UiSystems::Areas)
                .before(WidgetSystems::Layout)
                .run_if(any_with_component::<FilePicker>),
        ),
    );
    app.add_systems(
        Update,
        (style::style_prompts, style::word_placeholders)
            .in_set(WidgetSystems::Style)
            .run_if(any_with_component::<FilePicker>),
    );
    app.add_observer(keys::apply_command);
    app.add_observer(keys::handle_key);
    app.add_observer(keys::handle_click);
}
