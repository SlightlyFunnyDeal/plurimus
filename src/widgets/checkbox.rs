//! The checkbox, `bevy_ui_widgets`' own [`Checkbox`] drawn in cells.
//!
//! Upstream's observers emit [`ValueChange<bool>`](crate::ui::ValueChange)
//! carrying the negation of the current [`Checked`](crate::ui::Checked)
//! state rather than applying it, so an app can veto or transform the
//! toggle. Attach [`checkbox_self_update`](crate::widgets::checkbox_self_update) for
//! the uncontrolled behavior.

use crate::bevy_ui_widgets::Checkbox;
use crate::ratatui_core::text::Line;
use bevy_ecs::bundle::Bundle;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::Res;
use bevy_input_focus::InputFocus;
use bevy_input_focus::tab_navigation::TabIndex;

use crate::ui::Hovered;
use crate::ui::style::UiLabel;
use crate::ui::style::UiTheme;
use crate::ui::style::{LabeledQuery, StylistCache, restyle};
use crate::widget::UiWidget;
use crate::widgets::fitted::{FittedLabel, LabelFrame};

/// Spawn bundle for a standard checkbox: a tab stop emitting
/// [`ValueChange<bool>`](crate::ui::ValueChange).
///
/// A press on it focuses it whatever
/// [`PressFocusDisabled`](crate::ui::PressFocusDisabled) says, since
/// upstream's own press handler sets focus.
pub fn checkbox(label: impl Into<Line<'static>>) -> impl Bundle {
    (
        Checkbox,
        Hovered::default(),
        StylistCache::default(),
        UiLabel(label.into()),
        TabIndex(0),
        UiWidget::default(),
    )
}

pub(crate) fn style_checkboxes(
    theme: Res<UiTheme>,
    focus: Res<InputFocus>,
    mut boxes: LabeledQuery<Checkbox>,
) {
    restyle(
        &theme,
        theme.is_changed(),
        &focus,
        &mut boxes,
        |state, label, style| {
            let mark = if state.checked() { "[x] " } else { "[ ] " };
            let frame = LabelFrame {
                prefix: mark,
                ..LabelFrame::PLAIN
            };
            UiWidget::new(FittedLabel::new(label, style, frame, theme.overflow))
        },
    );
}
