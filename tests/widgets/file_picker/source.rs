//! A picker over a `DirectorySource` other than the disk.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::{press_key, row_texts, spawn_picker_with, type_text};
use bevy_app::App;
use bevy_ecs::bundle::Bundle;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{On, ResMut, Resource};
use bevy_input::keyboard::Key;
use plurimus::ui::ValueChange;
use plurimus::widgets::file_picker::{
    Decorator, DirectorySource, Look, RowDecoration, Source, SourceEntry,
};

/// Directories and their entries, with no working directory.
struct Workspace(BTreeMap<PathBuf, Vec<SourceEntry>>);

impl DirectorySource for Workspace {
    fn list(&self, directory: &Path) -> io::Result<Vec<SourceEntry>> {
        self.0
            .get(directory)
            .cloned()
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    fn current_dir(&self) -> Option<PathBuf> {
        None
    }
}

/// `/plans/` holding `drafts/`, `b.toml` and `A.toml`, listed unsorted.
fn workspace() -> Source {
    let directories = BTreeMap::from([
        (PathBuf::from("/"), vec![SourceEntry::directory("plans")]),
        (
            PathBuf::from("/plans"),
            vec![
                SourceEntry::file("b.toml"),
                SourceEntry::directory("drafts"),
                SourceEntry::file("A.toml"),
            ],
        ),
    ]);
    Source(Arc::new(Workspace(directories)))
}

#[derive(Resource, Default)]
struct Chosen(Vec<PathBuf>);

fn spawn_over(app: &mut App, base: &str, extra: impl Bundle) -> Entity {
    spawn_picker_with(app, Path::new(base), (workspace(), extra))
}

#[test]
fn a_source_lists_directories_first_whatever_its_order() {
    let mut app = super::app();
    spawn_over(&mut app, "/plans", ());

    assert_eq!(row_texts(&app), ["../", "drafts/", "A.toml", "b.toml"]);
}

#[test]
fn the_decorator_sees_the_sources_paths() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    let decorator = Decorator(Box::new(move |path: &Path| {
        log.lock().unwrap().push(path.to_path_buf());
        RowDecoration::default()
    }));
    let mut app = super::app();
    spawn_over(&mut app, "/plans", decorator);

    let mut seen = seen.lock().unwrap().clone();
    seen.sort();
    assert_eq!(seen, ["/plans/A.toml", "/plans/b.toml"].map(PathBuf::from));
}

#[test]
fn enter_chooses_the_sources_path() {
    let mut app = super::app();
    app.init_resource::<Chosen>();
    app.add_observer(
        |change: On<ValueChange<PathBuf>>, mut log: ResMut<Chosen>| {
            log.0.push(change.value.clone());
        },
    );
    spawn_over(&mut app, "/plans", ());

    type_text(&mut app, "b.");
    press_key(&mut app, Key::Enter);
    assert_eq!(
        app.world().resource::<Chosen>().0,
        [PathBuf::from("/plans/b.toml")]
    );
}

#[test]
fn replacing_the_source_reads_the_directory_again() {
    let mut app = super::app();
    let entity = spawn_over(&mut app, "/plans", ());
    let replaced = BTreeMap::from([(PathBuf::from("/plans"), vec![SourceEntry::file("c.toml")])]);

    app.world_mut()
        .entity_mut(entity)
        .insert(Source(Arc::new(Workspace(replaced))));
    app.update();
    assert_eq!(row_texts(&app), ["../", "c.toml"]);
}

/// A workspace whose names compare without case, as on a case-insensitive
/// filesystem.
struct FoldingWorkspace(Workspace);

impl DirectorySource for FoldingWorkspace {
    fn list(&self, directory: &Path) -> io::Result<Vec<SourceEntry>> {
        self.0.list(directory)
    }

    fn current_dir(&self) -> Option<PathBuf> {
        None
    }

    fn exists(&self, path: &Path) -> Option<bool> {
        let (directory, name) = (path.parent()?, path.file_name()?.to_str()?);
        let entries = self.0.list(directory).ok()?;
        Some(
            entries
                .iter()
                .any(|entry| entry.name.eq_ignore_ascii_case(name)),
        )
    }
}

fn has_new(app: &App) -> bool {
    super::rows(app).iter().any(|row| row.ends_with("new"))
}

#[test]
fn a_name_the_source_says_exists_is_not_offered_as_new() {
    let directories = BTreeMap::from([(
        PathBuf::from("/plans"),
        vec![SourceEntry::file("A.toml"), SourceEntry::file("b.toml")],
    )]);
    let folding = Source(Arc::new(FoldingWorkspace(Workspace(directories))));
    let mut app = super::app();
    spawn_picker_with(
        &mut app,
        Path::new("/plans"),
        (folding, Look::default().with_accepts_new(true)),
    );

    type_text(&mut app, "a.toml");
    assert!(!has_new(&app), "{:?}", super::rows(&app));
    type_text(&mut app, "x");
    assert!(has_new(&app), "{:?}", super::rows(&app));
}
