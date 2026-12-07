use std::path::MAIN_SEPARATOR_STR;

use crate::input::HeldModifiers;
use crate::ui::keys::{Key, KeyBinding, first_bound};
use crate::ui::modal::{DismissCause, ModalDismiss};
use crate::ui::pointer::{FocusWalk, WalkStop};
use crate::ui::{ComputedDisabled, ComputedWidgetArea, ValueChange};
use crate::widgets::ActiveDescendant;
use crate::widgets::rows::point_cursor;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::hierarchy::{ChildOf, Children};
use bevy_ecs::prelude::{Commands, Component, Entity, On, Query, ResMut, With, Without};
use bevy_ecs::system::SystemParam;
use bevy_input::keyboard::KeyboardInput;
use bevy_input_focus::{FocusCause, FocusedInput, InputFocus};
use bevy_picking::events::{PointerClick, PointerPress};
use bevy_picking::pointer::PointerButton;

use super::field::FieldText;
use super::listing::{Entry, Listing, refresh_picker};
use super::parts::{List, Parts};
use super::path::{directory_text, normalize, split_at_separator};
use super::picker::{FilePicker, Look};

const TOGGLE_HIDDEN_CHARACTER: &str = ".";
const DOUBLE_CLICK: u8 = 2;

/// What a bound key does to a picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Action {
    /// The field becomes the parent of the listed directory, filter cleared;
    /// nothing at a root or at the floor, where its key bubbles on.
    Parent,
    /// Descends into the cursor's directory, or chooses the cursor's file;
    /// with no entry under the cursor, nothing, and its key bubbles on.
    Enter,
    /// The field becomes the cursor's entry, a directory gaining its `/`;
    /// with no entry under the cursor, nothing, and its key bubbles on.
    Complete,
    /// Flips whether dot-entries are listed.
    ToggleHidden,
    /// Triggers `ModalDismiss` on the picker with `DismissCause::Requested`;
    /// the app decides what it means.
    Close,
    /// Moves the list's cursor up a row, from the first to the last.
    Up,
    /// Moves the list's cursor down a row, from the last to the first.
    Down,
    /// Moves the list's cursor up by the list's height, stopping at the
    /// first row.
    PageUp,
    /// Moves the list's cursor down by the list's height, stopping at the
    /// last row.
    PageDown,
}

impl Action {
    pub(crate) const fn is_list_step(self) -> bool {
        matches!(self, Self::Up | Self::Down | Self::PageUp | Self::PageDown)
    }

    /// Whether the action can change the field or the look, and so the rows.
    const fn edits_listing(self) -> bool {
        matches!(
            self,
            Self::Parent | Self::Enter | Self::Complete | Self::ToggleHidden
        )
    }
}

/// The picker's key bindings, scanned first to last.
///
/// A key reaches the picker by bubbling from its focused field, which took
/// its turn first with the picker's `TextInputKeys` less every key bound
/// here, so a key bound in both is the picker's: by default plain `Left`
/// climbs and `Right` completes, while their shifted forms select. What
/// these leave bubbles on to the picker's ancestors, and so does a bound key
/// that would do nothing: a [`Action::Up`], `Down`, `PageUp` or `PageDown`
/// that moves nothing, as any does on an empty listing, one row does, or a
/// page key at the end it moves towards; an `Enter` or `Complete` with no
/// entry under the cursor; a `Parent` at a root or the floor. Each key acts on the rows the keys
/// before it left, even within one frame.
#[derive(Component, Debug, Clone)]
pub struct Keys(pub Vec<(KeyBinding, Action)>);

impl Default for Keys {
    fn default() -> Self {
        Self(vec![
            (Key::Enter.into(), Action::Enter),
            (Key::Tab.into(), Action::Complete),
            (Key::ArrowRight.into(), Action::Complete),
            (Key::ArrowLeft.into(), Action::Parent),
            (
                KeyBinding::new(Key::Character(TOGGLE_HIDDEN_CHARACTER.into())).with_ctrl(),
                Action::ToggleHidden,
            ),
            (Key::Escape.into(), Action::Close),
            (Key::ArrowUp.into(), Action::Up),
            (Key::ArrowDown.into(), Action::Down),
            (Key::PageUp.into(), Action::PageUp),
            (Key::PageDown.into(), Action::PageDown),
        ])
    }
}

/// Applies a [`Action`] to a picker, as its bound key would.
///
/// The picker's own keys, those with something to do, and a double click on
/// its list arrive here too, so a host that sees a gesture the picker does
/// not - a window's double click on a row - triggers this on the picker and
/// gets the same `Enter`. A disabled picker ignores it.
#[derive(EntityEvent, Debug, Clone, Copy)]
pub struct Command {
    /// The picker.
    pub entity: Entity,
    /// What to do to it.
    pub action: Action,
}

pub(crate) fn apply_command(command: On<Command>, mut access: PickerAccess) {
    access.apply(command.entity, command.action);
    if command.action.edits_listing() {
        access
            .commands
            .run_system_cached_with(refresh_picker, command.entity);
    }
}

/// Everything an action reads or writes on a picker.
#[derive(SystemParam)]
pub(crate) struct PickerAccess<'w, 's> {
    pickers: Query<
        'w,
        's,
        (
            &'static FilePicker,
            &'static Parts,
            &'static mut Look,
            &'static Listing,
        ),
        Without<ComputedDisabled>,
    >,
    fields: FieldText<'w, 's>,
    lists: Query<
        'w,
        's,
        (
            &'static ComputedWidgetArea,
            Option<&'static Children>,
            &'static ActiveDescendant,
        ),
    >,
    entries: Query<'w, 's, &'static Entry>,
    commands: Commands<'w, 's>,
}

impl PickerAccess<'_, '_> {
    fn apply(&mut self, picker: Entity, action: Action) {
        match action {
            Action::Parent => self.go_to_parent(picker),
            Action::Enter => self.enter(picker),
            Action::Complete => self.complete(picker),
            Action::ToggleHidden => {
                if let Ok((.., mut look, _)) = self.pickers.get_mut(picker) {
                    look.hidden = !look.hidden;
                }
            }
            Action::Close => self
                .commands
                .trigger(ModalDismiss::new(picker, DismissCause::Requested)),
            Action::Up | Action::Down | Action::PageUp | Action::PageDown => {
                self.step_cursor(picker, action);
            }
        }
    }

    /// Moves the list's cursor as a list `action` does, answering whether
    /// it moved. A cursor on no row starts from the first.
    fn step_cursor(&mut self, picker: Entity, action: Action) -> bool {
        let Ok((_, parts, ..)) = self.pickers.get(picker) else {
            return false;
        };
        let list = parts.list;
        let Ok((area, Some(rows), cursor)) = self.lists.get(list) else {
            return false;
        };
        let Some(last_row) = rows.len().checked_sub(1) else {
            return false;
        };
        let current = cursor
            .0
            .and_then(|cursor| rows.iter().position(|&row| row == cursor));
        let page = usize::from(area.0.height).max(1);
        let next = match (action, current) {
            (Action::Up, Some(0)) => last_row,
            (Action::Up, Some(index)) => index - 1,
            (Action::Down, Some(index)) if index < last_row => index + 1,
            (Action::PageUp, Some(index)) => index.saturating_sub(page),
            (Action::PageDown, Some(index)) => index.saturating_add(page).min(last_row),
            _ => 0,
        };
        if current == Some(next) {
            return false;
        }
        point_cursor(list, cursor, rows[next], &mut self.commands);
        true
    }

    /// Whether `action` would change anything on `picker` now.
    fn would_act(&self, picker: Entity, action: Action) -> bool {
        let Ok((_, parts, _, listing)) = self.pickers.get(picker) else {
            return false;
        };
        let has_value = self.fields.value(parts.field).is_some();
        match action {
            Action::Enter | Action::Complete => has_value && self.cursor_entry(picker).is_some(),
            Action::Parent => has_value && listing.has_parent,
            _ => true,
        }
    }

    fn cursor_entry(&self, picker: Entity) -> Option<Entry> {
        let (_, parts, ..) = self.pickers.get(picker).ok()?;
        let row = self.lists.get(parts.list).ok()?.2.0?;
        self.entries.get(row).ok().cloned()
    }

    fn go_to_parent(&mut self, picker: Entity) {
        let Ok((state, parts, _, listing)) = self.pickers.get(picker) else {
            return;
        };
        if !listing.has_parent {
            return;
        }
        let Some(text) = self.fields.value(parts.field) else {
            return;
        };
        let parent = normalize(
            &state
                .resolved_directory(&text)
                .join(std::path::Component::ParentDir),
        );
        self.fields
            .set(parts.field, directory_text(&parent, state.base()));
    }

    fn enter(&mut self, picker: Entity) {
        let Some(entry) = self.cursor_entry(picker) else {
            return;
        };
        if entry.is_dir {
            self.complete(picker);
            return;
        }
        let Ok((state, parts, ..)) = self.pickers.get(picker) else {
            return;
        };
        let Some(text) = self.fields.value(parts.field) else {
            return;
        };
        let chosen = state.resolved_directory(&text).join(&entry.name);
        self.commands.trigger(ValueChange {
            source: picker,
            value: chosen,
            is_final: true,
        });
    }

    fn complete(&mut self, picker: Entity) {
        let Some(entry) = self.cursor_entry(picker) else {
            return;
        };
        let Ok((_, parts, ..)) = self.pickers.get(picker) else {
            return;
        };
        let Some(text) = self.fields.value(parts.field) else {
            return;
        };
        let suffix = if entry.is_dir { MAIN_SEPARATOR_STR } else { "" };
        let completed = format!("{}{}{suffix}", split_at_separator(&text).0, entry.name);
        self.fields.set(parts.field, completed);
    }
}

/// The picker's bindings, reached by bubbling from the focused field, which
/// has typed what it took. A list step is applied here rather than through
/// [`Command`], so a step that moved nothing can bubble on.
pub(crate) fn handle_key(
    mut input: On<FocusedInput<KeyboardInput>>,
    held: HeldModifiers,
    pickers: Query<&Keys, Without<ComputedDisabled>>,
    mut access: PickerAccess,
) {
    let picker = input.focused_entity;
    let Ok(keys) = pickers.get(picker) else {
        return;
    };
    let Some(action) = first_bound(&keys.0, &input.input, held.get()) else {
        return;
    };
    if action.is_list_step() {
        if access.step_cursor(picker, action) {
            input.propagate(false);
        }
        return;
    }
    // One Enter chooses once, however long the key is held.
    if action == Action::Enter && input.input.repeat {
        input.propagate(false);
        return;
    }
    if !access.would_act(picker, action) {
        return;
    }
    input.propagate(false);
    access.commands.trigger(Command {
        entity: picker,
        action,
    });
}

/// A press on the picker or its list focuses the field, unless the press
/// walk from the picker would stop at a `PressFocusDisabled` before any
/// `TabIndex` or `ModalOpen`; a press on the field is `press_focus`'s.
pub(crate) fn handle_press(
    press: On<PointerPress>,
    pickers: Query<&Parts>,
    parents: Query<&ChildOf>,
    walk: FocusWalk,
    mut focus: ResMut<InputFocus>,
) {
    // Observed on the picker and on its list, whose parent is the picker.
    let picker = if pickers.contains(press.entity) {
        press.entity
    } else {
        parents
            .get(press.entity)
            .map_or(press.entity, ChildOf::parent)
    };
    let Ok(parts) = pickers.get(picker) else {
        return;
    };
    if !matches!(walk.stop(picker), WalkStop::Refused) {
        focus.set(parts.field, FocusCause::Pressed);
    }
}

/// A primary double click on a row is `Enter` on it.
pub(crate) fn handle_click(
    click: On<PointerClick>,
    lists: Query<&ChildOf, With<List>>,
    mut commands: Commands,
) {
    if click.button != PointerButton::Primary || click.count < DOUBLE_CLICK {
        return;
    }
    if let Ok(child_of) = lists.get(click.entity) {
        commands.trigger(Command {
            entity: child_of.parent(),
            action: Action::Enter,
        });
    }
}
