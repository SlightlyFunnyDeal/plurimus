//! Upstream `ScrollArea`s on `bevy_ui` nodes, fed by the terminal's wheel.

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{ChildOf, On, ResMut, Resource};
use bevy_math::Vec2;
use bevy_ui::widget::Text;
use bevy_ui::{FlexDirection, Node, Overflow, ScrollPosition, Val};
use plurimus::bevy_camera::{Camera, ClearColorConfig};
use plurimus::bevy_picking::Pickable;
use plurimus::bevy_ui_widgets::ScrollArea as NodeScrollArea;
use plurimus::ratatui_core::layout::{Position, Rect, Size};
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::render::{CorePlugin, TerminalCamera};
use plurimus::terminal::TerminalSize;
use plurimus::testing::scroll_at;
use plurimus::ui::modal::{DismissCause, ModalDismiss, ModalOpen};
use plurimus::ui::node::NodePlugin;
use plurimus::ui::scroll::{ScrollArea, ScrollOffset};
use plurimus::widget::{UiArea, UiCamera, UiWidget};
use plurimus::widgets::WidgetsPlugin;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, NodePlugin, WidgetsPlugin));
    app.insert_resource(TerminalSize::new(8, 3));
    app.world_mut().spawn(TerminalCamera::default());
    app
}

/// A scroll area of `size` cells, with no children yet.
fn scroll_node(app: &mut App, overflow: Overflow, size: (f32, f32)) -> Entity {
    app.world_mut()
        .spawn((
            Node {
                width: Val::Px(size.0),
                height: Val::Px(size.1),
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                overflow,
                ..Node::default()
            },
            NodeScrollArea,
        ))
        .id()
}

/// Appends `count` one-cell rows, enough of them to overflow `parent`.
fn add_rows(app: &mut App, parent: Entity, count: usize) {
    for row in 0..count {
        app.world_mut().spawn((
            Node {
                height: Val::Px(1.0),
                flex_shrink: 0.0,
                ..Node::default()
            },
            Text::from(format!("r{row}")),
            ChildOf(parent),
        ));
    }
}

fn spawn_node(app: &mut App, overflow: Overflow, size: (f32, f32)) -> Entity {
    let node = scroll_node(app, overflow, size);
    add_rows(app, node, 5);
    node
}

fn scrolled(app: &App, node: Entity) -> Vec2 {
    app.world().get::<ScrollPosition>(node).unwrap().0
}

fn settle(app: &mut App) {
    app.update();
    app.update();
}

#[test]
fn a_tick_scrolls_one_row_and_clamps_at_the_end() {
    let mut app = app();
    let node = spawn_node(&mut app, Overflow::scroll_y(), (8.0, 3.0));
    settle(&mut app);

    scroll_at(&mut app, 2, 1, 1);
    assert_eq!(scrolled(&app, node).y, 1.0);
    scroll_at(&mut app, 2, 1, 1);
    scroll_at(&mut app, 2, 1, 1);
    assert_eq!(scrolled(&app, node).y, 2.0, "five rows in three");
    scroll_at(&mut app, 2, 1, -1);
    assert_eq!(scrolled(&app, node).y, 1.0);
}

#[test]
fn a_widget_stacked_over_a_node_takes_the_tick_alone() {
    let mut app = app();
    let node = spawn_node(&mut app, Overflow::scroll_y(), (8.0, 3.0));
    let widget = app
        .world_mut()
        .spawn((
            UiWidget::new(Paragraph::new("over")),
            UiArea::Fixed(Rect::new(0, 0, 8, 3)),
            ScrollArea::new(Size::new(8, 30)),
        ))
        .id();
    settle(&mut app);

    scroll_at(&mut app, 2, 1, 1);

    assert_eq!(
        app.world().get::<ScrollOffset>(widget).unwrap().0,
        Position::new(0, 1)
    );
    assert_eq!(scrolled(&app, node), Vec2::ZERO, "the later root is over");
}

#[test]
fn a_node_stacked_over_a_receptive_widget_takes_the_tick_alone() {
    let mut app = app();
    let widget = app
        .world_mut()
        .spawn((
            UiWidget::new(Paragraph::new("under")),
            UiArea::Fixed(Rect::new(0, 0, 8, 3)),
            ScrollArea::new(Size::new(8, 30)),
        ))
        .id();
    let node = spawn_node(&mut app, Overflow::scroll_y(), (8.0, 3.0));
    settle(&mut app);

    scroll_at(&mut app, 2, 1, 1);

    assert_eq!(scrolled(&app, node).y, 1.0);
    assert_eq!(
        app.world().get::<ScrollOffset>(widget).unwrap().0,
        Position::new(0, 0),
        "the node blocks the widget beneath it"
    );
}

#[test]
fn a_tick_over_a_receptive_widgets_own_label_scrolls_the_widget() {
    let mut app = app();
    let widget = app
        .world_mut()
        .spawn((
            Node {
                width: Val::Px(8.0),
                height: Val::Px(3.0),
                ..Node::default()
            },
            UiWidget::new(Paragraph::new("")),
            UiArea::Fixed(Rect::new(0, 0, 8, 3)),
            ScrollArea::new(Size::new(8, 30)),
        ))
        .id();
    app.world_mut()
        .spawn((Text::from("label"), ChildOf(widget)));
    settle(&mut app);

    scroll_at(&mut app, 2, 0, 1);

    assert_eq!(
        app.world().get::<ScrollOffset>(widget).unwrap().0,
        Position::new(0, 1)
    );
}

/// An open overlay over `area`, itself a node, as a form built of nodes is.
fn overlay(app: &mut App, area: Rect) -> Entity {
    app.world_mut()
        .spawn((
            Node {
                width: Val::Px(f32::from(area.width)),
                height: Val::Px(f32::from(area.height)),
                ..Node::default()
            },
            ModalOpen,
            UiWidget::default(),
            UiArea::Fixed(area),
        ))
        .id()
}

#[test]
fn a_tick_inside_an_open_overlay_scrolls_a_node_of_its_own_subtree() {
    let mut app = app();
    let root = overlay(&mut app, Rect::new(0, 0, 8, 3));
    let node = spawn_node(&mut app, Overflow::scroll_y(), (8.0, 3.0));
    app.world_mut().entity_mut(node).insert(ChildOf(root));
    settle(&mut app);

    scroll_at(&mut app, 2, 1, 1);

    assert_eq!(scrolled(&app, node).y, 1.0, "the overlay admits its own");
}

#[test]
fn a_tick_inside_an_open_overlay_moves_nothing_it_is_drawn_over() {
    let mut app = app();
    let node = spawn_node(&mut app, Overflow::scroll_y(), (8.0, 3.0));
    let widget = app
        .world_mut()
        .spawn((
            UiWidget::new(Paragraph::new("page")),
            UiArea::Fixed(Rect::new(0, 0, 8, 3)),
            ScrollArea::new(Size::new(8, 30)),
        ))
        .id();
    overlay(&mut app, Rect::new(0, 0, 8, 3));
    settle(&mut app);

    scroll_at(&mut app, 2, 1, 1);

    assert_eq!(scrolled(&app, node), Vec2::ZERO, "the node is beneath it");
    assert_eq!(
        app.world().get::<ScrollOffset>(widget).unwrap().0,
        Position::new(0, 0),
        "and so is the widget"
    );
}

#[derive(Resource, Default)]
struct Dismissals(Vec<DismissCause>);

fn log_dismissals(app: &mut App) {
    app.init_resource::<Dismissals>();
    app.add_observer(|dismiss: On<ModalDismiss>, mut log: ResMut<Dismissals>| {
        log.0.push(dismiss.cause);
    });
}

fn dismissals(app: &App) -> &[DismissCause] {
    &app.world().resource::<Dismissals>().0
}

/// A widget over `area` scrolling through `rows` rows.
fn scroll_widget(app: &mut App, area: Rect, rows: u16) -> Entity {
    app.world_mut()
        .spawn((
            UiWidget::new(Paragraph::new("page")),
            UiArea::Fixed(area),
            ScrollArea::new(Size::new(area.width, rows)),
        ))
        .id()
}

fn offset(app: &App, widget: Entity) -> Position {
    app.world().get::<ScrollOffset>(widget).unwrap().0
}

/// A node stacked above an open overlay and outside it, a toast or a status
/// bar, takes a tick without dismissing the overlay; beside it, a tick over
/// nothing does.
#[test]
fn a_tick_over_a_node_above_an_open_overlay_leaves_it_open() {
    let mut app = app();
    log_dismissals(&mut app);
    overlay(&mut app, Rect::new(0, 0, 4, 3));
    app.world_mut().spawn((
        Node {
            position_type: bevy_ui::PositionType::Absolute,
            left: Val::Px(4.0),
            width: Val::Px(2.0),
            height: Val::Px(3.0),
            ..Node::default()
        },
        Text::from("ok"),
    ));
    settle(&mut app);

    scroll_at(&mut app, 4, 1, 1);
    assert_eq!(dismissals(&app), &[] as &[DismissCause]);

    scroll_at(&mut app, 7, 1, 1);
    assert_eq!(dismissals(&app), &[DismissCause::Wheel], "nothing is there");
}

#[test]
fn a_tick_over_a_widget_above_an_open_overlay_scrolls_it() {
    let mut app = app();
    log_dismissals(&mut app);
    overlay(&mut app, Rect::new(0, 0, 4, 3));
    let above = scroll_widget(&mut app, Rect::new(4, 0, 2, 3), 30);
    let full = scroll_widget(&mut app, Rect::new(6, 0, 2, 3), 3);
    settle(&mut app);

    scroll_at(&mut app, 5, 1, 1);
    assert_eq!(offset(&app, above), Position::new(0, 1));

    scroll_at(&mut app, 7, 1, 1);
    assert_eq!(offset(&app, full), Position::new(0, 0), "it has no room");
    assert_eq!(
        dismissals(&app),
        &[] as &[DismissCause],
        "and both are above"
    );
}

/// A camera with a higher order draws over a lower one, so its widget takes
/// the tick even where the lower camera's widget is later in the stack.
#[test]
fn a_tick_goes_to_the_widget_on_the_camera_drawn_last() {
    let mut app = app();
    let top = app
        .world_mut()
        .spawn((
            TerminalCamera::default(),
            Camera {
                order: 1,
                clear_color: ClearColorConfig::None,
                ..Camera::default()
            },
        ))
        .id();
    let over = scroll_widget(&mut app, Rect::new(0, 0, 8, 3), 30);
    app.world_mut().entity_mut(over).insert(UiCamera(top));
    let under = scroll_widget(&mut app, Rect::new(0, 0, 8, 3), 30);
    settle(&mut app);

    scroll_at(&mut app, 2, 1, 1);

    assert_eq!(offset(&app, over), Position::new(0, 1));
    assert_eq!(offset(&app, under), Position::new(0, 0));
}

/// A `bevy_ui` node carrying `ModalOpen`, and no widget, confines a tick
/// by its laid-out rect: the scroll node it holds moves, and the one it is
/// drawn over does not.
#[test]
fn a_tick_inside_a_node_modal_scrolls_its_own_node_only() {
    let mut app = app();
    let beneath = spawn_node(&mut app, Overflow::scroll_y(), (8.0, 3.0));
    let root = app
        .world_mut()
        .spawn((
            Node {
                position_type: bevy_ui::PositionType::Absolute,
                width: Val::Px(8.0),
                height: Val::Px(3.0),
                ..Node::default()
            },
            ModalOpen,
        ))
        .id();
    let own = spawn_node(&mut app, Overflow::scroll_y(), (8.0, 3.0));
    app.world_mut().entity_mut(own).insert(ChildOf(root));
    settle(&mut app);

    scroll_at(&mut app, 2, 1, 1);

    assert_eq!(scrolled(&app, own).y, 1.0, "the modal admits its own");
    assert_eq!(scrolled(&app, beneath), Vec2::ZERO, "and covers the rest");
}

#[test]
fn an_open_plurimus_overlay_blocks_node_ticks_outside_it() {
    let mut app = app();
    let node = spawn_node(&mut app, Overflow::scroll_y(), (8.0, 3.0));
    overlay(&mut app, Rect::new(6, 2, 2, 1));
    settle(&mut app);

    scroll_at(&mut app, 2, 1, 1);

    assert_eq!(scrolled(&app, node), Vec2::ZERO);
}

/// A childless node covering the screen; a child of its own would be
/// picked in its place.
#[test]
fn a_pickable_ignore_node_lets_the_tick_through() {
    let mut app = app();
    let below = spawn_node(&mut app, Overflow::scroll_y(), (8.0, 3.0));
    let above = scroll_node(&mut app, Overflow::clip(), (8.0, 3.0));
    app.world_mut().entity_mut(above).insert(Pickable::IGNORE);
    settle(&mut app);

    scroll_at(&mut app, 2, 1, 1);

    assert_eq!(scrolled(&app, below).y, 1.0, "the cover is not picked");
}

#[test]
fn a_node_that_stops_being_a_scroll_area_stops_scrolling() {
    let mut app = app();
    let node = spawn_node(&mut app, Overflow::scroll_y(), (8.0, 3.0));
    settle(&mut app);
    app.world_mut().entity_mut(node).remove::<NodeScrollArea>();

    scroll_at(&mut app, 2, 1, 1);

    assert_eq!(scrolled(&app, node), Vec2::ZERO);
}

// The inner node is child 0 so it sits at the top-left, where the tick
// lands; the outer node's own rows follow and make it overflow too.
#[test]
fn a_nested_scroll_area_wins_over_its_ancestor() {
    let mut app = app();
    let outer = scroll_node(&mut app, Overflow::scroll_y(), (8.0, 3.0));
    let inner = scroll_node(&mut app, Overflow::scroll_y(), (4.0, 2.0));
    app.world_mut().entity_mut(inner).insert(ChildOf(outer));
    add_rows(&mut app, inner, 5);
    add_rows(&mut app, outer, 4);
    settle(&mut app);

    scroll_at(&mut app, 1, 0, 1);

    assert_eq!(scrolled(&app, inner).y, 1.0, "innermost consumes it");
    assert_eq!(scrolled(&app, outer), Vec2::ZERO);
}
