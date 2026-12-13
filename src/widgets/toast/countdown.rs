//! The run along a timed toast's bottom border that shows its time left.

use bevy_ecs::hierarchy::{ChildOf, Children};
use bevy_ecs::prelude::{Changed, Commands, Component, Entity, Query, Res, With};
use bevy_time::{Real, Time};
use bevy_ui::{BorderColor, ComputedNode, Node, PositionType, UiRect, Val};

use super::{Toast, ToastKind, ToastTheme};
use crate::bevy_picking::Pickable;
use crate::terminal::CellSize;

/// The run itself: a node lying over its toast's bottom border, with only
/// a bottom border of its own.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct ToastCountdown;

/// Gives a toast that started timed a countdown, and takes it from one
/// that started sticky.
pub(super) fn sync_countdowns(
    theme: Res<ToastTheme>,
    toasts: Query<(Entity, &Toast, &ToastKind, Option<&Children>), Changed<Toast>>,
    countdowns: Query<(), With<ToastCountdown>>,
    mut commands: Commands,
) {
    for (toast, started, kind, children) in &toasts {
        let standing = children
            .into_iter()
            .flatten()
            .copied()
            .find(|&child| countdowns.contains(child));
        match (started.deadline.is_some(), standing) {
            (true, None) => {
                commands.spawn((
                    ToastCountdown,
                    Node {
                        position_type: PositionType::Absolute,
                        ..Node::default()
                    },
                    BorderColor::all(theme.look(*kind).countdown),
                    Pickable::IGNORE,
                    ChildOf(toast),
                ));
            }
            (false, Some(countdown)) => commands.entity(countdown).despawn(),
            _ => {}
        }
    }
}

/// Lays each countdown over its toast's bottom border, as wide as the share
/// of life left, in whole cells. A node is written only when a cell of it
/// changes, so a frame where no cell does lays nothing out again.
pub(super) fn tick_countdowns(
    time: Res<Time<Real>>,
    cell: Option<Res<CellSize>>,
    toasts: Query<(&Toast, &ComputedNode)>,
    mut countdowns: Query<(&ChildOf, &mut Node), With<ToastCountdown>>,
) {
    let cell = cell.map_or(1.0, |cell| cell.x).max(f32::EPSILON);
    let now = time.elapsed();
    for (parent, mut node) in &mut countdowns {
        let Ok((toast, computed)) = toasts.get(parent.parent()) else {
            continue;
        };
        let Some(deadline) = toast.deadline else {
            continue;
        };
        let scale = computed.inverse_scale_factor();
        let border = computed.border();
        let inner = (computed.size().x - border.min_inset.x - border.max_inset.x) * scale;
        let edge = border.max_inset.y * scale;
        let life = deadline.saturating_sub(toast.started).as_secs_f32();
        let left = deadline.saturating_sub(now).as_secs_f32();
        // Multiplied before dividing, so a share that falls on a cell's edge
        // is not floored a cell short by its rounding.
        let cells = if life > 0.0 {
            (left * inner / (life * cell)).floor().max(0.0)
        } else {
            0.0
        };
        let wanted = Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            bottom: Val::Px(-edge),
            width: Val::Px(cells * cell),
            height: Val::Px(edge),
            border: UiRect::bottom(Val::Px(edge)),
            ..Node::default()
        };
        if *node != wanted {
            *node = wanted;
        }
    }
}
