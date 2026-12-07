//! The path field as a text field: a paste, the clipboard keys, and the keys
//! the picker keeps from it.

use super::{
    app, character, field_of, path, press_key, press_key_with_ctrl, row_texts, scratch, send_paste,
    spawn_picker, spawn_picker_with, type_text,
};
use bevy_app::App;
use bevy_input::keyboard::Key;
use plurimus::terminal::LastCopied;
use plurimus::text::TextInputKeys;
use plurimus::ui::InteractionDisabled;
use plurimus::ui::keys::{Key as BoundKey, KeyBinding};
use plurimus::widgets::file_picker::{Action, Keys};

fn ctrl(app: &mut App, typed: char) {
    press_key_with_ctrl(app, character(typed));
}

fn last_copied(app: &App) -> Option<&str> {
    app.world().resource::<LastCopied>().0.as_deref()
}

#[test]
fn a_paste_lands_in_the_field_and_filters() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());

    send_paste(&mut app, "sub/in");

    assert_eq!(path(&app, entity), "sub/in");
    assert_eq!(row_texts(&app), ["inner.rs"]);
}

#[test]
fn a_disabled_picker_takes_no_paste() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker_with(&mut app, dir.path(), InteractionDisabled);

    send_paste(&mut app, "ab");

    assert_eq!(path(&app, entity), "");
}

#[test]
fn copy_sends_the_selection_and_paste_inserts_it() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    type_text(&mut app, "ab");

    ctrl(&mut app, 'a');
    ctrl(&mut app, 'c');
    assert_eq!(last_copied(&app), Some("ab"));
    assert_eq!(path(&app, entity), "ab");

    press_key(&mut app, Key::End);
    ctrl(&mut app, 'v');
    assert_eq!(path(&app, entity), "abab");
}

fn binds(keys: &TextInputKeys, key: BoundKey) -> bool {
    let binding = KeyBinding::from(key);
    keys.0.iter().any(|(bound, _)| *bound == binding)
}

#[test]
fn the_field_lacks_the_pickers_keys_and_follows_a_rebinding() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    let field = field_of(&app, entity);

    let keys = app.world().get::<TextInputKeys>(field).unwrap();
    assert!(!binds(keys, BoundKey::Enter), "{keys:?}");
    assert!(!binds(keys, BoundKey::ArrowLeft), "{keys:?}");
    assert!(binds(keys, BoundKey::Home), "{keys:?}");

    app.world_mut()
        .entity_mut(entity)
        .insert(Keys(vec![(BoundKey::Escape.into(), Action::Close)]));
    app.update();
    let keys = app.world().get::<TextInputKeys>(field).unwrap();
    assert!(binds(keys, BoundKey::ArrowLeft), "{keys:?}");

    type_text(&mut app, "ab");
    press_key(&mut app, Key::ArrowLeft);
    type_text(&mut app, "c");
    assert_eq!(
        path(&app, entity),
        "acb",
        "Left moves the caret once unbound"
    );
}
