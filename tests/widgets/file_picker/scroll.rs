//! Scrolling: where a listing taller than the list opens.

use super::{
    DEEP_FILES, app, character, list_of, press_key, row_texts, rows, spawn_picker, tall_scratch,
};
use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::hierarchy::ChildOf;
use bevy_input::keyboard::Key;
use plurimus::ratatui_core::layout::Position;
use plurimus::ui::scroll::ScrollOffset;
use plurimus::widget::{Hidden, Propagate};

/// A picker over `deep/` with the cursor on its last row, so the list is
/// scrolled as far as it goes: the cursor opens on the row after `..`, and
/// one more Down would wrap it to the top.
fn scrolled_picker(app: &mut App, dir: &tempfile::TempDir) -> Entity {
    let picker = spawn_picker(app, &dir.path().join("deep"));
    for _ in 1..DEEP_FILES {
        press_key(app, Key::ArrowDown);
    }
    let list = list_of(app, picker);
    assert_ne!(offset(app, list), Position::ORIGIN);
    list
}

fn offset(app: &App, list: Entity) -> Position {
    app.world().get::<ScrollOffset>(list).unwrap().0
}

/// The first two list rows' labels, without the scrollbar in the last column.
fn top_rows(app: &App) -> Vec<String> {
    row_texts(app)
        .iter()
        .take(2)
        .filter_map(|row| row.split_whitespace().next().map(str::to_owned))
        .collect()
}

/// `.` keeps `..`, so the cursor opens on the second row; on the first, the
/// engine's reveal alone would bring a stale scroll back to the top.
#[test]
fn a_filtered_listing_opens_at_its_top() {
    let dir = tall_scratch();
    let mut app = app();
    let list = scrolled_picker(&mut app, &dir);

    press_key(&mut app, character('.'));

    assert_eq!(offset(&app, list), Position::ORIGIN);
    assert_eq!(top_rows(&app), ["../", "p00.txt"]);
}

/// Up from the last row, so the cursor sits inside the scrolled view: a
/// reveal from the top would then land on another offset.
const STEPS_BACK: usize = 2;

#[test]
fn a_picker_shown_again_keeps_its_scroll() {
    let dir = tall_scratch();
    let mut app = app();
    let list = scrolled_picker(&mut app, &dir);
    let picker = app.world().get::<ChildOf>(list).unwrap().parent();
    for _ in 0..STEPS_BACK {
        press_key(&mut app, Key::ArrowUp);
    }
    let scrolled = offset(&app, list);
    assert_ne!(scrolled, Position::ORIGIN);

    app.world_mut().entity_mut(picker).insert(Propagate(Hidden));
    app.update();
    assert!(!rows(&app).iter().any(|row| row.contains(".txt")));
    app.world_mut()
        .entity_mut(picker)
        .remove::<Propagate<Hidden>>();
    app.update();

    assert_eq!(offset(&app, list), scrolled);
    let cursor_row = format!("> p{:02}.txt", DEEP_FILES - 1 - STEPS_BACK);
    assert!(rows(&app).iter().any(|row| row.starts_with(&cursor_row)));
}
