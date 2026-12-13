//! A modal dialog on the `bevy_ui` side, opened from the themed side's
//! menu. Its root is a `bevy_ui` node carrying `ModalOpen`, so a press or a
//! wheel tick outside it closes it, and the toasts it raises stack above it
//! and stay clickable.

use bevy_app::{App, Update};
use bevy_ecs::prelude::{
    Added, Bundle, ChildOf, Commands, Component, Entity, On, Query, ResMut, With,
};
use bevy_ui::widget::Text;
use bevy_ui::{
    BackgroundColor, BorderColor, BorderRadius, FlexDirection, Node, PositionType, UiRect,
    UiTargetCamera, Val,
};
use plurimus::bevy_input_focus::tab_navigation::{TabGroup, TabIndex};
use plurimus::bevy_input_focus::{FocusCause, InputFocus};
use plurimus::bevy_ui_widgets::Button;
use plurimus::ui::modal::{DismissCause, ModalDismiss, ModalOpen};
use plurimus::ui::{Activate, Hovered};
use plurimus::widgets::{Popover, ToastKind, ToastStack, toast};

use crate::BevyUiCamera;
use crate::bevy_ui_side::{IDLE_BORDER, NORMAL};

const WIDTH: f32 = 30.0;
const HEIGHT: f32 = 7.0;

#[derive(Component)]
pub(crate) struct Dialog;

/// The button focused when the dialog opens.
#[derive(Component)]
struct FocusOnOpen;

pub(crate) fn add_dialog(app: &mut App) {
    app.add_systems(Update, focus_on_open);
}

// A system rather than `AutoFocus`: the menu item that opens the dialog
// hands focus back to its menu button after the dialog is spawned.
fn focus_on_open(opened: Query<Entity, Added<FocusOnOpen>>, mut focus: ResMut<InputFocus>) {
    for button in &opened {
        focus.set(button, FocusCause::Navigated);
    }
}

/// Opens the dialog centred on the `bevy_ui` side, unless it is open.
pub(crate) fn open_dialog(
    _on: On<Activate>,
    cameras: Query<Entity, With<BevyUiCamera>>,
    dialogs: Query<(), With<Dialog>>,
    mut commands: Commands,
) {
    let Ok(camera) = cameras.single() else {
        return;
    };
    if !dialogs.is_empty() {
        return;
    }
    let root = commands
        .spawn((
            Dialog,
            dialog_node(),
            BackgroundColor(NORMAL),
            BorderColor::from(IDLE_BORDER),
            ModalOpen,
            Popover::Z,
            TabGroup::modal(),
            UiTargetCamera(camera),
        ))
        .observe(|dismiss: On<ModalDismiss>, mut commands: Commands| {
            commands.entity(dismiss.entity).despawn();
        })
        .id();
    commands.spawn((Text::from("a modal dialog"), ChildOf(root)));
    let row = commands
        .spawn((
            Node {
                column_gap: Val::Px(2.0),
                ..Node::default()
            },
            ChildOf(root),
        ))
        .id();
    commands
        .spawn((dialog_button("toast", 0), ChildOf(row)))
        .observe(raise_toast);
    commands
        .spawn((dialog_button("close", 1), FocusOnOpen, ChildOf(row)))
        .observe(move |_on: On<Activate>, mut commands: Commands| {
            commands.trigger(ModalDismiss::new(root, DismissCause::Requested));
        });
}

// Centred by its own size, so its rect is the dialog's and nothing else.
fn dialog_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Percent(50.0),
        top: Val::Percent(50.0),
        margin: UiRect {
            left: Val::Px(-WIDTH / 2.0),
            top: Val::Px(-HEIGHT / 2.0),
            ..UiRect::default()
        },
        width: Val::Px(WIDTH),
        height: Val::Px(HEIGHT),
        flex_direction: FlexDirection::Column,
        border: UiRect::all(Val::Px(1.0)),
        padding: UiRect::horizontal(Val::Px(1.0)),
        row_gap: Val::Px(1.0),
        ..Node::default()
    }
}

fn dialog_button(label: &'static str, tab: i32) -> impl Bundle {
    (
        Node {
            width: Val::Px(9.0),
            height: Val::Px(3.0),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(1.0)),
            ..Node::default()
        },
        Button,
        Hovered::default(),
        TabIndex(tab),
        Text::from(label),
        BackgroundColor(NORMAL),
        BorderColor::from(IDLE_BORDER),
    )
}

fn raise_toast(_on: On<Activate>, stacks: Query<Entity, With<ToastStack>>, mut commands: Commands) {
    if let Ok(stack) = stacks.single() {
        commands.spawn((
            toast(ToastKind::INFO, "raised from the dialog"),
            ChildOf(stack),
        ));
    }
}
