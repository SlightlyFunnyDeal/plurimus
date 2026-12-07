use std::cmp::Reverse;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};

use crate::ui::ValueChange;
use crate::ui::scroll::{ScrollOffset, apply_offset};
use crate::ui::style::UiStyle;
use crate::widget::{Hidden, Propagate};
use crate::widgets::{ActiveDescendant, ListItemTrailing, list_item};
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::hierarchy::{ChildOf, Children};
use bevy_ecs::prelude::{Commands, Component, Entity, In, On, Query, Ref, With};
use bevy_ecs::query::QueryData;
use bevy_ecs::system::SystemParam;
use ratatui_core::layout::Position;
use ratatui_core::style::{Modifier, Style};
use ratatui_core::text::{Line, Span};

use super::field::FieldText;
use super::matching::{Match, find_match, light_matches};
use super::parts::Parts;
use super::path::{directory_text, has_parent, or_current, resolve};
use super::picker::{Decorator, FilePicker, Floor, Look, MatchStyle, RowDecoration};
use super::source::{DirectorySource, DiskSource, Source};

const HIDDEN_PREFIX: char = '.';
const PARENT: &str = "..";
pub(crate) const DIM: Style = Style::new().add_modifier(Modifier::DIM);
const UNDECORATED: RowDecoration = RowDecoration {
    trailing: None,
    style: Style::new(),
};

/// One entry of the listed directory; on a row, the entry it stands for.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub name: String,
    pub is_dir: bool,
}

impl Entry {
    pub fn is_hidden(&self) -> bool {
        !self.is_parent() && self.name.starts_with(HIDDEN_PREFIX)
    }

    pub fn is_parent(&self) -> bool {
        self.name == PARENT
    }
}

/// The entries read for the directory the field last named.
#[derive(Component, Debug, Default)]
pub(crate) struct Listing {
    pub directory: Option<PathBuf>,
    pub entries: Vec<(Entry, RowDecoration)>,
    /// The directory is neither a root nor the floor.
    pub has_parent: bool,
    /// Bumped on every change to the entries or `has_parent`.
    generation: u64,
}

/// What the rows were last built from; `None` before the first build.
#[derive(Component, Debug, Default)]
pub(crate) struct BuiltRows(Option<BuiltFrom>);

#[derive(Debug)]
struct BuiltFrom {
    generation: u64,
    filter: String,
    look: Look,
    lit: MatchStyle,
}

#[derive(QueryData)]
#[query_data(mutable)]
struct PickerRows {
    picker: &'static FilePicker,
    parts: &'static Parts,
    floor: &'static Floor,
    decorator: Option<&'static Decorator>,
    source: Option<&'static Source>,
    look: &'static Look,
    lit: &'static MatchStyle,
    listing: &'static mut Listing,
    built: &'static mut BuiltRows,
}

/// Everything relisting a picker and rebuilding its rows reads or writes.
#[derive(SystemParam)]
pub(crate) struct Refresh<'w, 's> {
    pickers: Query<'w, 's, PickerRows>,
    fields: FieldText<'w, 's>,
    rows: Query<'w, 's, &'static Children>,
    offsets: Query<'w, 's, &'static mut ScrollOffset>,
    commands: Commands<'w, 's>,
}

/// Relists `picker` and rebuilds its rows now, so a key later in the same
/// frame sees what an edit left.
pub(crate) fn refresh_picker(In(picker): In<Entity>, mut refresh: Refresh) {
    refresh.relist_picker(picker, false);
    refresh.rebuild_picker_rows(picker);
}

/// Refreshes the picker whose field the text engine edited.
pub(crate) fn refresh_on_edit(
    change: On<ValueChange<String>>,
    parents: Query<&ChildOf>,
    mut commands: Commands,
) {
    if let Ok(child_of) = parents.get(change.source) {
        commands.run_system_cached_with(refresh_picker, child_of.parent());
    }
}

/// Relists each picker whose field, floor, decorator or source changed.
pub(crate) fn relist(
    changes: Query<(
        Entity,
        &Parts,
        Ref<Floor>,
        Option<Ref<Decorator>>,
        Option<Ref<Source>>,
    )>,
    mut refresh: Refresh,
) {
    for (picker, parts, floor, decorator, source) in &changes {
        let is_reread = decorator.as_ref().is_some_and(DetectChanges::is_changed)
            || source.as_ref().is_some_and(DetectChanges::is_changed);
        if !refresh.fields.is_changed(parts.field) && !floor.is_changed() && !is_reread {
            continue;
        }
        if is_reread && let Ok(mut rows) = refresh.pickers.get_mut(picker) {
            rows.listing.directory = None;
        }
        refresh.relist_picker(picker, floor.is_changed());
    }
}

/// Rebuilds every picker's rows that are stale.
pub(crate) fn rebuild_rows(pickers: Query<Entity, With<BuiltRows>>, mut refresh: Refresh) {
    for picker in &pickers {
        refresh.rebuild_picker_rows(picker);
    }
}

impl Refresh<'_, '_> {
    /// Reads the directory from the picker's source, or the disk, when the
    /// field names a new one, clamping the field to the floor first. The
    /// floor resolves against the base the way the field does, so a relative
    /// floor means what a relative field means.
    fn relist_picker(&mut self, picker: Entity, floor_changed: bool) {
        let Ok(mut rows) = self.pickers.get_mut(picker) else {
            return;
        };
        let field = rows.parts.field;
        let base = rows.picker.base();
        let floor = rows.floor.0.as_deref().map(|floor| resolve(floor, base));
        let Some(mut directory) = self
            .fields
            .value(field)
            .map(|text| rows.picker.resolved_directory(&text))
        else {
            return;
        };
        if let Some(floor) = &floor
            && !directory.starts_with(floor)
        {
            self.fields.set(field, directory_text(floor, base));
            directory.clone_from(floor);
        }
        let is_read = rows.listing.directory.as_ref() == Some(&directory);
        if is_read && !floor_changed {
            return;
        }
        let source: &dyn DirectorySource = rows.source.map_or(&DiskSource, |source| &*source.0);
        let is_climbable =
            floor.as_ref() != Some(&directory) && has_parent(&directory, source.current_dir());
        let listing = &mut *rows.listing;
        if listing.has_parent != is_climbable {
            listing.has_parent = is_climbable;
            listing.generation += 1;
        }
        if !is_read {
            listing.entries = read_entries(source, &or_current(directory.clone()), rows.decorator);
            listing.directory = Some(directory);
            listing.generation += 1;
        }
    }

    /// Respawns the list's rows when the listing, look, match style or filter
    /// differs from what they were built from, `..` ahead of the entries when
    /// the directory has a parent, the cursor on the first row that is not
    /// `..` and the list scrolled to its top, and shows the placeholder
    /// only when there is no row.
    fn rebuild_picker_rows(&mut self, picker: Entity) {
        let Ok(mut rows) = self.pickers.get_mut(picker) else {
            return;
        };
        let Some(text) = self.fields.value(rows.parts.field) else {
            return;
        };
        let filter = FilePicker::filter(&text);
        let is_built = rows.built.0.as_ref().is_some_and(|built| {
            built.generation == rows.listing.generation
                && built.filter == filter
                && built.look == *rows.look
                && built.lit == *rows.lit
        });
        if is_built {
            return;
        }
        let built = BuiltFrom {
            generation: rows.listing.generation,
            filter: filter.to_owned(),
            look: rows.look.clone(),
            lit: *rows.lit,
        };
        let list = rows.parts.list;
        // Last child first: each despawn then pops the end of `Children`
        // instead of shifting everything after it.
        let old_rows = self.rows.get(list).map(|rows| rows.iter().rev());
        for &row in old_rows.into_iter().flatten() {
            self.commands.entity(row).despawn();
        }
        let source: &dyn DirectorySource = rows.source.map_or(&DiskSource, |source| &*source.0);
        let cursor = spawn_listing(&mut self.commands, list, &rows.listing, &built, source);
        let mut placeholder = self.commands.entity(rows.parts.placeholder);
        // `try_`: a host may have despawned it.
        if cursor.is_some() {
            placeholder.try_insert(Propagate(Hidden));
        } else {
            placeholder.try_remove::<Propagate<Hidden>>();
        }
        rows.built.0 = Some(built);
        self.commands.entity(list).insert(ActiveDescendant(cursor));
        if let Ok(mut offset) = self.offsets.get_mut(list) {
            apply_offset(list, Position::ORIGIN, &mut offset, &mut self.commands);
        }
    }
}

fn read_entries(
    source: &dyn DirectorySource,
    directory: &Path,
    decorator: Option<&Decorator>,
) -> Vec<(Entry, RowDecoration)> {
    let mut entries: Vec<(Entry, RowDecoration)> = source
        .list(directory)
        .unwrap_or_default()
        .into_iter()
        .map(|entry| {
            let decoration = decorator
                .filter(|_| !entry.is_dir)
                .map(|decorator| (decorator.0)(&directory.join(&entry.name)))
                .unwrap_or_default();
            let entry = Entry {
                name: entry.name,
                is_dir: entry.is_dir,
            };
            (entry, decoration)
        })
        .collect();
    entries.sort_by_cached_key(|(entry, _)| (!entry.is_dir, entry.name.to_lowercase()));
    entries
}

/// Spawns the rows for `listing` as `built` says, answering the cursor's row,
/// which is `None` only when no row was spawned.
fn spawn_listing(
    commands: &mut Commands,
    list: Entity,
    listing: &Listing,
    built: &BuiltFrom,
    source: &dyn DirectorySource,
) -> Option<Entity> {
    let (filter, look) = (built.filter.as_str(), &built.look);
    let parent = listing.has_parent.then(|| {
        let entry = Entry {
            name: PARENT.to_owned(),
            is_dir: true,
        };
        (entry, UNDECORATED)
    });
    let ranked = ranked(parent.iter().chain(&listing.entries), filter, look);
    let typed = typed_name(filter, look, listing, source);
    let mut cursor = spawn_rows(commands, list, ranked, built.lit.0);
    if let Some(name) = typed {
        cursor.get_or_insert(spawn_typed_row(commands, list, name, &look.new_badge));
    }
    cursor
}

fn spawn_rows(
    commands: &mut Commands,
    list: Entity,
    ranked: Vec<(&(Entry, RowDecoration), Match)>,
    hit_style: Style,
) -> Option<Entity> {
    let mut first = None;
    let mut cursor = None;
    for ((entry, decoration), hit) in ranked {
        let mut label = light_matches(&entry.name, &hit.indices, hit_style);
        if entry.is_dir {
            label.push_span(Span::raw(MAIN_SEPARATOR_STR));
        }
        let dim = if entry.is_hidden() { DIM } else { Style::new() };
        let style = dim.patch(decoration.style);
        let mut row = commands.spawn((list_item(label), entry.clone(), ChildOf(list)));
        row.insert_if(UiStyle(style), || style != Style::new());
        if let Some(trailing) = &decoration.trailing {
            row.insert(ListItemTrailing(trailing.clone()));
        }
        let row = row.id();
        first.get_or_insert(row);
        if !entry.is_parent() {
            cursor.get_or_insert(row);
        }
    }
    cursor.or(first)
}

/// The file the filter would create, with the one listed extension when it
/// names none; `None` for `.`, `..`, a name any entry read has, shown or not
/// (a hidden or filtered-out file still exists), or a name the source says
/// exists under its own comparison.
fn typed_name(
    filter: &str,
    look: &Look,
    listing: &Listing,
    source: &dyn DirectorySource,
) -> Option<String> {
    if !look.accepts_new {
        return None;
    }
    let path = Path::new(filter);
    path.file_name()?;
    let name = match look.extensions.as_slice() {
        [extension] if path.extension().is_none() => format!("{filter}.{extension}"),
        _ => filter.to_owned(),
    };
    let is_listed = listing.entries.iter().any(|(entry, _)| entry.name == name);
    let is_taken = is_listed
        || listing.directory.clone().is_some_and(|directory| {
            source.exists(&or_current(directory).join(&name)) == Some(true)
        });
    (!is_taken).then_some(name)
}

/// The filter itself as a file to create, after the entries so the cursor
/// still opens on the best existing match.
fn spawn_typed_row(
    commands: &mut Commands,
    list: Entity,
    name: String,
    badge: &Line<'static>,
) -> Entity {
    let badge = ListItemTrailing(badge.clone());
    let label = list_item(name.clone());
    let entry = Entry {
        name,
        is_dir: false,
    };
    commands
        .spawn((label, badge, ChildOf(list)))
        .insert_if(UiStyle(DIM), || entry.is_hidden())
        .insert(entry)
        .id()
}

// Stable on score, so ties keep the listing's order: directories first,
// then names case-insensitively.
fn ranked<'a>(
    entries: impl Iterator<Item = &'a (Entry, RowDecoration)>,
    filter: &str,
    look: &Look,
) -> Vec<(&'a (Entry, RowDecoration), Match)> {
    let mut ranked: Vec<(&(Entry, RowDecoration), Match)> = entries
        .filter(|(entry, _)| look.hidden || !entry.is_hidden())
        .filter(|(entry, _)| entry.is_dir || has_listed_extension(&look.extensions, &entry.name))
        .filter_map(|pair| find_match(filter, &pair.0.name).map(|hit| (pair, hit)))
        .collect();
    ranked.sort_by_key(|(_, hit)| Reverse(hit.score));
    ranked
}

fn has_listed_extension(extensions: &[String], name: &str) -> bool {
    if extensions.is_empty() {
        return true;
    }
    Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extensions
                .iter()
                .any(|listed| listed.eq_ignore_ascii_case(extension))
        })
}
