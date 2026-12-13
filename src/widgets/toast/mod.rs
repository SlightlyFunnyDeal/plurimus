//! Toasts: messages stacked in a corner that never take focus, and leave
//! on a timer or when dismissed.
//!
//! A toast is a `bevy_ui` node tree, so the same toast draws in a terminal
//! and a window. An app spawns a [`ToastStack`] where it wants the stack,
//! and spawns each [`toast`] as a child of it: the stack keeps at most its
//! cap, and each toast leaves when its life runs out, sending
//! [`ToastDismissed`] first. What a toast says, and where its messages come
//! from, are the app's.
//!
//! A timed toast shows the share of its life left along its bottom border,
//! in its look's [`countdown`](ToastLook::countdown) colour: a run that
//! shortens a cell at a time in a terminal, and a line that shortens in a
//! window.

mod countdown;
mod keys;
mod theme;

use core::time::Duration;

use bevy_app::{App, PostUpdate};
use bevy_ecs::bundle::Bundle;
use bevy_ecs::hierarchy::Children;
use bevy_ecs::prelude::{
    Changed, Commands, Component, Entity, EntityEvent, Insert, IntoScheduleConfigs, Local, On, Or,
    Query, Res,
};
use bevy_time::{Real, Time};
use bevy_ui::widget::Text;
use bevy_ui::{AlignItems, FlexDirection, Node, PositionType, UiRect, Val};

use crate::bevy_picking::Pickable;
use crate::bevy_picking::events::PointerClick;
use crate::ui::modal::ModalExempt;
use crate::ui::stack::GlobalZIndex;

pub use keys::{ToastKey, ToastKeys, toast_action};
pub use theme::{ToastKind, ToastLook, ToastTheme};

/// A message on screen that is not modal. It is despawned with its
/// descendants once its life on [`Time<Real>`] runs out, or when it is
/// dismissed; [`ToastDismissed`] is sent to it first.
///
/// Its life is fixed when it is inserted: its kind's, from [`ToastTheme`],
/// unless [`Toast::lasting`] or [`Toast::sticky`] says otherwise. Inserting
/// a `Toast` again restarts it, as the newest.
///
/// A click on it dismisses it, and reaches it over an open modal too
/// without closing the modal. A toast given [`Pickable::IGNORE`] is passed
/// through instead: clicks reach what lies beneath, and under an open modal
/// the barrier, as anywhere outside the modal.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[require(Node = toast_node(), ToastKind = ToastKind::INFO, ModalExempt)]
pub struct Toast {
    life: Life,
    started: Duration,
    deadline: Option<Duration>,
    told: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Life {
    #[default]
    OfKind,
    Lasting(Duration),
    Sticky,
}

impl Toast {
    /// A toast that lives `life`, whatever its kind's look says.
    #[must_use]
    pub const fn lasting(life: Duration) -> Self {
        Self::living(Life::Lasting(life))
    }

    /// A toast that stays until it is dismissed or despawned.
    #[must_use]
    pub const fn sticky() -> Self {
        Self::living(Life::Sticky)
    }

    // Timing is filled in when the toast is inserted.
    const fn living(life: Life) -> Self {
        Self {
            life,
            started: Duration::ZERO,
            deadline: None,
            told: 0,
        }
    }
}

/// The node toasts stack in. It holds at most its cap, and despawns the
/// oldest toast first, oldest meaning first inserted.
///
/// Its default `Node` stands one pixel in from the bottom-right corner of
/// its camera's viewport, stacking toasts upward and aligning them right.
/// An app places the stack anywhere by giving it a `Node` of its own: a
/// corner of its choosing, or newest first through
/// [`FlexDirection::ColumnReverse`].
///
/// The default nodes of the stack and its toasts are sized for the default
/// [`CellSize`](crate::terminal::CellSize) of one pixel per cell, so the
/// pixel is a cell. An app that sets another, or a window skin, gives the
/// stack and its toasts a `Node` of its own; the countdown follows whatever
/// border it is given. Toasts draw through
/// [`NodePlugin`](crate::ui::node::NodePlugin): an app without it shows
/// none.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
#[require(Node = stack_node(), GlobalZIndex = GlobalZIndex(i32::MAX), Pickable = Pickable::IGNORE)]
pub struct ToastStack {
    max: usize,
}

impl ToastStack {
    /// A stack that holds at most `max` toasts; `0` holds none.
    #[must_use]
    pub const fn new(max: usize) -> Self {
        Self { max }
    }
}

impl Default for ToastStack {
    /// A stack of three.
    fn default() -> Self {
        Self::new(3)
    }
}

/// Sent to a toast just before plurimus despawns it. A toast the app
/// despawns itself sends nothing.
#[derive(EntityEvent, Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ToastDismissed {
    /// The toast leaving.
    pub entity: Entity,
    /// Why it leaves.
    pub cause: ToastDismissCause,
}

/// Why a toast left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ToastDismissCause {
    /// Its life ran out.
    Expired,
    /// Its stack was over its cap, and it was the oldest.
    Evicted,
    /// It was clicked.
    Clicked,
    /// A key of [`ToastKeys`] dismissed it, as the newest.
    Key,
}

/// A toast of `kind` saying `message`: spawn it as a child of a
/// [`ToastStack`]. It lives as its kind does; for another life, insert
/// [`Toast::lasting`] or [`Toast::sticky`] once it is spawned, since a
/// bundle cannot hold two `Toast`s:
///
/// ```no_run
/// # use core::time::Duration;
/// # use bevy_ecs::prelude::{ChildOf, Commands, Entity};
/// # use plurimus::widgets::{Toast, ToastKind, toast};
/// # fn offer(mut commands: Commands, stack: Entity) {
/// commands
///     .spawn((toast(ToastKind::INFO, "press q again to quit"), ChildOf(stack)))
///     .insert(Toast::lasting(Duration::from_secs(2)));
/// # }
/// ```
pub fn toast(kind: ToastKind, message: impl Into<String>) -> impl Bundle {
    (
        Toast::default(),
        kind,
        bevy_ecs::children![(Text::new(message), ToastText, Pickable::IGNORE)],
    )
}

fn toast_node() -> Node {
    Node {
        border: UiRect::all(Val::Px(1.0)),
        padding: UiRect::horizontal(Val::Px(1.0)),
        max_width: Val::Vw(66.0),
        ..Node::default()
    }
}

fn stack_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        right: Val::Px(1.0),
        bottom: Val::Px(1.0),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::End,
        ..Node::default()
    }
}

/// The message [`toast`] spawns, which the stylist colours.
#[derive(Component, Debug, Clone, Copy)]
struct ToastText;

pub(crate) fn install(app: &mut App) {
    app.init_resource::<ToastTheme>();
    app.init_resource::<ToastKeys>();
    app.add_observer(keys::toast_keys);
    app.add_observer(start_toast);
    app.add_observer(click_toast);
    // Before layout, so a toast is gone in the frame it leaves; the cap
    // counts after expiry has despawned, so no toast leaves twice. Styling
    // here rather than in `Update` colours a toast spawned anywhere in
    // `Update` before its first frame is drawn.
    app.add_systems(
        PostUpdate,
        (
            expire_toasts,
            cap_stacks,
            countdown::sync_countdowns,
            theme::style_toasts,
            countdown::tick_countdowns,
        )
            .chain()
            .before(bevy_ui::UiSystems::Prepare),
    );
}

fn start_toast(
    insert: On<Insert<Toast>>,
    time: Res<Time<Real>>,
    theme: Res<ToastTheme>,
    mut toasts: Query<(&mut Toast, &ToastKind)>,
    mut told: Local<u64>,
) {
    let Ok((mut toast, kind)) = toasts.get_mut(insert.entity) else {
        return;
    };
    let life = match toast.life {
        Life::OfKind => theme.look(*kind).life,
        Life::Lasting(life) => Some(life),
        Life::Sticky => None,
    };
    *told += 1;
    toast.told = *told;
    toast.started = time.elapsed();
    toast.deadline = life.map(|life| toast.started.saturating_add(life));
}

// An action's button stops its own click, so only a click on the toast
// itself, or on content that lets it through, reaches here.
fn click_toast(
    mut click: On<PointerClick>,
    toasts: Query<(), bevy_ecs::prelude::With<Toast>>,
    mut commands: Commands,
) {
    if toasts.contains(click.entity) {
        click.propagate(false);
        dismiss(&mut commands, click.entity, ToastDismissCause::Clicked);
    }
}

fn dismiss(commands: &mut Commands, entity: Entity, cause: ToastDismissCause) {
    commands.trigger(ToastDismissed { entity, cause });
    commands.entity(entity).try_despawn();
}

fn expire_toasts(time: Res<Time<Real>>, toasts: Query<(Entity, &Toast)>, mut commands: Commands) {
    let now = time.elapsed();
    for (entity, toast) in &toasts {
        if toast.deadline.is_some_and(|deadline| deadline <= now) {
            dismiss(&mut commands, entity, ToastDismissCause::Expired);
        }
    }
}

fn cap_stacks(
    stacks: Query<(&ToastStack, &Children), Or<(Changed<Children>, Changed<ToastStack>)>>,
    toasts: Query<&Toast>,
    mut commands: Commands,
) {
    for (stack, children) in &stacks {
        let mut standing: Vec<(u64, Entity)> = children
            .iter()
            .filter_map(|&child| toasts.get(child).ok().map(|toast| (toast.told, child)))
            .collect();
        let over = standing.len().saturating_sub(stack.max);
        if over == 0 {
            continue;
        }
        standing.sort_unstable_by_key(|&(told, _)| told);
        for &(_, oldest) in &standing[..over] {
            dismiss(&mut commands, oldest, ToastDismissCause::Evicted);
        }
    }
}
