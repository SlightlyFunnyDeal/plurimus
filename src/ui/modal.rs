//! Generic modal-overlay primitives the picking backend enforces.
//!
//! A modal overlay (a dialog, a palette) carries [`ModalOpen`] while it
//! is showing, and the root's screen rect is the geometry a press and a
//! wheel tick are both hit-tested against. An open modal shields what is
//! stacked beneath it, as it hides it: a pointer inside one reaches the
//! subtrees of the modals containing it, and anything stacked above the
//! topmost open modal, such as a toast, reaches the pointer anywhere. A
//! pointer outside every open modal, over nothing stacked above them,
//! reaches only the barrier, whose press or tick dismisses them. A press on
//! a [`ModalityToggle`] entity outside the overlays dismisses only the
//! modals it does not own, then lands. Every dismissal carries its
//! [`DismissCause`], so an owner can close on a press yet survive a tick.

use core::iter;

use crate::ratatui_core::layout::{Position, Rect};
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{ChildOf, Commands, Component, EntityEvent, Or, Query, With};
use bevy_ecs::query::QueryData;
use bevy_ecs::system::SystemParam;

use crate::ui::interaction::ComputedWidgetArea;
use crate::ui::node::ComputedNodeRect;
use crate::widget::{ComputedUiCamera, UiStackIndex};
use bevy_camera::Camera;
use bevy_ui::ComputedUiTargetCamera;

/// Present on a modal overlay root while it is showing. The root's
/// [`ComputedWidgetArea`] is the geometry that confines input, or, on a
/// `bevy_ui` node that is not a widget, its laid-out [`ComputedNodeRect`]:
/// a pointer inside it reaches this modal's subtree and what is stacked
/// above it, and one outside every open modal, over nothing stacked above,
/// dismisses. Its owner removes the component when the modal closes.
#[derive(Component, Debug, Clone, Copy)]
pub struct ModalOpen;

/// Marks an entity whose activation changes modal state: a press on one
/// outside every open modal reaches it instead of the barrier, dismissing
/// only the modals it does not own - those whose [`ModalOpen`] root descends
/// from it - which is how an opener closes what it opened and a
/// neighbouring opener switches to its own.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ModalityToggle;

/// Asks the owner of an open modal to close it (and restore focus); the
/// owner decides, by its [`DismissCause`], whether it does.
#[derive(EntityEvent, Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ModalDismiss {
    /// The open modal root to dismiss.
    pub entity: Entity,
    /// What sent the dismissal.
    pub cause: DismissCause,
}

impl ModalDismiss {
    /// A dismissal of the modal rooted at `entity`, sent by `cause`.
    #[must_use]
    pub const fn new(entity: Entity, cause: DismissCause) -> Self {
        Self { entity, cause }
    }
}

/// What sent a [`ModalDismiss`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DismissCause {
    /// A press outside every open modal, over nothing stacked above them.
    Press,
    /// A wheel tick outside every open modal, over nothing stacked above
    /// them.
    Wheel,
    /// A press on a [`ModalityToggle`] that does not own the modal.
    Toggle,
    /// The app or a widget asked, such as a close key.
    Requested,
}

#[derive(QueryData)]
struct OpenRoot {
    entity: Entity,
    widget: Option<&'static ComputedWidgetArea>,
    node: Option<&'static ComputedNodeRect>,
    index: &'static UiStackIndex,
    widget_camera: Option<&'static ComputedUiCamera>,
    node_camera: Option<&'static ComputedUiTargetCamera>,
}

// A root that is a widget is placed and drawn as one; a node that is not a
// widget, by its layout.
impl OpenRootItem<'_, '_> {
    fn area(&self) -> Rect {
        self.widget.map_or_else(
            || self.node.map_or(Rect::ZERO, |node| node.visible),
            |area| area.0,
        )
    }

    fn camera(&self) -> Option<Entity> {
        if self.widget.is_some() {
            self.widget_camera.and_then(|camera| camera.0)
        } else {
            self.node_camera.and_then(ComputedUiTargetCamera::get)
        }
    }
}

/// A place in the one order the compositor draws in and picking ranks by:
/// a camera's order, then a position in the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct StackKey(isize, u32);

// A modal not stacked yet holds no place, so it shields everything until
// it is placed.
const UNPLACED: StackKey = StackKey(isize::MAX, u32::MAX);

type Geometry = Or<(With<ComputedWidgetArea>, With<ComputedNodeRect>)>;

/// The open-modal state the picking backend and the wheel router consult.
#[derive(SystemParam)]
pub(crate) struct ModalGuard<'w, 's> {
    open: Query<'w, 's, OpenRoot, (With<ModalOpen>, Geometry)>,
    cameras: Query<'w, 's, &'static Camera>,
    parents: Query<'w, 's, &'static ChildOf>,
}

impl ModalGuard<'_, '_> {
    /// Whether a pointer at `position` may reach `entity`, stacked at
    /// `key`: everything while no modal is open, else the subtrees of the
    /// modals containing the position, and whatever is stacked above the
    /// topmost open modal. Taking the union of the containing modals is
    /// what admits a submenu inside its parent. Something with no place in
    /// the stack, such as the window, is reached only through a modal.
    pub(crate) fn admits(&self, position: Position, entity: Entity, key: Option<StackKey>) -> bool {
        let Some((ceiling, _)) = self.top() else {
            return true;
        };
        key.is_some_and(|key| key > ceiling)
            || self
                .lineage(entity)
                .any(|ancestor| self.contains(position, ancestor))
    }

    /// Where `position` in the stack on `camera` sits in the one order.
    pub(crate) fn key(&self, camera: Option<Entity>, position: u32) -> StackKey {
        let order = camera
            .and_then(|camera| self.cameras.get(camera).ok())
            .map_or(0, |camera| camera.order);
        StackKey(order, position)
    }

    /// The camera of the topmost open modal, which the barrier is picked
    /// on.
    pub(crate) fn top_camera(&self) -> Option<Entity> {
        self.top().and_then(|(_, camera)| camera)
    }

    /// Whether a modal is open and `position` lies outside every one.
    pub(crate) fn outside(&self, position: Position) -> bool {
        self.is_open() && !self.confines(position)
    }

    pub(crate) fn is_open(&self) -> bool {
        !self.open.is_empty()
    }

    pub(crate) fn dismiss_all(&self, cause: DismissCause, commands: &mut Commands) {
        for root in self.open.iter() {
            commands.trigger(ModalDismiss::new(root.entity, cause));
        }
    }

    /// Dismisses the open modals `toggle` does not own, returning whether
    /// there were any.
    pub(crate) fn dismiss_unowned(&self, toggle: Entity, commands: &mut Commands) -> bool {
        let mut dismissed = false;
        for root in self.open.iter() {
            if !self
                .parents
                .iter_ancestors(root.entity)
                .any(|owner| owner == toggle)
            {
                commands.trigger(ModalDismiss::new(root.entity, DismissCause::Toggle));
                dismissed = true;
            }
        }
        dismissed
    }

    fn top(&self) -> Option<(StackKey, Option<Entity>)> {
        self.open
            .iter()
            .map(|root| {
                let camera = root.camera();
                let key = match root.index.0 {
                    0 => UNPLACED,
                    index => self.key(camera, index),
                };
                (key, camera)
            })
            .max_by_key(|&(key, _)| key)
    }

    fn lineage(&self, entity: Entity) -> impl Iterator<Item = Entity> {
        iter::once(entity).chain(self.parents.iter_ancestors(entity))
    }

    fn confines(&self, position: Position) -> bool {
        self.open.iter().any(|root| root.area().contains(position))
    }

    fn contains(&self, position: Position, entity: Entity) -> bool {
        self.open
            .get(entity)
            .is_ok_and(|root| root.area().contains(position))
    }
}
