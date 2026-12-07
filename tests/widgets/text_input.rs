//! Single-line text input editing flows, fully headless.

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{ChildOf, On, ResMut, Resource};
use bevy_input::keyboard::Key;
use plurimus::input::KeyModifiers;
use plurimus::ratatui_core::layout::Rect;
use plurimus::render::{CorePlugin, TerminalCamera};
use plurimus::terminal::TerminalSize;
use plurimus::testing::{
    character, press_key, press_key_with, repeat_key, send_paste, set_focus, write_paste,
};
use plurimus::text::{Submit, TextInput, TextInputAction, TextInputKeys, text_field};
use plurimus::ui::ValueChange;
use plurimus::ui::keys::KeyBinding;
use plurimus::widget::UiArea;
use plurimus::widgets::WidgetsPlugin;

#[derive(Resource, Default)]
struct Edits(Vec<(String, bool)>);

#[derive(Resource, Default)]
struct Submits(Vec<String>);

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, WidgetsPlugin));
    app.insert_resource(TerminalSize::new(6, 1));
    app.init_resource::<Edits>();
    app.init_resource::<Submits>();
    app.add_observer(|change: On<ValueChange<String>>, mut log: ResMut<Edits>| {
        log.0.push((change.value.clone(), change.is_final));
    });
    app.add_observer(|submit: On<Submit>, mut log: ResMut<Submits>| {
        log.0.push(submit.value.clone());
    });
    app.world_mut().spawn(TerminalCamera::default());
    app
}

fn spawn_field(app: &mut App, value: &str) -> Entity {
    let world = app.world_mut();
    let field = world
        .spawn((text_field(value), UiArea::Fixed(Rect::new(0, 0, 6, 1))))
        .id();
    set_focus(app, field);
    field
}

fn value_of(app: &App, field: Entity) -> String {
    app.world()
        .get::<TextInput>(field)
        .unwrap()
        .value()
        .to_owned()
}

#[test]
fn typing_edits_and_notifies() {
    let mut app = app();
    let field = spawn_field(&mut app, "");

    press_key(&mut app, character('h'));
    press_key(&mut app, character('i'));

    assert_eq!(value_of(&app, field), "hi");
    assert_eq!(
        app.world().resource::<Edits>().0,
        [("h".to_owned(), false), ("hi".to_owned(), false)]
    );
}

#[test]
fn movement_and_deletion_edit_at_the_cursor() {
    let mut app = app();
    let field = spawn_field(&mut app, "hi");

    press_key(&mut app, Key::ArrowLeft);
    press_key(&mut app, Key::Backspace);
    assert_eq!(value_of(&app, field), "i");

    press_key(&mut app, Key::Delete);
    assert_eq!(value_of(&app, field), "");

    press_key(&mut app, Key::Backspace);
    assert_eq!(value_of(&app, field), "");
    assert_eq!(app.world().resource::<Edits>().0.len(), 2);
}

// The pair a form reads: what the value is, and whether the user committed
// it or just walked away.
#[test]
fn enter_and_blur_both_emit_final_but_only_enter_submits() {
    let mut app = app();
    spawn_field(&mut app, "ok");

    press_key(&mut app, Key::Enter);
    assert_eq!(app.world().resource::<Edits>().0, [("ok".to_owned(), true)]);
    assert_eq!(app.world().resource::<Submits>().0, ["ok".to_owned()]);

    let other = app.world_mut().spawn(()).id();
    set_focus(&mut app, other);
    app.update();

    assert_eq!(
        app.world().resource::<Edits>().0,
        [("ok".to_owned(), true), ("ok".to_owned(), true)],
        "both report a final value"
    );
    assert_eq!(
        app.world().resource::<Submits>().0,
        ["ok".to_owned()],
        "losing focus commits nothing"
    );
}

// A terminal autorepeats a held key many times a second, and committing an
// entry that many times is never what leaning on Enter meant.
#[test]
fn holding_enter_submits_once() {
    let mut app = app();
    spawn_field(&mut app, "ok");

    press_key(&mut app, Key::Enter);
    repeat_key(&mut app, Key::Enter);
    repeat_key(&mut app, Key::Enter);

    assert_eq!(app.world().resource::<Submits>().0, ["ok".to_owned()]);
    assert_eq!(
        app.world().resource::<Edits>().0.len(),
        1,
        "and reports one final value, not one per repeat"
    );
}

#[test]
fn paste_inserts_without_control_chars() {
    let mut app = app();
    let field = spawn_field(&mut app, "");

    send_paste(&mut app, "wo\nrld");

    assert_eq!(value_of(&app, field), "world");
    assert_eq!(
        app.world().resource::<Edits>().0,
        [("world".to_owned(), false)]
    );
}

#[test]
fn paste_bubbles_from_a_focused_child() {
    let mut app = app();
    let field = spawn_field(&mut app, "");
    let child = app.world_mut().spawn(ChildOf(field)).id();
    set_focus(&mut app, child);

    send_paste(&mut app, "hi");

    assert_eq!(value_of(&app, field), "hi");
}

#[test]
fn each_paste_emits_its_own_change() {
    let mut app = app();
    let field = spawn_field(&mut app, "");

    write_paste(&mut app, "a");
    write_paste(&mut app, "b");
    app.update();

    assert_eq!(value_of(&app, field), "ab");
    assert_eq!(
        app.world().resource::<Edits>().0,
        [("a".to_owned(), false), ("ab".to_owned(), false)]
    );
}

#[test]
fn paste_without_focus_is_dropped() {
    let mut app = app();
    let field = app
        .world_mut()
        .spawn((text_field(""), UiArea::Fixed(Rect::new(0, 0, 6, 1))))
        .id();

    send_paste(&mut app, "hi");

    assert_eq!(value_of(&app, field), "");
    assert_eq!(app.world().resource::<Edits>().0, []);
}

// The whole table is one component, submit included, so a form that wants
// Enter for itself moves the field's submit to a chord.
#[test]
fn a_field_submitting_on_a_chord_leaves_enter_alone() {
    let mut app = app();
    let field = spawn_field(&mut app, "hi");
    app.world_mut()
        .entity_mut(field)
        .insert(TextInputKeys(vec![(
            KeyBinding::new(Key::Enter).with_ctrl(),
            TextInputAction::Submit,
        )]));

    press_key(&mut app, Key::Enter);
    assert!(
        app.world().resource::<Submits>().0.is_empty(),
        "bare Enter no longer submits"
    );
    assert_eq!(value_of(&app, field), "hi", "and types nothing");

    press_key_with(&mut app, Key::Enter, KeyModifiers::none().with_ctrl(true));
    assert_eq!(app.world().resource::<Submits>().0, vec!["hi".to_owned()]);
}

// An editing action rebound to a chord, and the key it replaced left to
// type itself.
#[test]
fn a_field_binds_an_edit_to_a_chord() {
    let mut app = app();
    let field = spawn_field(&mut app, "abc");
    app.world_mut()
        .entity_mut(field)
        .insert(TextInputKeys(vec![(
            KeyBinding::new(Key::Character("a".into())).with_ctrl(),
            TextInputAction::Home,
        )]));

    press_key_with(
        &mut app,
        character('a'),
        KeyModifiers::none().with_ctrl(true),
    );
    assert_eq!(cursor(&app, field), 0, "ctrl+a moves to the start");
    assert_eq!(value_of(&app, field), "abc", "and types nothing");

    press_key(&mut app, character('a'));
    assert_eq!(value_of(&app, field), "aabc", "a bare a still types");
}

fn cursor(app: &App, field: Entity) -> usize {
    app.world().get::<TextInput>(field).unwrap().cursor()
}
