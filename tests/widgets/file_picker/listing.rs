//! The listing: what a picker lists, and how the rows and field draw.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{
    app, composed_styled_frame, cursor, directory, field_of, focused, list_of, path,
    placeholder_of, prompt_of, row_texts, rows, scratch, set_path, spawn_picker, spawn_picker_with,
    type_text,
};
use bevy_ecs::hierarchy::Children;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::style::{Color, Style};
use plurimus::ratatui_core::text::Line;
use plurimus::ui::{ComputedDisabled, ComputedWidgetArea, InteractionDisabled};
use plurimus::widget::UiArea;
use plurimus::widget::UiWidget;
use plurimus::widgets::file_picker::{Decorator, FilePicker, Floor, Look, RowDecoration};
use plurimus::widgets::{ListBoxCursor, ListBoxSelectionMarker, ListBoxStripe};

#[test]
fn a_picker_spawned_into_a_running_app_lists() {
    let dir = scratch();
    let mut app = app();
    app.update();
    app.update();

    spawn_picker(&mut app, dir.path());

    assert_eq!(row_texts(&app), ["../", "sub/", "Zeta/", "a.txt", "b.txt"]);
}

#[test]
fn lists_directories_first_then_names_case_insensitively_without_hidden() {
    let dir = scratch();
    let mut app = app();
    spawn_picker(&mut app, dir.path());

    assert_eq!(rows(&app)[0], ">");
    assert_eq!(row_texts(&app), ["../", "sub/", "Zeta/", "a.txt", "b.txt"]);
}

#[test]
fn look_hidden_lists_dot_entries_dimmed() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    app.world_mut()
        .entity_mut(entity)
        .insert(Look::default().with_hidden(true));
    app.update();

    assert_eq!(
        row_texts(&app),
        ["../", "sub/", "Zeta/", ".hidden", "a.txt", "b.txt"]
    );
    let styled = composed_styled_frame(&app);
    assert!(styled.contains("mods:DIM"), "hidden row is dim: {styled}");
}

#[test]
fn extensions_list_matching_files_and_every_directory() {
    let dir = scratch();
    std::fs::write(dir.path().join("c.toml"), "").unwrap();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    assert_eq!(
        row_texts(&app),
        ["../", "sub/", "Zeta/", "a.txt", "b.txt", "c.toml"]
    );

    app.world_mut()
        .entity_mut(entity)
        .insert(Look::default().with_extensions(["TXT"]));
    app.update();
    assert_eq!(row_texts(&app), ["../", "sub/", "Zeta/", "a.txt", "b.txt"]);

    app.world_mut()
        .entity_mut(entity)
        .insert(Look::default().with_extensions(["toml"]));
    app.update();
    assert_eq!(row_texts(&app), ["../", "sub/", "Zeta/", "c.toml"]);
}

#[test]
fn set_path_relists_and_filters() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());

    set_path(&mut app, entity, "sub/");
    assert_eq!(row_texts(&app), ["../", "inner.rs"]);

    set_path(&mut app, entity, "b.");
    assert_eq!(row_texts(&app), ["b.txt"]);
    assert_eq!(directory(&app, entity), dir.path());
}

#[test]
fn matched_characters_are_lit() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    set_path(&mut app, entity, "at");

    assert_eq!(row_texts(&app), ["a.txt"]);
    let styled = composed_styled_frame(&app);
    assert!(styled.contains("mods:BOLD"), "hits are bold: {styled}");
}

#[test]
fn nothing_matching_draws_the_placeholder_without_cursor() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    set_path(&mut app, entity, "zzz");

    assert_eq!(rows(&app)[1], "no match", "no gutter without a cursor");
    let list = list_of(&app, entity);
    assert_eq!(cursor(&app, list), None);
}

#[test]
fn the_placeholder_draws_the_looks_words_and_follows_a_reworded_look() {
    let dir = scratch();
    let mut app = app();
    let look = Look::default().with_no_match("keine");
    let entity = spawn_picker_with(&mut app, dir.path(), look);
    set_path(&mut app, entity, "zzz");
    assert_eq!(rows(&app)[1], "keine");

    app.world_mut()
        .entity_mut(entity)
        .insert(Look::default().with_no_match("nada"));
    app.update();
    assert_eq!(rows(&app)[1], "nada");
}

#[test]
fn cursor_opens_after_the_parent_row_and_on_the_first_match() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    let list = list_of(&app, entity);
    let row = |app: &bevy_app::App, index: usize| app.world().get::<Children>(list).unwrap()[index];

    assert_eq!(cursor(&app, list), Some(row(&app, 1)));
    set_path(&mut app, entity, "t");
    assert_eq!(row_texts(&app), ["a.txt", "b.txt", "Zeta/"]);
    assert_eq!(cursor(&app, list), Some(row(&app, 0)));

    set_path(&mut app, entity, "Zeta/");
    assert_eq!(row_texts(&app), ["../"]);
    assert_eq!(cursor(&app, list), Some(row(&app, 0)));
}

#[test]
fn no_parent_row_at_the_root() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());

    set_path(&mut app, entity, "/");
    assert_ne!(row_texts(&app)[0], "../");
}

#[test]
fn unreadable_directory_lists_only_the_parent_and_keeps_the_field() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    set_path(&mut app, entity, "nope/");

    assert_eq!(row_texts(&app), ["../"]);
    assert_eq!(path(&app, entity), "nope/");
}

#[test]
fn floor_clamps_the_field_back() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    app.world_mut()
        .entity_mut(entity)
        .insert(Floor(Some(dir.path().to_owned())));
    app.update();
    set_path(&mut app, entity, "../");

    assert_eq!(directory(&app, entity), dir.path());
    assert_eq!(FilePicker::filter(path(&app, entity)), "");
    assert_eq!(row_texts(&app), ["sub/", "Zeta/", "a.txt", "b.txt"]);
}

#[test]
fn disabling_the_picker_disables_its_list() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    let list = list_of(&app, entity);
    app.world_mut()
        .entity_mut(entity)
        .insert(InteractionDisabled);
    app.update();
    assert!(app.world().get::<ComputedDisabled>(list).is_some());
    type_text(&mut app, "ab");
    assert_eq!(path(&app, entity), "");

    app.world_mut()
        .entity_mut(entity)
        .remove::<InteractionDisabled>();
    app.update();
    assert!(app.world().get::<ComputedDisabled>(list).is_none());
    type_text(&mut app, "ab");
    assert_eq!(path(&app, entity), "ab");
}

#[test]
fn focusing_the_picker_lands_on_its_field() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    let field = field_of(&app, entity);
    assert_eq!(focused(&app), Some(field));

    plurimus::testing::set_focus(&mut app, entity);
    app.update();
    assert_eq!(focused(&app), Some(field));
}

#[test]
fn field_shows_prompt_text_and_caret_while_focused() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    set_path(&mut app, entity, "b.");

    assert_eq!(rows(&app)[0], "> b.");
    let styled = composed_styled_frame(&app);
    let caret_row = styled.lines().nth(super::ROWS as usize + 1).unwrap();
    assert_ne!(
        &caret_row[4..5],
        &caret_row[3..4],
        "the caret cell is styled unlike the text before it: {styled}"
    );
}

#[test]
fn a_part_without_a_ui_area_is_the_hosts() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    let parts = [list_of(&app, entity), placeholder_of(&app, entity)];
    let hosts = ComputedWidgetArea(Rect::new(1, 1, 3, 3));
    for part in parts {
        app.world_mut()
            .entity_mut(part)
            .remove::<UiArea>()
            .insert(hosts);
    }

    app.world_mut()
        .entity_mut(entity)
        .insert(Look::default().with_prompt("abc> "));
    app.update();

    for part in parts {
        assert!(app.world().get::<UiArea>(part).is_none());
        assert_eq!(app.world().get::<ComputedWidgetArea>(part), Some(&hosts));
    }
}

#[test]
fn a_prompt_without_its_widget_leaves_the_row_to_the_field() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    let prompt = prompt_of(&app, entity);
    app.world_mut().entity_mut(prompt).remove::<UiWidget>();
    set_path(&mut app, entity, "b.");

    assert_eq!(rows(&app)[0], "  b.");
}

const BADGE: &str = "X";

#[test]
fn a_decorator_badges_files_and_leaves_directories_alone() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    let badge = Decorator(Box::new(|_: &Path| {
        RowDecoration::default().with_trailing(BADGE)
    }));
    app.world_mut().entity_mut(entity).insert(badge);
    app.update();

    let texts = row_texts(&app);
    let badged: Vec<&str> = texts
        .iter()
        .filter(|row| row.ends_with(BADGE))
        .map(|row| row.split_whitespace().next().unwrap_or_default())
        .collect();
    assert_eq!(badged, ["a.txt", "b.txt"], "{texts:?}");
}

#[test]
fn a_decorator_runs_once_per_directory_read() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let decorator = Decorator(Box::new(move |_: &Path| {
        counted.fetch_add(1, Ordering::Relaxed);
        RowDecoration::default()
    }));
    app.world_mut().entity_mut(entity).insert(decorator);
    app.update();
    assert_eq!(calls.load(Ordering::Relaxed), 3, "three files, hidden too");

    set_path(&mut app, entity, "a");
    set_path(&mut app, entity, "ab");
    assert_eq!(calls.load(Ordering::Relaxed), 3, "filtering reads nothing");

    set_path(&mut app, entity, "sub/");
    assert_eq!(calls.load(Ordering::Relaxed), 4, "sub/ holds one file");
}

const CURSOR: &str = "» ";

fn list_cursor(app: &bevy_app::App, list: bevy_ecs::entity::Entity) -> Option<&Line<'static>> {
    app.world()
        .get::<ListBoxCursor>(list)
        .map(|cursor| &cursor.0)
}

#[test]
fn look_given_to_a_live_picker_reaches_its_list() {
    let dir = scratch();
    let mut app = app();
    let entity = spawn_picker(&mut app, dir.path());
    let list = list_of(&app, entity);
    let stripe = Style::new().bg(Color::Blue);
    app.world_mut().entity_mut(entity).insert((
        ListBoxStripe(stripe),
        ListBoxSelectionMarker,
        ListBoxCursor(Line::from(CURSOR)),
    ));
    app.update();
    app.world_mut()
        .entity_mut(entity)
        .insert(ListBoxCursor(Line::from("- ")));
    app.update();

    let world = app.world();
    assert_eq!(
        world.get::<ListBoxStripe>(list).map(|stripe| stripe.0),
        Some(stripe)
    );
    assert!(world.get::<ListBoxSelectionMarker>(list).is_some());
    assert_eq!(list_cursor(&app, list), Some(&Line::from("- ")));
}
