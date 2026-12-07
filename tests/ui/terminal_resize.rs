//! A terminal resize, as a backend reports it, reaching what is laid out
//! against the terminal.

use bevy_app::App;
use plurimus::ratatui_core::layout::Rect;
use plurimus::render::{CorePlugin, TerminalCamera};
use plurimus::terminal::{TerminalResized, TerminalSize};
use plurimus::testing::composed_frame;
use plurimus::ui::{ComputedWidgetArea, UiPlugin};
use plurimus::widget::{UiArea, UiWidget};
use ratatui_widgets::paragraph::Paragraph;

#[test]
fn a_resize_reaches_a_filling_widget_and_the_frame() {
    let mut app = App::new();
    app.add_plugins((CorePlugin, UiPlugin));
    app.insert_resource(TerminalSize::new(20, 3));
    app.world_mut().spawn(TerminalCamera::default());
    let widget = app
        .world_mut()
        .spawn((UiWidget::new(Paragraph::new("w")), UiArea::Fill))
        .id();
    app.update();

    app.world_mut().write_message(TerminalResized::new(8, 2));
    app.update();

    assert_eq!(
        app.world().get::<ComputedWidgetArea>(widget).unwrap().0,
        Rect::new(0, 0, 8, 2)
    );
    assert_eq!(composed_frame(&app), "w       \n        ");
}
