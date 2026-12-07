//! The radio group is the tab stop: a press on an option focuses it, its
//! arrows move the check, and the checked option shows the group's focus.

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::ChildOf;
use bevy_input_focus::InputFocus;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::style::Modifier;
use plurimus::render::{CorePlugin, TerminalCamera};
use plurimus::terminal::TerminalSize;
use plurimus::testing::{click, composed_buffer};
use plurimus::ui::Checked;
use plurimus::widget::UiArea;
use plurimus::widgets::{WidgetsPlugin, radio, radio_group, radio_self_update};

const OPTIONS: u16 = 3;

struct Group {
    group: Entity,
    options: Vec<Entity>,
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, WidgetsPlugin));
    app.insert_resource(TerminalSize::new(20, 4));
    app.world_mut().spawn(TerminalCamera::default());
    app
}

fn spawn_group(app: &mut App) -> Group {
    let world = app.world_mut();
    let group = world
        .spawn((radio_group(), UiArea::Fixed(Rect::new(0, 0, 10, OPTIONS))))
        .observe(radio_self_update)
        .id();
    let options = (0..OPTIONS)
        .map(|row| {
            world
                .spawn((
                    radio("option"),
                    UiArea::Fixed(Rect::new(0, row, 10, 1)),
                    ChildOf(group),
                ))
                .id()
        })
        .collect();
    app.update();
    Group { group, options }
}

fn checked(app: &App, group: &Group) -> Option<usize> {
    group
        .options
        .iter()
        .position(|&option| app.world().entity(option).contains::<Checked>())
}

/// Whether the option drawn on `row` carries the stock theme's focus weight.
fn drawn_focused(app: &App, row: u16) -> bool {
    composed_buffer(app)
        .cell((0, row))
        .unwrap()
        .modifier
        .contains(Modifier::BOLD)
}

#[test]
fn a_press_on_an_option_checks_it_and_focuses_the_group() {
    let mut app = app();
    let group = spawn_group(&mut app);

    click(&mut app, 1, 1);

    assert_eq!(checked(&app, &group), Some(1));
    assert_eq!(
        app.world().resource::<InputFocus>().get(),
        Some(group.group)
    );
}

#[test]
fn the_checked_option_shows_the_groups_focus() {
    let mut app = app();
    let group = spawn_group(&mut app);
    click(&mut app, 1, 1);
    app.update();

    assert_eq!(checked(&app, &group), Some(1));
    assert!(drawn_focused(&app, 1));
    assert!(!drawn_focused(&app, 0), "only the checked one");

    app.world_mut().resource_mut::<InputFocus>().clear();
    app.update();
    assert!(!drawn_focused(&app, 1));
}
