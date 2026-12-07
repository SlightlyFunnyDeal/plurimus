//! The file picker: listing, keys and pointer, the field, the source seam,
//! hosting, and scroll.

mod field;
mod host;
mod keys;
mod listing;
mod scroll;
mod source;

use std::path::{Path, PathBuf};

use bevy_app::App;
use bevy_ecs::bundle::Bundle;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{On, ResMut, Resource};
use bevy_input::ButtonState;
use bevy_input::keyboard::{Key, KeyboardInput};
use plurimus::bevy_input_focus::{FocusedInput, InputFocus};
use plurimus::input::KeyModifiers;
use plurimus::ratatui_core::layout::Rect;
use plurimus::render::{CorePlugin, TerminalCamera};
use plurimus::terminal::TerminalSize;
use plurimus::testing::{press_key_with, set_focus, write_key};
use plurimus::text::TextInput;
use plurimus::widget::UiArea;
use plurimus::widgets::file_picker::{Action, Command, FilePicker, Parts, file_picker};
use plurimus::widgets::{ActiveDescendant, WidgetsPlugin};

pub(crate) use plurimus::testing::{
    character, click, composed_frame, composed_styled_frame, press_key, repeat_key, send_paste,
};

pub(crate) const COLS: u16 = 20;
pub(crate) const ROWS: u16 = 8;

pub(crate) fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, WidgetsPlugin));
    app.insert_resource(TerminalSize::new(COLS, ROWS));
    app.world_mut().spawn(TerminalCamera::default());
    app
}

/// A picker over `base` filling the terminal, focused, its parts spawned.
pub(crate) fn spawn_picker(app: &mut App, base: &Path) -> Entity {
    spawn_picker_with(app, base, ())
}

/// [`spawn_picker`] with `extra` on the picker from its first frame.
pub(crate) fn spawn_picker_with(app: &mut App, base: &Path, extra: impl Bundle) -> Entity {
    let picker = app
        .world_mut()
        .spawn((
            file_picker(base),
            UiArea::Fixed(Rect::new(0, 0, COLS, ROWS)),
            extra,
        ))
        .id();
    set_focus(app, picker);
    app.update();
    picker
}

/// The keys pressed that bubbled to a [`listening_parent`].
#[derive(Resource, Default)]
pub(crate) struct Heard(pub Vec<Key>);

/// An entity recording in [`Heard`] each key press that reaches it, to spawn
/// a picker under.
pub(crate) fn listening_parent(app: &mut App) -> Entity {
    app.init_resource::<Heard>();
    app.world_mut()
        .spawn_empty()
        .observe(
            |input: On<FocusedInput<KeyboardInput>>, mut heard: ResMut<Heard>| {
                if input.input.state == ButtonState::Pressed {
                    heard.0.push(input.input.logical_key.clone());
                }
            },
        )
        .id()
}

pub(crate) fn focused(app: &App) -> Option<Entity> {
    app.world().resource::<InputFocus>().get()
}

/// Replaces the field's text, caret at the end, as an app would.
pub(crate) fn set_path(app: &mut App, picker: Entity, path: &str) {
    let field = field_of(app, picker);
    app.world_mut()
        .entity_mut(field)
        .insert(TextInput::new(path));
    app.update();
}

/// Applies `action` to `picker` from outside, as a host would.
pub(crate) fn command(app: &mut App, picker: Entity, action: Action) {
    app.world_mut().trigger(Command {
        entity: picker,
        action,
    });
    app.update();
}

/// The field's text as typed.
pub(crate) fn path(app: &App, picker: Entity) -> &str {
    app.world()
        .get::<TextInput>(field_of(app, picker))
        .unwrap()
        .value()
}

/// The directory the picker lists.
pub(crate) fn directory(app: &App, picker: Entity) -> PathBuf {
    app.world()
        .get::<FilePicker>(picker)
        .unwrap()
        .directory(path(app, picker))
}

fn parts(app: &App, picker: Entity) -> Parts {
    *app.world()
        .get::<Parts>(picker)
        .expect("the picker spawned its parts")
}

pub(crate) fn prompt_of(app: &App, picker: Entity) -> Entity {
    parts(app, picker).prompt
}

pub(crate) fn field_of(app: &App, picker: Entity) -> Entity {
    parts(app, picker).field
}

pub(crate) fn cursor(app: &App, list: Entity) -> Option<Entity> {
    app.world().get::<ActiveDescendant>(list).unwrap().0
}

pub(crate) fn list_of(app: &App, picker: Entity) -> Entity {
    parts(app, picker).list
}

pub(crate) fn placeholder_of(app: &App, picker: Entity) -> Entity {
    parts(app, picker).placeholder
}

/// A scratch directory with `sub/`, `Zeta/`, `a.txt`, `b.txt`, `.hidden`.
pub(crate) fn scratch() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a scratch directory");
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::create_dir(dir.path().join("Zeta")).unwrap();
    std::fs::write(dir.path().join("sub").join("inner.rs"), "").unwrap();
    for name in ["a.txt", "b.txt", ".hidden"] {
        std::fs::write(dir.path().join(name), "").unwrap();
    }
    dir
}

/// The files in [`tall_scratch`]'s `deep/`: more than the list has rows.
pub(crate) const DEEP_FILES: usize = 12;
const SHALLOW_FILES: usize = 8;

/// A scratch directory taller than the list either way: `deep/` holding
/// `p00.txt` to `p11.txt`, beside `q0.txt` to `q7.txt`.
pub(crate) fn tall_scratch() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a scratch directory");
    let deep = dir.path().join("deep");
    std::fs::create_dir(&deep).unwrap();
    for index in 0..DEEP_FILES {
        std::fs::write(deep.join(format!("p{index:02}.txt")), "").unwrap();
    }
    for index in 0..SHALLOW_FILES {
        std::fs::write(dir.path().join(format!("q{index}.txt")), "").unwrap();
    }
    dir
}

/// Presses each key in turn, all landing in one frame, as a fast typist or a
/// macro can.
pub(crate) fn press_keys_in_one_frame(app: &mut App, keys: &[Key]) {
    for key in keys {
        write_key(app, key.clone());
    }
    app.update();
}

pub(crate) fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press_key(app, character(c));
    }
}

pub(crate) fn press_key_with_ctrl(app: &mut App, key: Key) {
    press_key_with(app, key, KeyModifiers::default().with_ctrl(true));
}

/// The frame's rows, trailing blanks trimmed.
pub(crate) fn rows(app: &App) -> Vec<String> {
    composed_frame(app)
        .lines()
        .map(|line| line.trim_end().to_owned())
        .collect()
}

/// The list's rows without the two-cell cursor gutter the list draws.
pub(crate) fn row_texts(app: &App) -> Vec<String> {
    rows(app)
        .into_iter()
        .skip(1)
        .filter(|row| !row.is_empty())
        .map(|row| row.chars().skip(2).collect())
        .collect()
}
