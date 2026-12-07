//! Standard-widget behavior tests, fully headless.

use bevy_app::App;
use bevy_ecs::prelude::{ChildOf, On, ResMut, Resource};
use bevy_input::keyboard::Key;
use bevy_input_focus::tab_navigation::TabIndex;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::render::{CorePlugin, TerminalCamera};
use plurimus::terminal::TerminalSize;
use plurimus::testing::{
    character, release_at, set_focus, write_key, write_move_to, write_press_at,
};
use plurimus::ui::{Checked, Hovered, ValueChange};
use plurimus::widget::{UiArea, UiWidget};
use plurimus::widgets::{
    Checkbox, RadioButton, RadioGroup, Slider, SliderRange, SliderStep, SliderValue, WidgetsPlugin,
    checkbox_self_update, radio_self_update, slider_self_update,
};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, WidgetsPlugin));
    app.insert_resource(TerminalSize::new(30, 8));
    app.world_mut().spawn(TerminalCamera::default());
    app
}

#[derive(Resource, Default)]
struct LastChange(Option<(f32, bool)>);

#[test]
fn slider_steps_seeks_and_scrubs() {
    let mut app = app();
    app.init_resource::<LastChange>();
    let slider = app
        .world_mut()
        .spawn((
            UiWidget::new(Paragraph::new("track")),
            UiArea::Fixed(Rect::new(2, 2, 11, 1)),
            Slider::default(),
            SliderRange::new(0.0, 100.0),
            SliderValue(50.0),
            SliderStep(10.0),
            Hovered::default(),
            TabIndex(0),
        ))
        .id();
    app.world_mut()
        .entity_mut(slider)
        .observe(slider_self_update);
    app.world_mut().entity_mut(slider).observe(
        |on: On<ValueChange<f32>>, mut last: ResMut<LastChange>| {
            last.0 = Some((on.value, on.is_final));
        },
    );
    set_focus(&mut app, slider);

    write_key(&mut app, Key::ArrowRight);
    app.update();
    assert_eq!(app.world().resource::<LastChange>().0, Some((60.0, true)));
    assert!((app.world().get::<SliderValue>(slider).unwrap().0 - 60.0).abs() < f32::EPSILON);

    write_press_at(&mut app, 2, 2);
    app.update();
    assert_eq!(app.world().resource::<LastChange>().0, Some((0.0, false)));

    write_move_to(&mut app, 7, 2);
    app.update();
    assert_eq!(app.world().resource::<LastChange>().0, Some((50.0, false)));

    release_at(&mut app, 12, 2);
    assert_eq!(app.world().resource::<LastChange>().0, Some((100.0, true)));
    assert!((app.world().get::<SliderValue>(slider).unwrap().0 - 100.0).abs() < f32::EPSILON);
}

#[test]
fn slider_scrub_holds_capture_outside_the_track() {
    let mut app = app();
    app.init_resource::<LastChange>();
    let slider = app
        .world_mut()
        .spawn((
            UiWidget::new(Paragraph::new("track")),
            UiArea::Fixed(Rect::new(2, 2, 11, 1)),
            Slider::default(),
            SliderRange::new(0.0, 100.0),
            SliderValue(50.0),
            Hovered::default(),
        ))
        .id();
    app.world_mut().entity_mut(slider).observe(
        |on: On<ValueChange<f32>>, mut last: ResMut<LastChange>| {
            last.0 = Some((on.value, on.is_final));
        },
    );

    write_press_at(&mut app, 2, 2);
    app.update();
    assert_eq!(app.world().resource::<LastChange>().0, Some((0.0, false)));

    write_move_to(&mut app, 25, 6);
    app.update();
    assert_eq!(app.world().resource::<LastChange>().0, Some((100.0, false)));
}

#[test]
fn checkbox_toggles_via_self_update() {
    let mut app = app();
    let checkbox = app
        .world_mut()
        .spawn((
            UiWidget::new(Paragraph::new("[ ]")),
            UiArea::Fixed(Rect::new(1, 1, 5, 1)),
            Checkbox,
            Hovered::default(),
            TabIndex(0),
        ))
        .id();
    app.world_mut()
        .entity_mut(checkbox)
        .observe(checkbox_self_update);

    write_press_at(&mut app, 2, 1);
    app.update();
    release_at(&mut app, 2, 1);
    assert!(app.world().get::<Checked>(checkbox).is_some());

    set_focus(&mut app, checkbox);
    write_key(&mut app, character(' '));
    app.update();
    app.update();
    assert!(app.world().get::<Checked>(checkbox).is_none());
}

#[test]
fn radio_group_selects_exclusively() {
    let mut app = app();
    let group = app.world_mut().spawn(RadioGroup).id();
    let first = app
        .world_mut()
        .spawn((
            UiWidget::new(Paragraph::new("(x) a")),
            UiArea::Fixed(Rect::new(1, 1, 6, 1)),
            RadioButton,
            Checked,
            Hovered::default(),
            ChildOf(group),
        ))
        .id();
    let second = app
        .world_mut()
        .spawn((
            UiWidget::new(Paragraph::new("( ) b")),
            UiArea::Fixed(Rect::new(1, 2, 6, 1)),
            RadioButton,
            Hovered::default(),
            ChildOf(group),
        ))
        .id();
    app.world_mut().entity_mut(group).observe(radio_self_update);

    write_press_at(&mut app, 2, 2);
    app.update();
    release_at(&mut app, 2, 2);

    assert!(app.world().get::<Checked>(second).is_some());
    assert!(app.world().get::<Checked>(first).is_none());
}
