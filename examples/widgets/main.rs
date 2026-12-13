//! Every stock plurimus widget, split-screen: themed widgets placed by
//! fixed cell rects on the left, the same widget logic driven by `bevy_ui`
//! layout on the right. Tab/Shift-Tab and arrows move focus (the pane
//! holding focus highlights its border), Enter/Space activates, arrows
//! adjust the focused slider and walk open menus, the mouse
//! hovers/clicks/drags, the menu resets the demo, disables every widget or
//! opens a modal dialog, `t` with nothing focused raises a toast, Esc
//! unfocuses and then closes the newest toast, `q` with nothing focused or
//! ctrl-c quits.
//!
//! Laid out for a terminal of roughly 80x30 or larger.

mod bevy_ui_side;
mod dialog;
mod themed;
mod toasts;

#[cfg(test)]
mod tests;

use std::time::Duration;

use bevy_app::{App, AppExit, PreUpdate, ScheduleRunnerPlugin, Startup, Update};
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut};
use bevy_ecs::prelude::{
    Commands, Component, Entity, Has, IntoScheduleConfigs, MessageReader, MessageWriter, On, Or,
    Query, Res, ResMut, Resource, With, Without,
};
use bevy_ecs::system::SystemParam;
use bevy_window::Window;
use plurimus::TerminalPlugins;
use plurimus::backend::crossterm::CrosstermPlugin;
use plurimus::bevy_camera::Camera;
use plurimus::bevy_input::ButtonState;
use plurimus::bevy_input::keyboard::{Key, KeyboardInput};
use plurimus::bevy_input_focus::{FocusedInput, InputFocus};
use plurimus::bevy_ui_widgets::{Slider as NodeSlider, TextInput as NodeTextInput};
use plurimus::input::HeldModifiers;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::render::{CameraSystems, ResolvedViewport, TerminalCamera};
use plurimus::terminal::TerminalSize;
use plurimus::text::{TextEditor, TextField};
use plurimus::ui::Activate;
use plurimus::ui::InteractionDisabled;
use plurimus::widget::{UiArea, UiWidget};
use plurimus::widgets::{Button, Checkbox, ListBox, MenuButton, RadioButton, Slider};

const STATUS_ROWS: u16 = 2;

/// Demo content both sides present, so the two placement paths can be
/// compared on identical widgets.
const SLIDER_START: f32 = 50.0;
const SLIDER_KEY_STEP: f32 = 5.0;
const RADIO_LABELS: [&str; 3] = ["snap", "crackle", "pop"];
const CHECKBOX_LABEL: &str = "enable tachyons";
const FIELD_TEXT: &str = "edit me";

/// Marks the camera hosting the fixed-rect themed widgets.
#[derive(Component)]
struct ThemedCamera;

/// Marks the camera hosting the `bevy_ui` node tree.
#[derive(Component)]
struct BevyUiCamera;

#[derive(Component)]
struct StatusLine;

/// What one side's widgets have most recently reported.
struct SideState {
    presses: u32,
    slider: f32,
    radio: String,
    choice: String,
}

impl Default for SideState {
    fn default() -> Self {
        Self {
            presses: 0,
            slider: SLIDER_START,
            radio: String::new(),
            choice: String::new(),
        }
    }
}

#[derive(Resource, Default)]
struct DemoState {
    themed: SideState,
    bevy_ui: SideState,
}

fn main() -> AppExit {
    let mut app = App::new();
    app.add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_millis(16)));
    add_demo(&mut app);
    app.add_plugins(CrosstermPlugin::default());
    app.run()
}

// Owns every plugin but the backend, so a headless test and the terminal
// binary cannot disagree about what the demo is made of.
fn add_demo(app: &mut App) {
    app.add_plugins(TerminalPlugins);
    app.init_resource::<DemoState>();
    app.add_systems(Startup, (spawn_cameras, spawn_status));
    app.add_systems(
        PreUpdate,
        resize_cameras.before(CameraSystems::ResolveViewports),
    );
    app.add_systems(Update, (anchor_status, update_status, quit_on_key));
    app.add_observer(unfocus_on_escape);
    themed::add_themed_side(app);
    bevy_ui_side::add_bevy_ui_side(app);
    toasts::add_toasts(app);
    dialog::add_dialog(app);
}

fn spawn_cameras(mut commands: Commands) {
    commands.spawn((TerminalCamera::Fixed(Rect::ZERO), ThemedCamera));
    commands.spawn((
        TerminalCamera::Fixed(Rect::ZERO),
        Camera {
            order: 1,
            ..Camera::default()
        },
        BevyUiCamera,
    ));
}

fn spawn_status(mut commands: Commands) {
    commands.spawn((
        UiWidget::new(Paragraph::new("")),
        UiArea::Fixed(Rect::ZERO),
        StatusLine,
    ));
}

// The bevy_ui side takes the odd column, so the halves always cover the
// terminal exactly.
fn resize_cameras(
    size: Res<TerminalSize>,
    mut cameras: Query<(&mut TerminalCamera, Has<BevyUiCamera>)>,
) {
    let split = size.cols / 2;
    for (mut camera, is_bevy_ui) in &mut cameras {
        let placement = TerminalCamera::Fixed(if is_bevy_ui {
            Rect::new(split, 0, size.cols.saturating_sub(split), size.rows)
        } else {
            Rect::new(0, 0, split, size.rows)
        });
        camera.set_if_neq(placement);
    }
}

// The status block spans both halves, so it follows the terminal here
// rather than through the themed side's own stretch rules.
fn anchor_status(
    cameras: Query<&ResolvedViewport, With<ThemedCamera>>,
    mut status: Query<&mut UiArea, With<StatusLine>>,
) {
    let Ok(viewport) = cameras.single().map(|resolved| resolved.0) else {
        return;
    };
    for mut area in &mut status {
        area.set_if_neq(UiArea::Fixed(Rect::new(
            0,
            viewport.height.saturating_sub(STATUS_ROWS),
            viewport.width,
            STATUS_ROWS,
        )));
    }
}

fn update_status(state: Res<DemoState>, mut lines: Query<&mut UiWidget, With<StatusLine>>) {
    if !state.is_changed() {
        return;
    }
    let text = format!(
        "themed  presses {}  slider {:.0}  {}\nbui     presses {}  slider {:.0}  {}",
        state.themed.presses,
        state.themed.slider,
        choice_summary(&state.themed),
        state.bevy_ui.presses,
        state.bevy_ui.slider,
        choice_summary(&state.bevy_ui),
    );
    for mut widget in &mut lines {
        *widget = UiWidget::new(Paragraph::new(text.clone()));
    }
}

fn choice_summary(side: &SideState) -> String {
    match (side.radio.as_str(), side.choice.as_str()) {
        ("", "") => String::new(),
        (radio, "") => radio.to_owned(),
        ("", choice) => choice.to_owned(),
        (radio, choice) => format!("{radio}/{choice}"),
    }
}

/// Every widget kind the menu's disable item covers, on both sides. The
/// menu button is exempt: disabling it would shut the only way back.
type Interactive = (
    Or<(
        With<Button>,
        With<Slider>,
        With<Checkbox>,
        With<RadioButton>,
        With<ListBox>,
        With<TextField>,
        With<TextEditor>,
        With<NodeSlider>,
        With<NodeTextInput>,
    )>,
    Without<MenuButton>,
);

// A menu item rather than a hotkey: the text widgets swallow plain keys,
// so any letter bound globally fires while the user is typing it.
pub(crate) fn toggle_disabled(
    _on: On<Activate>,
    widgets: Query<(Entity, Has<InteractionDisabled>), Interactive>,
    mut commands: Commands,
) {
    for (entity, disabled) in &widgets {
        if disabled {
            commands.entity(entity).remove::<InteractionDisabled>();
        } else {
            commands.entity(entity).insert(InteractionDisabled);
        }
    }
}

/// What holds focus. The window holds it before any widget does, which
/// counts as nothing focused.
#[derive(SystemParam)]
struct Focus<'w, 's> {
    focus: ResMut<'w, InputFocus>,
    windows: Query<'w, 's, (), With<Window>>,
}

impl Focus<'_, '_> {
    fn on_widget(&self) -> bool {
        self.focus
            .get()
            .is_some_and(|entity| !self.windows.contains(entity))
    }
}

// The text widgets consume plain keys, so `q` only quits while nothing
// holds focus.
fn quit_on_key(
    mut keys: MessageReader<KeyboardInput>,
    held: HeldModifiers,
    focus: Focus,
    mut exit: MessageWriter<AppExit>,
) {
    for key in keys.read() {
        if key.state != ButtonState::Pressed || key.repeat {
            continue;
        }
        if held.get().ctrl && key.logical_key == Key::Character("c".into()) {
            exit.write(AppExit::Success);
            continue;
        }
        if key.logical_key == Key::Character("q".into()) && !focus.on_widget() {
            exit.write(AppExit::Success);
        }
    }
}

// Esc gives up focus and goes no further, so one press leaves a widget and
// the next, reaching the window, closes the newest toast.
fn unfocus_on_escape(mut input: On<FocusedInput<KeyboardInput>>, mut focus: Focus) {
    let key = &input.input;
    if key.state != ButtonState::Pressed
        || key.repeat
        || key.logical_key != Key::Escape
        || !focus.on_widget()
    {
        return;
    }
    focus.focus.clear();
    input.propagate(false);
}
