//! Keyboard focus, on bevy's input-focus stack.
//!
//! `bevy_input_focus` dispatches a frame's `KeyboardInput`, and the
//! terminal's paste, to the focused entity, after this frame's areas and key
//! state have settled. Arrow keys move focus across widget areas, and the
//! focused widget's [`WidgetCursor`] is where the terminal's own caret sits.

pub(crate) mod cursor;
pub(crate) mod nav;

pub use cursor::WidgetCursor;

use crate::input::PasteMessage;
use bevy_app::{App, PreUpdate};
use bevy_ecs::prelude::IntoScheduleConfigs;
use bevy_input_focus::tab_navigation::TabNavigationPlugin;
use bevy_input_focus::{
    InputDispatchPlugin, InputFocusPlugin, InputFocusSystems, dispatch_focused_input,
};
use bevy_picking::PickingSystems;

use crate::ui::UiSystems;

pub(crate) fn install(app: &mut App) {
    if !app.is_plugin_added::<InputFocusPlugin>() {
        app.add_plugins((InputFocusPlugin, InputDispatchPlugin, TabNavigationPlugin));
    }
    nav::install(app);
    // On the set rather than the systems, so a dispatch an app adds
    // inherits the edges; upstream orders only the three it registers.
    app.configure_sets(
        PreUpdate,
        InputFocusSystems::Dispatch
            .after(bevy_input::InputSystems)
            .after(UiSystems::Areas)
            .before(PickingSystems::Hover),
    );
    app.add_systems(
        PreUpdate,
        dispatch_focused_input::<PasteMessage>.in_set(InputFocusSystems::Dispatch),
    );
}
