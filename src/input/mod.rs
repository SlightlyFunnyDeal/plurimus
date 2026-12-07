//! Input from the terminal, as bevy's own messages.
//!
//! A backend reports keys, the pointer and focus through [`TerminalInput`],
//! which writes bevy's own messages for the virtual primary window, and
//! [`PasteMessage`] as itself; [`InputCapabilities`] records which of it the
//! terminal can actually manage, and [`HeldModifiers`] and
//! [`PointerModifiers`] read back the modifiers bevy's messages carry no field
//! for. What no terminal reports at all - a key release below the kitty
//! tier, anything while unfocused - is synthesized against the real clock.
//! [`TermPlugin`] installs this and the [`terminal`](crate::terminal)
//! contract beside it.

mod keyboard;
mod keymap;
mod sink;
mod synthesis;

pub use bevy_input::ButtonInput;
pub use bevy_input::mouse::MouseButton;
pub use keyboard::{HeldModifiers, KeyModifiers, held_modifiers};
pub use keymap::physical_code;
pub use sink::{InputSystems, PointerModifiers, TerminalInput, VirtualWindow};
pub use synthesis::ReleaseTimeout;

pub(crate) use sink::{PendingInput, WrittenModifiers};
pub(crate) use synthesis::{
    HeldKeys, expire_held_keys, record_held_keys, release_buttons_on_focus_loss,
    release_keys_on_focus_loss, releases_are_synthesized,
};

use bevy_app::{App, First, Last, Plugin, PreStartup, PreUpdate};
use bevy_ecs::message::Message;
use bevy_ecs::prelude::{IntoScheduleConfigs, Resource};
use bevy_input::InputPlugin;
use bevy_window::{CursorMoved, WindowEvent, WindowFocused, WindowResized};

/// Text pasted into the terminal (bracketed paste).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct PasteMessage(pub String);

/// What the active terminal backend can report.
///
/// Every capability defaults to present, so no synthesis runs without a
/// backend saying otherwise. Backends overwrite this after detection, and
/// should build their value from [`InputCapabilities::none`] rather than
/// [`Default`]: seeding from the permissive default claims any capability
/// added later without ever probing for it. A backend that can only learn a
/// capability from what the terminal sends raises it later, so an app
/// reading this at startup may see a capability absent that arrives with the
/// first event proving it.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct InputCapabilities {
    /// Real key-release events arrive (kitty keyboard protocol).
    pub key_release: bool,
    /// Modifier keys arrive as key events of their own (kitty keyboard
    /// protocol). When unset, [`TerminalInput`] synthesizes their presses
    /// and releases from the [`KeyModifiers`] bits each event carries.
    pub modifier_keys: bool,
}

impl InputCapabilities {
    /// Every capability absent: the seed a backend refines with what it
    /// detected.
    ///
    /// [`Default`] is the opposite - every capability present - which is
    /// what an app with no backend attached needs. Seeding detection from
    /// this instead means a capability added later reads as absent until a
    /// backend probes for it, rather than being claimed unasked.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            key_release: false,
            modifier_keys: false,
        }
    }

    /// Sets whether real key-release events arrive.
    #[must_use]
    pub const fn with_key_release(mut self, reported: bool) -> Self {
        self.key_release = reported;
        self
    }

    /// Sets whether modifier keys arrive as their own key events.
    #[must_use]
    pub const fn with_modifier_keys(mut self, reported: bool) -> Self {
        self.modifier_keys = reported;
        self
    }
}

impl Default for InputCapabilities {
    fn default() -> Self {
        Self {
            key_release: true,
            modifier_keys: true,
        }
    }
}

/// Registers the terminal messages, `bevy_input`'s polled state, the
/// [`VirtualWindow`] every message names where the app opened none, and the
/// `PreUpdate` phases backends and consumers order against.
///
/// Requires [`crate::render::CorePlugin`] to be added first: applying a
/// resize writes the render pipeline's `TerminalSize`.
#[derive(Debug)]
pub struct TermPlugin;

impl Plugin for TermPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<bevy_time::TimePlugin>() {
            app.add_plugins(bevy_time::TimePlugin);
        }
        if !app.is_plugin_added::<InputPlugin>() {
            app.add_plugins(InputPlugin);
        }
        app.init_resource::<InputCapabilities>();
        app.init_resource::<ReleaseTimeout>();
        app.init_resource::<HeldKeys>();
        app.init_resource::<PointerModifiers>();
        app.init_resource::<PendingInput>();
        app.init_resource::<WrittenModifiers>();
        app.add_message::<PasteMessage>();
        app.add_message::<WindowEvent>();
        app.add_message::<WindowFocused>();
        app.add_message::<WindowResized>();
        app.add_message::<CursorMoved>();
        app.add_systems(PreStartup, sink::spawn_virtual_window);
        crate::terminal::install(app);
        add_schedule(app);
    }
}

fn add_schedule(app: &mut App) {
    app.configure_sets(
        First,
        (InputSystems::Pump, InputSystems::Synthesize)
            .chain()
            .after(bevy_time::TimeSystems)
            .after(bevy_ecs::message::MessageUpdateSystems),
    );
    app.add_systems(
        First,
        (
            // Recording this frame's presses first, so a focus lost in
            // the same frame releases them too.
            (
                record_held_keys,
                expire_held_keys.run_if(releases_are_synthesized),
                release_keys_on_focus_loss,
            )
                .chain()
                .in_set(InputSystems::Synthesize),
        ),
    );
    app.add_systems(
        PreUpdate,
        (
            // After bevy applies the frame's presses, so one pumped with the
            // focus loss is released too, and inside its set, so focus
            // dispatch reads the settled state.
            release_buttons_on_focus_loss
                .in_set(bevy_input::InputSystems)
                .after(bevy_input::mouse::mouse_button_input_system),
        ),
    );
    // At the frame's end, so what a press held back lands for the whole
    // of the next frame, before anything reads the stream.
    app.add_systems(Last, sink::flush_pending);
}
