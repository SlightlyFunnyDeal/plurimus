//! Keys and pointer: what each binding does, and what the picker emits.

use std::path::PathBuf;

use super::{
    Heard, character, click, command, cursor, directory, field_of, focused, list_of,
    listening_parent, path, press_key, press_key_with_ctrl, press_keys_in_one_frame, repeat_key,
    rows, scratch, set_path, spawn_picker, spawn_picker_with, type_text,
};
use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::hierarchy::{ChildOf, Children};
use bevy_ecs::prelude::{On, Query, ResMut, Resource, With};
use bevy_input::keyboard::Key;
use plurimus::bevy_input_focus::InputFocus;
use plurimus::bevy_input_focus::tab_navigation::TabIndex;
use plurimus::bevy_picking::events::PointerPress;
use plurimus::ui::modal::{DismissCause, ModalDismiss, ModalOpen};
use plurimus::ui::{InteractionDisabled, PressFocusDisabled, ValueChange};
use plurimus::widgets::file_picker::{Action, FilePicker, Floor, Look};

#[derive(Resource, Default)]
struct Chosen(Vec<(Entity, PathBuf)>);

#[derive(Resource, Default)]
struct Dismissed(Vec<(Entity, DismissCause)>);

fn logged_app() -> App {
    let mut app = super::app();
    app.init_resource::<Chosen>();
    app.init_resource::<Dismissed>();
    app.add_observer(
        |change: On<ValueChange<PathBuf>>, mut log: ResMut<Chosen>| {
            log.0.push((change.source, change.value.clone()));
        },
    );
    app.add_observer(|dismiss: On<ModalDismiss>, mut log: ResMut<Dismissed>| {
        log.0.push((dismiss.entity, dismiss.cause));
    });
    app
}

fn chosen(app: &App) -> &[(Entity, PathBuf)] {
    &app.world().resource::<Chosen>().0
}

#[test]
fn typing_filters_and_backspace_edits() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());

    type_text(&mut app, "b.");
    assert_eq!(rows(&app)[0], "> b.");
    assert_eq!(rows(&app)[1], "> b.txt");

    press_key(&mut app, Key::Backspace);
    assert_eq!(path(&app, entity), "b");
}

#[test]
fn up_and_down_wrap_at_the_ends() {
    let dir = scratch();
    let mut app = logged_app();
    let parent = listening_parent(&mut app);
    let entity = spawn_picker_with(&mut app, dir.path(), ChildOf(parent));
    let list = list_of(&app, entity);
    let children = app.world().get::<Children>(list).unwrap().to_vec();

    press_key(&mut app, Key::ArrowUp);
    press_key(&mut app, Key::ArrowUp);
    assert_eq!(cursor(&app, list), children.last().copied(), "Up wraps");
    press_key(&mut app, Key::ArrowDown);
    assert_eq!(cursor(&app, list), Some(children[0]), "Down wraps");
    assert_eq!(app.world().resource::<Heard>().0, [], "a wrap moved");
}

#[test]
fn enter_on_a_directory_descends() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());

    press_key(&mut app, Key::Enter);
    assert_eq!(path(&app, entity), "sub/");
    assert_eq!(rows(&app)[2], "> inner.rs");
    assert_eq!(chosen(&app), []);
}

#[test]
fn enter_on_a_file_chooses_it_once() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());
    type_text(&mut app, "b.");

    press_key(&mut app, Key::Enter);
    assert_eq!(chosen(&app), [(entity, dir.path().join("b.txt"))]);

    repeat_key(&mut app, Key::Enter);
    assert_eq!(chosen(&app).len(), 1, "a repeat emits nothing");
}

#[test]
fn complete_writes_the_cursor_entry_into_the_field() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());

    press_key(&mut app, Key::Tab);
    assert_eq!(path(&app, entity), "sub/");

    type_text(&mut app, "in");
    press_key(&mut app, Key::ArrowRight);
    assert_eq!(path(&app, entity), "sub/inner.rs");
    assert_eq!(chosen(&app), []);
}

#[test]
fn left_climbs_and_backspace_on_an_empty_filter_edits() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());
    press_key(&mut app, Key::Enter);
    assert_eq!(directory(&app, entity), dir.path().join("sub"));

    press_key(&mut app, Key::ArrowLeft);
    assert_eq!(directory(&app, entity), dir.path());
    assert_eq!(FilePicker::filter(path(&app, entity)), "");

    press_key(&mut app, Key::Enter);
    press_key(&mut app, Key::Backspace);
    assert_eq!(path(&app, entity), "sub");
    assert_eq!(directory(&app, entity), dir.path());
}

#[test]
fn enter_on_the_parent_row_climbs() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());

    press_key(&mut app, Key::ArrowUp);
    press_key(&mut app, Key::Enter);
    assert_eq!(directory(&app, entity), dir.path().parent().unwrap());
    assert_eq!(FilePicker::filter(path(&app, entity)), "");
    assert_eq!(chosen(&app), []);
}

#[test]
fn parent_climbs_above_the_base_and_stops_at_the_root() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());

    press_key(&mut app, Key::ArrowLeft);
    assert_eq!(directory(&app, entity), dir.path().parent().unwrap());

    set_path(&mut app, entity, "/x");
    press_key(&mut app, Key::ArrowLeft);
    assert_eq!(path(&app, entity), "/x", "nothing above the root");
}

#[test]
fn ctrl_dot_toggles_hidden_entries() {
    let dir = scratch();
    let mut app = logged_app();
    spawn_picker(&mut app, dir.path());

    press_key_with_ctrl(&mut app, character('h'));
    assert!(
        !rows(&app).iter().any(|row| row.contains(".hidden")),
        "Ctrl+H is unbound"
    );

    press_key_with_ctrl(&mut app, character('.'));
    assert!(rows(&app).iter().any(|row| row.contains(".hidden")));
    assert_eq!(rows(&app)[0], ">", "the chord did not type");

    press_key_with_ctrl(&mut app, character('.'));
    assert!(!rows(&app).iter().any(|row| row.contains(".hidden")));
}

#[test]
fn escape_dismisses_the_picker_as_a_modal() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());

    press_key(&mut app, Key::Escape);
    assert_eq!(
        app.world().resource::<Dismissed>().0,
        [(entity, DismissCause::Requested)]
    );
}

/// Global observers that clear focus on a press of a picker, as
/// `press_focus` does: enough that one would run after a global
/// `handle_press`, whatever order the hash map gives them.
const RIVAL_PRESS_OBSERVERS: usize = 64;

fn clear_focus_on_picker_presses(app: &mut App) {
    for _ in 0..RIVAL_PRESS_OBSERVERS {
        app.add_observer(
            |press: On<PointerPress>,
             pickers: Query<(), With<FilePicker>>,
             mut focus: ResMut<InputFocus>| {
                if pickers.contains(press.entity) {
                    focus.clear();
                }
            },
        );
    }
}

/// Clears focus, then presses the prompt's first cell.
fn press_the_prompt(app: &mut App) {
    app.world_mut().resource_mut::<InputFocus>().clear();
    app.update();
    assert_eq!(focused(app), None);
    click(app, 1, 0);
}

#[test]
fn pressing_the_prompt_focuses_the_field() {
    let dir = scratch();
    let mut app = logged_app();
    clear_focus_on_picker_presses(&mut app);
    let entity = spawn_picker(&mut app, dir.path());

    press_the_prompt(&mut app);
    assert_eq!(focused(&app), Some(field_of(&app, entity)));
}

#[test]
fn a_press_focus_disabled_picker_keeps_focus_off_the_field() {
    let dir = scratch();
    let mut app = logged_app();
    spawn_picker_with(&mut app, dir.path(), PressFocusDisabled);

    press_the_prompt(&mut app);
    assert_eq!(focused(&app), None);
}

#[test]
fn a_press_focus_disabled_ancestor_keeps_focus_off_the_field() {
    let dir = scratch();
    let mut app = logged_app();
    let ancestor = app.world_mut().spawn(PressFocusDisabled).id();
    spawn_picker_with(&mut app, dir.path(), ChildOf(ancestor));

    press_the_prompt(&mut app);
    assert_eq!(focused(&app), None);
}

#[test]
fn a_tab_stop_or_modal_between_picker_and_disabled_ancestor_still_focuses() {
    let dir = scratch();
    let mut app = logged_app();
    let ancestor = app.world_mut().spawn(PressFocusDisabled).id();
    let container = app.world_mut().spawn((TabIndex(0), ChildOf(ancestor))).id();
    let inner_picker = spawn_picker_with(&mut app, dir.path(), ChildOf(container));
    press_the_prompt(&mut app);
    assert_eq!(focused(&app), Some(field_of(&app, inner_picker)));

    app.world_mut().entity_mut(inner_picker).despawn();
    let modal_picker = spawn_picker_with(&mut app, dir.path(), (ModalOpen, ChildOf(ancestor)));
    press_the_prompt(&mut app);
    assert_eq!(focused(&app), Some(field_of(&app, modal_picker)));
}

#[test]
fn a_command_from_outside_enters_like_the_key() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());

    command(&mut app, entity, Action::Enter);
    assert_eq!(path(&app, entity), "sub/", "the cursor's directory");

    command(&mut app, entity, Action::Enter);
    assert_eq!(chosen(&app), [(entity, dir.path().join("sub/inner.rs"))]);
}

#[test]
fn a_disabled_picker_ignores_a_command() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker_with(&mut app, dir.path(), InteractionDisabled);

    command(&mut app, entity, Action::Enter);

    assert_eq!(path(&app, entity), "");
    assert_eq!(chosen(&app), []);
}

#[test]
fn a_click_moves_the_cursor_and_a_double_click_chooses() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());
    let list = list_of(&app, entity);
    let children = app.world().get::<Children>(list).unwrap().to_vec();

    click(&mut app, 3, 4);
    assert_eq!(cursor(&app, list), Some(children[3]));
    assert!(chosen(&app).is_empty(), "one click chooses nothing");
    assert_eq!(focused(&app), Some(field_of(&app, entity)), "focus stays");

    click(&mut app, 3, 4);
    assert_eq!(chosen(&app), [(entity, dir.path().join("a.txt"))]);
}

fn has_new(app: &App) -> bool {
    rows(app).iter().any(|row| row.ends_with("new"))
}

fn accept_new(app: &mut App, entity: Entity) {
    app.world_mut()
        .entity_mut(entity)
        .insert(Look::default().with_accepts_new(true));
    app.update();
}

#[test]
fn typed_row_follows_the_matches_and_a_partial_match_still_opens() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());
    accept_new(&mut app, entity);
    type_text(&mut app, "a");
    assert_eq!(rows(&app)[1], "> a.txt");
    assert!(rows(&app)[3].starts_with("  a") && rows(&app)[3].ends_with("new"));

    press_key(&mut app, Key::Enter);
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::Enter);
    assert_eq!(
        chosen(&app),
        [
            (entity, dir.path().join("a.txt")),
            (entity, dir.path().join("a"))
        ]
    );
}

#[test]
fn an_unmatched_name_is_chosen_with_one_enter() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());
    accept_new(&mut app, entity);
    type_text(&mut app, "plan");

    press_key(&mut app, Key::Enter);
    assert_eq!(chosen(&app), [(entity, dir.path().join("plan"))]);
}

#[test]
fn an_exact_existing_name_offers_no_typed_row() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());
    accept_new(&mut app, entity);
    type_text(&mut app, "b.txt");

    assert_eq!(rows(&app)[1], "> b.txt");
    assert!(!has_new(&app), "{:?}", rows(&app));
}

#[test]
fn without_accepts_new_an_unmatched_name_chooses_nothing() {
    let dir = scratch();
    let mut app = logged_app();
    spawn_picker(&mut app, dir.path());
    type_text(&mut app, "plan");

    assert_eq!(rows(&app)[1], "no match");
    press_key(&mut app, Key::Enter);
    assert_eq!(chosen(&app), []);
}

#[test]
fn only_one_listed_extension_is_appended_and_only_to_a_bare_name() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());
    let look = Look::default().with_accepts_new(true);
    app.world_mut()
        .entity_mut(entity)
        .insert(look.clone().with_extensions(["toml"]));
    set_path(&mut app, entity, "notes.md");
    press_key(&mut app, Key::Enter);

    app.world_mut()
        .entity_mut(entity)
        .insert(look.with_extensions(["toml", "txt"]));
    set_path(&mut app, entity, "notes");
    press_key(&mut app, Key::Enter);

    assert_eq!(
        chosen(&app),
        [
            (entity, dir.path().join("notes.md")),
            (entity, dir.path().join("notes"))
        ]
    );
}

#[test]
fn a_filter_and_enter_in_one_frame_choose_the_filtered_row() {
    let dir = scratch();
    let mut app = logged_app();
    let entity = spawn_picker(&mut app, dir.path());

    press_keys_in_one_frame(&mut app, &[character('a'), Key::Enter]);
    assert_eq!(chosen(&app), [(entity, dir.path().join("a.txt"))]);
}

#[test]
fn keys_with_nothing_to_do_leave_the_picker() {
    let dir = scratch();
    let mut app = logged_app();
    let parent = listening_parent(&mut app);
    let floor = Floor(Some(dir.path().to_owned()));
    let entity = spawn_picker_with(&mut app, dir.path(), (ChildOf(parent), floor));

    press_key(&mut app, Key::ArrowLeft);
    type_text(&mut app, "plan");
    press_key(&mut app, Key::Tab);
    press_key(&mut app, Key::Enter);

    let heard = &app.world().resource::<Heard>().0;
    assert_eq!(heard, &[Key::ArrowLeft, Key::Tab, Key::Enter]);
    assert_eq!(path(&app, entity), "plan");
    assert_eq!(chosen(&app), []);
}

#[test]
fn keys_that_act_stay_in_the_picker() {
    let dir = scratch();
    let mut app = logged_app();
    let parent = listening_parent(&mut app);
    spawn_picker_with(&mut app, dir.path(), ChildOf(parent));

    press_key(&mut app, Key::Tab);
    press_key(&mut app, Key::ArrowLeft);
    press_key(&mut app, Key::Enter);
    assert_eq!(app.world().resource::<Heard>().0, []);
}
