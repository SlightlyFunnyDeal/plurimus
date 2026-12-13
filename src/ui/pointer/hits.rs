//! What this module does to the hits other backends report, between the
//! backends and bevy's hover map: drop those an open overlay shields, and
//! rank `bevy_ui`'s node hits by the stack they share with widgets.
//!
//! bevy's hover map merges every hit on one layer and sorts by depth, so a
//! node hit ranked by its stack position, on the layer the widget backend
//! also writes at, stands over the widgets beneath it and under those above.

use crate::render::TerminalCamera;
use crate::terminal::CellSize;
use crate::widget::{UiStackIndex, UiWidget};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageMutator;
use bevy_ecs::prelude::{ChildOf, Has, Query, Res, ResMut, Resource, With};
use bevy_ecs::system::SystemParam;
use bevy_picking::Pickable;
use bevy_picking::backend::PointerHits;
use bevy_picking::pointer::{PointerId, PointerLocation};
use bevy_ui::ComputedNode;

use crate::ui::modal::ModalGuard;
use crate::ui::pointer::mouse_cell;

/// The depth of a hit at `position` in the stack: nearer as it rises, since
/// bevy takes the least depth on a layer first.
pub(crate) fn stack_depth(position: u32) -> f32 {
    -(position as f32)
}

/// Whether a pick survived an open modal under the pointer this frame and
/// takes the pointer, so neither the barrier nor a wheel tick dismisses
/// the modal there. The node pass sets it afresh each frame, and the
/// widget backend, chained after it, adds its own picks.
#[derive(Resource, Default)]
pub(crate) struct ModalReach(pub(crate) bool);

/// The nodes that block what is beneath them under the pointer this frame,
/// each with its stack position.
#[derive(Resource, Default)]
pub(crate) struct NodeBlockers(Vec<(Entity, u32)>);

type StackedNode = (
    &'static UiStackIndex,
    Has<UiWidget>,
    Option<&'static Pickable>,
);

#[derive(SystemParam)]
pub(crate) struct NodeHits<'w, 's> {
    nodes: Query<'w, 's, StackedNode, With<ComputedNode>>,
    parents: Query<'w, 's, &'static ChildOf>,
    cameras: Query<'w, 's, (), With<TerminalCamera>>,
    pickables: Query<'w, 's, &'static Pickable>,
    blockers: ResMut<'w, NodeBlockers>,
    reach: ResMut<'w, ModalReach>,
}

impl NodeHits<'_, '_> {
    // A text span is picked as itself and stacks as its node; a node
    // carrying a widget sits one below the position it holds.
    fn stacked(&self, picked: Entity) -> Option<(Entity, u32, bool)> {
        std::iter::once(picked)
            .chain(self.parents.iter_ancestors(picked))
            .find_map(|entity| {
                let (index, is_widget, pickable) = self.nodes.get(entity).ok()?;
                let position = index.0.saturating_sub(u32::from(is_widget));
                let blocks = pickable.is_none_or(|pickable| pickable.should_block_lower);
                Some((entity, position, blocks))
            })
    }
}

/// Whether bevy's hover map keeps `picked`: one with no [`Pickable`] is
/// hoverable.
pub(crate) fn hoverable(pickables: &Query<&Pickable>, picked: Entity) -> bool {
    pickables
        .get(picked)
        .ok()
        .is_none_or(|pickable| pickable.is_hoverable)
}

/// While an overlay is open, drops every other backend's picks it shields,
/// `bevy_ui`'s nodes and the window alike, and ranks each node pick by its
/// place in the stack. Runs ahead of the widget backend, so every hit it
/// reads is another backend's.
pub(crate) fn confine_hits(
    pointers: Query<&PointerLocation, With<PointerId>>,
    cell: Res<CellSize>,
    modal: ModalGuard,
    mut nodes: NodeHits,
    mut hits: MessageMutator<PointerHits>,
) {
    nodes.blockers.0.clear();
    nodes.reach.0 = false;
    let shielded_at = mouse_cell(&pointers, *cell).filter(|_| modal.is_open());
    for pointer_hits in hits.read() {
        if let Some(at) = shielded_at {
            pointer_hits.picks.retain(|(entity, hit)| {
                let key = nodes
                    .stacked(*entity)
                    .map(|(_, position, _)| modal.key(Some(hit.camera), position));
                modal.admits(at, *entity, key)
            });
            let reached = pointer_hits
                .picks
                .iter()
                .any(|(entity, _)| hoverable(&nodes.pickables, *entity));
            nodes.reach.0 |= reached;
        }
        // `bevy_ui` reports down to the first node that blocks, so only the
        // last pick can be one.
        let mut blocker = None;
        for (entity, hit) in &mut pointer_hits.picks {
            // A window's nodes keep the order `bevy_ui` drew them in.
            if !nodes.cameras.contains(hit.camera) {
                continue;
            }
            let Some((node, position, blocks)) = nodes.stacked(*entity) else {
                continue;
            };
            hit.depth = stack_depth(position);
            blocker = blocks.then_some((node, position));
        }
        nodes.blockers.0.extend(blocker);
    }
}

/// Whether a wheel tick may reach a widget past the nodes blocking the
/// pointer.
#[derive(SystemParam)]
pub(crate) struct WheelBlock<'w, 's> {
    blockers: Res<'w, NodeBlockers>,
    parents: Query<'w, 's, &'static ChildOf>,
}

impl WheelBlock<'_, '_> {
    /// A widget stacked over the node, or one the node is or is inside, is
    /// still reached: a tick over a list's own label scrolls the list.
    pub(crate) fn admits(&self, widget: Entity, index: UiStackIndex) -> bool {
        self.blockers.0.iter().all(|&(node, position)| {
            index.0 > position
                || node == widget
                || self
                    .parents
                    .iter_ancestors(node)
                    .any(|above| above == widget)
        })
    }
}
