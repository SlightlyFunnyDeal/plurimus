//! A toast stack in the `bevy_ui` side's lower right corner. `t` with
//! nothing focused raises the next kind in turn; the error stays until it
//! is dismissed, and offers a retry on `r`.

use bevy_app::{App, Startup, Update};
use bevy_ecs::prelude::{
    ChildOf, Commands, Entity, IntoScheduleConfigs, Local, MessageReader, On, Query, With,
};
use bevy_ui::UiTargetCamera;
use plurimus::bevy_input::ButtonState;
use plurimus::bevy_input::keyboard::{Key, KeyboardInput};
use plurimus::ui::Activate;
use plurimus::ui::keys::KeyBinding;
use plurimus::widgets::{ToastKind, ToastStack, toast, toast_action};

use super::{BevyUiCamera, Focus, spawn_cameras};

const RAISED: [(ToastKind, &str); 4] = [
    (ToastKind::INFO, "saved the demo"),
    (ToastKind::SUCCESS, "both sides agree"),
    (ToastKind::WARNING, "the log is getting long"),
    (ToastKind::ERROR, "could not sync"),
];

pub(crate) fn add_toasts(app: &mut App) {
    app.add_systems(Startup, spawn_stack.after(spawn_cameras));
    app.add_systems(Update, raise_on_key);
}

fn spawn_stack(mut commands: Commands, cameras: Query<Entity, With<BevyUiCamera>>) {
    if let Ok(camera) = cameras.single() {
        commands.spawn((ToastStack::default(), UiTargetCamera(camera)));
    }
}

// Like `q`, a plain letter only while nothing holds focus: a text widget
// would type it otherwise.
fn raise_on_key(
    mut keys: MessageReader<KeyboardInput>,
    focus: Focus,
    stacks: Query<Entity, With<ToastStack>>,
    mut raised: Local<usize>,
    mut commands: Commands,
) {
    let Ok(stack) = stacks.single() else {
        return;
    };
    for key in keys.read() {
        if key.state != ButtonState::Pressed
            || key.repeat
            || focus.on_widget()
            || key.logical_key != Key::Character("t".into())
        {
            continue;
        }
        let (kind, message) = RAISED[*raised % RAISED.len()];
        *raised += 1;
        let mut raised_toast = commands.spawn((toast(kind, message), ChildOf(stack)));
        if kind == ToastKind::ERROR {
            raised_toast.with_children(|toast| {
                toast
                    .spawn(toast_action(
                        "retry",
                        KeyBinding::new(Key::Character("r".into())),
                    ))
                    .observe(retry);
            });
        }
    }
}

/// The retry answers at once: the failure goes, and news of the retry
/// takes its place.
fn retry(activate: On<Activate>, parents: Query<&ChildOf>, mut commands: Commands) {
    let Ok(failed) = parents.get(activate.entity).map(ChildOf::parent) else {
        return;
    };
    let Ok(stack) = parents.get(failed).map(ChildOf::parent) else {
        return;
    };
    commands.entity(failed).despawn();
    commands.spawn((toast(ToastKind::SUCCESS, "reconnected"), ChildOf(stack)));
}
