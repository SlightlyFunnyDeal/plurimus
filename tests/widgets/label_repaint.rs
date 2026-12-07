//! An edited [`UiLabel`] repaints the widget drawing it. The cache compares
//! interaction state, which a label edit leaves untouched, so the stylists
//! read the label's own change tick.

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::bundle::Bundle;
use bevy_ecs::entity::Entity;
use plurimus::ratatui_core::layout::Rect;
use plurimus::render::{CorePlugin, TerminalCamera};
use plurimus::terminal::TerminalSize;
use plurimus::testing::{composed_frame, widget_content};
use plurimus::ui::style::UiLabel;
use plurimus::widget::UiArea;
use plurimus::widgets::{WidgetsPlugin, button, checkbox, pane, radio};

const AREA: Rect = Rect::new(0, 0, 12, 1);

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, WidgetsPlugin));
    app.insert_resource(TerminalSize::new(12, 1));
    app.world_mut().spawn(TerminalCamera::default());
    app
}

fn spawn(app: &mut App, widget: impl Bundle) -> Entity {
    app.world_mut().spawn((widget, UiArea::Fixed(AREA))).id()
}

fn repaints_on_relabel(app: &mut App, entity: Entity) -> bool {
    app.update();
    let before = widget_content(app, entity);

    app.world_mut()
        .entity_mut(entity)
        .insert(UiLabel("after".into()));
    app.update();

    !Arc::ptr_eq(&before, &widget_content(app, entity))
}

#[test]
fn a_labelled_widget_repaints_when_its_label_changes() {
    let cases: [(&str, fn(&mut App) -> Entity); 4] = [
        ("button", |app| spawn(app, button("before"))),
        ("pane", |app| spawn(app, pane("before"))),
        ("checkbox", |app| spawn(app, checkbox("before"))),
        ("radio", |app| spawn(app, radio("before"))),
    ];
    for (kind, spawn_widget) in cases {
        let mut app = app();
        let widget = spawn_widget(&mut app);

        assert!(repaints_on_relabel(&mut app, widget), "{kind}");
        let frame = composed_frame(&app);
        assert!(frame.contains("after"), "{kind}: {frame}");
    }
}

// The label tick is an extra reason to repaint, not a reason to repaint
// every frame - an untouched widget still costs a comparison.
#[test]
fn an_untouched_label_still_skips_the_rebuild() {
    let mut app = app();
    let button = spawn(&mut app, button("steady"));
    app.update();
    let before = widget_content(&app, button);

    app.update();

    assert!(Arc::ptr_eq(&before, &widget_content(&app, button)));
}
