use crate::ui::style::{StateQuery, Stylable, StylistCache, UiTheme, observed};
use crate::widget::UiWidget;
use bevy_ecs::change_detection::{DetectChanges, Ref};
use bevy_ecs::prelude::{Added, Changed, Or, Query, Res};
use bevy_input_focus::InputFocus;
use ratatui_widgets::paragraph::Paragraph;

use super::parts::{Parts, Placeholder, Prompt};
use super::picker::{FilePicker, Look};

type Pickers<'w, 's> = Query<
    'w,
    's,
    (
        StateQuery<'static>,
        Ref<'static, Look>,
        &'static Parts,
        &'static mut StylistCache,
    ),
    Stylable<FilePicker>,
>;

/// Draws the prompt into its part, styled by the picker's state and
/// focused while the field is. A prompt a host took the widget from, or
/// exempted with `StylistDisabled`, is skipped.
pub(crate) fn style_prompts(
    theme: Res<UiTheme>,
    focus: Res<InputFocus>,
    mut pickers: Pickers,
    mut prompts: Query<&mut UiWidget, Stylable<Prompt>>,
) {
    for (state, look, parts, mut cache) in &mut pickers {
        // Before `redraws`, which records the draw as done.
        let Ok(mut widget) = prompts.get_mut(parts.prompt) else {
            continue;
        };
        let is_focused = focus.get() == Some(parts.field);
        let next = observed(state, &focus, 0).with_focused(is_focused);
        if !cache.redraws(next, theme.is_changed() || look.is_changed()) {
            continue;
        }
        let paragraph = Paragraph::new(look.prompt.clone()).style(next.style(&theme));
        *widget = UiWidget::new(paragraph);
    }
}

/// Draws the look's `no_match` into the placeholder part. A placeholder a
/// host took the widget from, or exempted with `StylistDisabled`, is
/// skipped.
pub(crate) fn word_placeholders(
    pickers: Query<(&Look, &Parts), Or<(Changed<Look>, Added<Parts>)>>,
    mut placeholders: Query<&mut UiWidget, Stylable<Placeholder>>,
) {
    for (look, parts) in &pickers {
        if let Ok(mut widget) = placeholders.get_mut(parts.placeholder) {
            *widget = UiWidget::new(Paragraph::new(look.no_match.clone()));
        }
    }
}
