//! `TerminalPlugins` assembles a working app from whatever features are on.

#![cfg(feature = "ui")]

use bevy_app::App;
use bevy_ui::Node;
use bevy_ui::widget::Text;
use plurimus::TerminalPlugins;
use plurimus::ratatui_core::layout::Rect;
use plurimus::render::TerminalCamera;
use plurimus::terminal::TerminalSize;
use plurimus::testing::composed_frame;
use plurimus::widget::UiArea;
use plurimus::widgets::button;

#[test]
fn the_group_draws_widgets_and_nodes_with_no_backend() {
    let mut app = App::new();
    app.add_plugins(TerminalPlugins);
    app.insert_resource(TerminalSize::new(12, 2));
    app.world_mut().spawn(TerminalCamera::default());
    app.world_mut()
        .spawn((button("go"), UiArea::Fixed(Rect::new(0, 0, 6, 1))));
    app.world_mut().spawn((
        Node {
            top: bevy_ui::Val::Px(1.0),
            position_type: bevy_ui::PositionType::Absolute,
            ..Node::default()
        },
        Text::new("node"),
    ));
    app.update();
    app.update();

    let frame = composed_frame(&app);
    let rows: Vec<&str> = frame.lines().collect();
    assert!(rows[0].contains("go"), "the button draws:\n{frame}");
    assert!(rows[1].contains("node"), "the node draws:\n{frame}");
}
