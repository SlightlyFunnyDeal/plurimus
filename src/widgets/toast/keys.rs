//! A toast's actions, and the keys that reach toasts: those no focused
//! widget consumed, at the window.

use bevy_ecs::bundle::Bundle;
use bevy_ecs::hierarchy::Children;
use bevy_ecs::prelude::{Commands, Component, Entity, On, Query, Res, Resource, With, Without};
use bevy_ecs::system::SystemParam;
use bevy_input::ButtonState;
use bevy_input::keyboard::KeyboardInput;
use bevy_input_focus::FocusedInput;
use bevy_ui::widget::Text;
use bevy_ui::{Node, UiRect, Val};
use bevy_ui_widgets::{Button, TextInput};
use bevy_window::Window;

use super::{Toast, ToastDismissCause, dismiss};
use crate::input::HeldModifiers;
use crate::ui::keys::{Key, KeyBinding};
use crate::ui::{Activate, InteractionDisabled};

/// Binds a key to the action this entity is: a press of it that no focused
/// widget consumed triggers [`Activate`] on the action under the newest
/// toast that binds it, as a click on the action does.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct ToastKey(pub KeyBinding);

/// The keys that dismiss the newest toast, across every stack, when a press
/// of one reaches the window with no focused widget consuming it. Upstream's
/// [`TextInput`] blurs itself on `Escape` and lets the press go on; that
/// press is the field's, and dismisses nothing.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct ToastKeys(pub Vec<KeyBinding>);

impl Default for ToastKeys {
    /// `Escape`.
    fn default() -> Self {
        Self(vec![Key::Escape.into()])
    }
}

/// An action labelled `label`, bound to `key`: upstream's [`Button`] on a
/// node, which a click or the key activates. Spawn it as a child of a toast,
/// beside its message, and observe [`Activate`] on it; whether the toast
/// closes is the handler's to decide. It never takes focus.
pub fn toast_action(label: impl Into<String>, key: KeyBinding) -> impl Bundle {
    (
        Button,
        ToastKey(key),
        Node {
            margin: UiRect::left(Val::Px(1.0)),
            padding: UiRect::horizontal(Val::Px(1.0)),
            ..Node::default()
        },
        Text::new(label),
    )
}

type Live = (With<Button>, Without<InteractionDisabled>);

/// Where a key reaching the window lands: the toasts and their actions,
/// and what tells the window and a field apart.
#[derive(SystemParam)]
pub(super) struct KeyTargets<'w, 's> {
    windows: Query<'w, 's, (), With<Window>>,
    fields: Query<'w, 's, (), With<TextInput>>,
    toasts: Query<'w, 's, (Entity, &'static Toast)>,
    children: Query<'w, 's, &'static Children>,
    actions: Query<'w, 's, &'static ToastKey, Live>,
}

pub(super) fn toast_keys(
    input: On<FocusedInput<KeyboardInput>>,
    held: HeldModifiers,
    keys: Res<ToastKeys>,
    targets: KeyTargets,
    mut commands: Commands,
) {
    let KeyTargets {
        windows,
        fields,
        toasts,
        children,
        actions,
    } = targets;
    if !windows.contains(input.focused_entity)
        || input.input.state != ButtonState::Pressed
        || input.input.repeat
    {
        return;
    }
    let held = held.get();
    let mut newest_first: Vec<(u64, Entity)> = toasts
        .iter()
        .map(|(entity, toast)| (toast.told, entity))
        .collect();
    newest_first.sort_unstable_by_key(|&(told, _)| core::cmp::Reverse(told));
    let bound = newest_first.iter().find_map(|&(_, toast)| {
        children.iter_descendants(toast).find(|&action| {
            actions
                .get(action)
                .is_ok_and(|ToastKey(key)| key.matches(&input.input, held))
        })
    });
    if let Some(action) = bound {
        commands.trigger(Activate { entity: action });
        return;
    }
    let dismisses = keys.0.iter().any(|key| key.matches(&input.input, held));
    if dismisses
        && !fields.contains(input.original_event_target())
        && let Some(&(_, newest)) = newest_first.first()
    {
        dismiss(&mut commands, newest, ToastDismissCause::Key);
    }
}
