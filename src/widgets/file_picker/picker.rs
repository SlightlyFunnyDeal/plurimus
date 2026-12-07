use std::path::{Path, PathBuf};

use crate::text::TextInputKeys;
use crate::ui::style::StylistCache;
use crate::ui::{ComputedWidgetArea, Hovered};
use crate::widget::UiWidget;
use bevy_ecs::prelude::{Bundle, Component};
use ratatui_core::style::{Modifier, Style};
use ratatui_core::text::Line;

use super::keys::Keys;
use super::listing::{BuiltRows, DIM, Listing};
use super::path::{field_directory, or_current, split_at_separator};

const DEFAULT_PROMPT: &str = "> ";
const NO_MATCH: &str = "no match";
const NEW_BADGE: &str = "new";

/// A path field over a filtered listing of the directory it names.
///
/// The field is the whole state: everything before its last separator is
/// the directory listed, joined to the base when relative; everything after
/// it filters the entries. `..`, `~`, and an absolute path are ordinary
/// text, which is what makes traversal free.
///
/// The field is a child `TextField`, named by [`Parts`] on the
/// picker and holding its focus: the text engine edits its `TextInput` through
/// the picker's [`TextInputKeys`], less the keys [`Keys`] binds,
/// places its caret by pointer and publishes it to the terminal. To move
/// the field, write a new `TextInput` to that entity, or set the text of its
/// `EditableText` where a host dressed it with one.
///
/// [`Parts`]: super::Parts
#[derive(Component, Debug, Clone)]
#[require(
    Hovered,
    StylistCache,
    Keys,
    TextInputKeys,
    Look,
    Floor,
    MatchStyle,
    ComputedWidgetArea,
    Listing,
    BuiltRows
)]
pub struct FilePicker {
    base: PathBuf,
    opened_on: String,
}

impl FilePicker {
    /// A picker whose relative paths are joined to `base`, opened on it.
    #[must_use]
    pub fn new(base: impl Into<PathBuf>) -> Self {
        Self {
            base: base.into(),
            opened_on: String::new(),
        }
    }

    /// Opened with this text in the field, caret at its end. Read once,
    /// when the field is spawned.
    #[must_use]
    pub fn with_path(mut self, path: impl Into<String>) -> Self {
        self.opened_on = path.into();
        self
    }

    /// The directory the list shows for the field's `text`: what precedes
    /// its last separator, joined to the base when relative, lexically
    /// normalized.
    #[must_use]
    pub fn directory(&self, text: &str) -> PathBuf {
        or_current(self.resolved_directory(text))
    }

    /// What follows the last separator of the field's `text`.
    #[must_use]
    pub fn filter(text: &str) -> &str {
        split_at_separator(text).1
    }

    /// [`Self::directory`] with the working directory as the empty path,
    /// the form the floor is compared in.
    pub(crate) fn resolved_directory(&self, text: &str) -> PathBuf {
        field_directory(text, &self.base)
    }

    /// The base relative paths are joined to.
    #[must_use]
    pub fn base(&self) -> &Path {
        &self.base
    }

    pub(crate) fn opened_on(&self) -> &str {
        &self.opened_on
    }
}

/// The picker's look: which entries are listed, and the words it draws
/// around them.
#[derive(Component, Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Look {
    /// List entries whose name starts with a dot.
    pub hidden: bool,
    /// Drawn before the field's text.
    pub prompt: Line<'static>,
    /// Drawn as given over the list's area while it has no rows.
    pub no_match: Line<'static>,
    /// Drawn as given at the end of the typed name's row.
    pub new_badge: Line<'static>,
    /// Offer the filter as a new file name when no listed entry has it
    /// exactly and the source does not say it exists
    /// ([`DirectorySource::exists`](super::DirectorySource::exists)).
    pub accepts_new: bool,
    /// List only files with one of these extensions, compared without
    /// case; empty lists every file. Directories always list.
    pub extensions: Vec<String>,
}

impl Look {
    /// With dot-entries listed or not.
    #[must_use]
    pub const fn with_hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }

    /// With this prompt before the field.
    #[must_use]
    pub fn with_prompt(mut self, prompt: impl Into<Line<'static>>) -> Self {
        self.prompt = prompt.into();
        self
    }

    /// With these words over an empty list.
    #[must_use]
    pub fn with_no_match(mut self, no_match: impl Into<Line<'static>>) -> Self {
        self.no_match = no_match.into();
        self
    }

    /// With this badge on the typed name's row.
    #[must_use]
    pub fn with_new_badge(mut self, new_badge: impl Into<Line<'static>>) -> Self {
        self.new_badge = new_badge.into();
        self
    }

    /// With the filter offered as a new file name or not.
    #[must_use]
    pub const fn with_accepts_new(mut self, accepts_new: bool) -> Self {
        self.accepts_new = accepts_new;
        self
    }

    /// With only files of these extensions listed.
    #[must_use]
    pub fn with_extensions<E: Into<String>>(
        mut self,
        extensions: impl IntoIterator<Item = E>,
    ) -> Self {
        self.extensions = extensions.into_iter().map(Into::into).collect();
        self
    }
}

impl Default for Look {
    fn default() -> Self {
        Self {
            hidden: false,
            prompt: Line::from(DEFAULT_PROMPT),
            no_match: Line::styled(NO_MATCH, DIM),
            new_badge: Line::styled(NEW_BADGE, DIM),
            accepts_new: false,
            extensions: Vec::new(),
        }
    }
}

/// The directory the picker cannot list above; `None` is unbounded.
///
/// A field naming a directory outside the floor is written back to the
/// floor. The check is lexical: a symlink below the floor can still lead
/// out.
#[derive(Component, Debug, Clone, Default, PartialEq, Eq)]
pub struct Floor(pub Option<PathBuf>);

/// The style laid over the characters of a name the filter matched.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchStyle(pub Style);

impl Default for MatchStyle {
    fn default() -> Self {
        Self(Style::new().add_modifier(Modifier::BOLD))
    }
}

/// Decorates each file of a directory as it is read, from the file's path.
///
/// Runs inside the read, once per file per directory read and never per
/// keystroke; a slow decorator is a slow directory change. Directories,
/// `..`, and the typed new row are not decorated. Inserting or replacing it
/// reads the directory again; removing it leaves the rows decorated until
/// the next read.
#[derive(Component)]
pub struct Decorator(pub Box<dyn Fn(&Path) -> RowDecoration + Send + Sync>);

impl std::fmt::Debug for Decorator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Decorator").finish_non_exhaustive()
    }
}

/// What a [`Decorator`] adds to one file's row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RowDecoration {
    /// Drawn right-aligned on the row.
    pub trailing: Option<Line<'static>>,
    /// Laid over the row, above the dim of a hidden entry.
    pub style: Style,
}

impl RowDecoration {
    /// With this line drawn right-aligned on the row.
    #[must_use]
    pub fn with_trailing(mut self, trailing: impl Into<Line<'static>>) -> Self {
        self.trailing = Some(trailing.into());
        self
    }

    /// With this style laid over the row.
    #[must_use]
    pub const fn with_style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }
}

/// A file picker opened on `base`, drawn like any other widget.
///
/// Its prompt, field and list are children spawned in the next `PreUpdate` and
/// named by [`Parts`]; focusing the picker lands on the field,
/// which is the tab stop. `ListBoxCursor`, `ListBoxStripe` and
/// `ListBoxSelectionMarker` put on the picker are copied onto the list when
/// it is spawned and whenever they change; removing one does not.
///
/// [`Parts`]: super::Parts
#[must_use]
pub fn file_picker(base: impl Into<PathBuf>) -> impl Bundle {
    (FilePicker::new(base), UiWidget::default())
}
