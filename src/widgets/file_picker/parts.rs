use crate::render::CameraViewports;
use crate::text::{TextInputKeys, text_field};
use crate::ui::keys::KeyBinding;
use crate::ui::scroll::ScrollArea;
use crate::ui::{ComputedWidgetArea, PressFocusDisabled};
use crate::widget::{ComputedUiCamera, Hidden, Propagate, UiArea, UiWidget, local_area};
use crate::widgets::{ListBoxCursor, ListBoxSelectionMarker, ListBoxStripe, listbox};
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut, Ref};
use bevy_ecs::hierarchy::ChildOf;
use bevy_ecs::prelude::{
    Added, Changed, Commands, Component, Entity, Has, Or, Query, ResMut, With, Without,
};
use bevy_input_focus::tab_navigation::TabIndex;
use bevy_input_focus::{FocusCause, InputFocus};
use ratatui_core::layout::{Rect, Size};

use super::field::reclaim_list_step;
use super::keys::{Keys, handle_press};
use super::layout::split_area;
use super::listing::refresh_on_edit;
use super::picker::{FilePicker, Look};

/// The picker's children, spawned in the first `PreUpdate` after it.
///
/// The picker places each part that carries a `UiArea` on its cells of the
/// picker's area. A host that lays a part out by a `bevy_ui` node removes
/// its `UiArea`, and the picker leaves that part alone: its
/// `ComputedWidgetArea` is then the host's to keep, which the
/// `bevy_ui` bridge does for upstream's text field. A host that draws the
/// prompt as its own `Text` node, from [`Look::prompt`], lays the
/// parts out with no prompt width: a grid of `auto` and `1fr` columns, the
/// prompt and the field on a one-rem row and the list spanning both beneath.
/// The placeholder is placed on the list's cells, so a host laying the list
/// out by node lays the placeholder over it the same way.
///
/// [`Look::prompt`]: super::Look::prompt
#[derive(Component, Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Parts {
    /// The prompt, drawn from [`Look::prompt`] while it carries a
    /// `UiWidget`.
    ///
    /// [`Look::prompt`]: super::Look::prompt
    pub prompt: Entity,
    /// The path field: a `TextField` the text engine edits, which holds the
    /// picker's focus and is its tab stop.
    pub field: Entity,
    /// The `ListBox` of entries, stepped from the field.
    pub list: Entity,
    /// The [`Placeholder`] over the list.
    pub placeholder: Entity,
}

/// Marks a picker's field.
///
/// The field carries `TextField`, so the text engine edits it. A host may
/// dress it as upstream's text input instead, in a window or on a node, by
/// removing
/// `TextField` and adding `bevy_ui_widgets::TextInput`: the picker then
/// reads and writes the field's `EditableText`, which wins over its
/// `TextInput` when both are there. Lay that field out by node as
/// [`Parts`] says. That field takes Left, Right, Home and
/// End for its caret, so the picker's Left and Right bindings do not reach
/// the picker; a host rebinds them in [`Keys`] or triggers
/// [`Command`]. Its Up and Down stay the picker's list steps: the
/// picker drops the caret move upstream queued for them.
///
/// [`Keys`]: super::Keys
/// [`Command`]: super::Command
#[derive(Component, Debug, Clone, Copy)]
pub struct Field;

/// Marks a picker's prompt.
#[derive(Component, Debug, Clone, Copy)]
pub struct Prompt;

/// Marks a picker's list.
#[derive(Component, Debug, Clone, Copy)]
pub struct List;

/// Marks a picker's placeholder, which draws [`Look::no_match`]
/// over the list's area while the list has no rows.
///
/// It is never picked, so a press over it is the list's or the picker's.
/// The picker redraws it whenever the look changes. A host that draws it
/// otherwise removes its `UiWidget`, or exempts it with `StylistDisabled`,
/// and draws its own while it is not `Hidden`.
///
/// [`Look::no_match`]: super::Look::no_match
#[derive(Component, Debug, Clone, Copy)]
pub struct Placeholder;

/// Spawns the prompt, the field, the list and the placeholder under a new
/// picker.
pub(crate) fn spawn_parts(
    pickers: Query<(Entity, &FilePicker), Added<FilePicker>>,
    mut commands: Commands,
) {
    for (picker, state) in &pickers {
        let prompt = commands
            .spawn((
                Prompt,
                UiWidget::default(),
                UiArea::Fixed(Rect::ZERO),
                ChildOf(picker),
            ))
            .id();
        let field = commands
            .spawn((
                text_field(state.opened_on()),
                Field,
                UiArea::Fixed(Rect::ZERO),
                ChildOf(picker),
            ))
            .observe(reclaim_list_step)
            .observe(refresh_on_edit)
            .id();
        // No `TabIndex` and no focus on a press: the field holds focus and
        // the picker steps the list from it.
        let list = commands
            .spawn((
                listbox(),
                List,
                PressFocusDisabled,
                ScrollArea::new(Size::ZERO),
                UiArea::Fixed(Rect::ZERO),
                ChildOf(picker),
            ))
            .remove::<TabIndex>()
            .observe(handle_press)
            .id();
        let placeholder = spawn_placeholder(&mut commands, picker);
        // On the entities rather than global, so they run after the global
        // `press_focus` on the same press.
        commands
            .entity(picker)
            .insert(Parts {
                prompt,
                field,
                list,
                placeholder,
            })
            .observe(handle_press);
    }
}

fn spawn_placeholder(commands: &mut Commands, picker: Entity) -> Entity {
    commands
        .spawn((
            Placeholder,
            UiWidget::default(),
            UiArea::Fixed(Rect::ZERO),
            Propagate(Hidden),
            ChildOf(picker),
        ))
        .id()
}

type Pickers<'w, 's> = Query<
    'w,
    's,
    (
        Ref<'static, ComputedWidgetArea>,
        &'static ComputedUiCamera,
        Ref<'static, Look>,
        Ref<'static, Parts>,
    ),
    With<FilePicker>,
>;

/// Places the prompt and the field after it on the first row and the list
/// beneath.
pub(crate) fn place_parts(
    cameras: CameraViewports,
    pickers: Pickers,
    mut parts: Query<(&mut UiArea, &mut ComputedWidgetArea), Without<FilePicker>>,
) {
    for (picker_area, camera, look, pair) in &pickers {
        let moved = picker_area.is_changed() || pair.is_added() || look.is_changed();
        if !moved {
            continue;
        }
        let viewport = cameras.of(camera.0);
        let prompt = u16::try_from(look.prompt.width()).unwrap_or(u16::MAX);
        let (prompt, field, list) = split_area(picker_area.0, prompt);
        for (part, rect) in [
            (pair.prompt, prompt),
            (pair.field, field),
            (pair.list, list),
            (pair.placeholder, list),
        ] {
            let Ok((mut area, mut computed)) = parts.get_mut(part) else {
                continue;
            };
            computed.set_if_neq(ComputedWidgetArea(rect));
            let local = viewport.map_or(rect, |viewport| local_area(rect, viewport));
            area.set_if_neq(UiArea::Fixed(local));
        }
    }
}

type ListLookChanged = Or<(
    Added<Parts>,
    Changed<ListBoxCursor>,
    Changed<ListBoxStripe>,
    Changed<ListBoxSelectionMarker>,
)>;

/// Copies the list's look down from the picker. A removal is not copied:
/// a list does not repaint on one either.
pub(crate) fn mirror_list_look(
    pickers: Query<
        (
            &Parts,
            Option<&ListBoxCursor>,
            Option<&ListBoxStripe>,
            Has<ListBoxSelectionMarker>,
        ),
        ListLookChanged,
    >,
    mut commands: Commands,
) {
    for (parts, cursor, stripe, has_marker) in &pickers {
        let mut list = commands.entity(parts.list);
        if let Some(cursor) = cursor {
            list.insert(cursor.clone());
        }
        if let Some(&stripe) = stripe {
            list.insert(stripe);
        }
        list.insert_if(ListBoxSelectionMarker, || has_marker);
    }
}

type KeysChanged = Or<(Added<Parts>, Changed<TextInputKeys>, Changed<Keys>)>;

/// Gives the field the picker's `TextInputKeys` less every key
/// `Keys` binds: the text engine's observer on the focused field runs
/// before the picker's, so a key left bound here would never bubble to the
/// picker.
pub(crate) fn mirror_field_keys(
    pickers: Query<(&Parts, &TextInputKeys, &Keys), KeysChanged>,
    mut commands: Commands,
) {
    for (parts, text_keys, picker_keys) in &pickers {
        let is_pickers =
            |binding: &KeyBinding| picker_keys.0.iter().any(|(bound, _)| bound == binding);
        let kept = text_keys
            .0
            .iter()
            .filter(|(binding, _)| !is_pickers(binding))
            .cloned()
            .collect();
        commands.entity(parts.field).insert(TextInputKeys(kept));
    }
}

/// Focus given to a picker lands on its field, where the text engine edits.
pub(crate) fn redirect_focus(mut focus: ResMut<InputFocus>, parts: Query<&Parts>) {
    if !focus.is_changed() {
        return;
    }
    let Some(parts) = focus.get().and_then(|focused| parts.get(focused).ok()) else {
        return;
    };
    focus.set(parts.field, FocusCause::Navigated);
}
