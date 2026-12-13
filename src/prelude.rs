//! The everyday set, for a glob import: `use plurimus::prelude::*;`.
//!
//! The plugins, the widget primitive and where it lands, the terminal's
//! size, and with `ui` `Key`, the interaction vocabulary, the theme and every
//! widget constructor. Everything else is imported from its module.

#[cfg(feature = "crossterm")]
pub use crate::backend::crossterm::CrosstermPlugin;
pub use crate::input::TermPlugin;
pub use crate::plugins::TerminalPlugins;
pub use crate::render::{CorePlugin, TerminalCamera};
pub use crate::terminal::{CellSize, TerminalSize};
#[cfg(feature = "ui")]
pub use crate::text::{text_editor, text_field};
#[cfg(feature = "ui")]
pub use crate::ui::keys::{Key, KeyBinding};
#[cfg(feature = "ui")]
pub use crate::ui::node::NodePlugin;
#[cfg(feature = "ui")]
pub use crate::ui::style::{UiLabel, UiStyle, UiTheme};
#[cfg(feature = "ui")]
pub use crate::ui::{
    Activate, Checked, ComputedDisabled, ComputedWidgetArea, Hovered, InteractionDisabled,
    PressFocusDisabled, Pressed, Selectable, Selected, UiPlugin, ValueChange,
};
pub use crate::widget::{TerminalWidget, UiArea, UiWidget};
#[cfg(feature = "ui")]
pub use crate::widgets::file_picker::file_picker;
#[cfg(feature = "ui")]
pub use crate::widgets::{
    WidgetsPlugin, button, checkbox, list_item, listbox, menu_button, menu_item, menu_popup, pane,
    radio, radio_group, scrollbar, slider, tab_bar, tab_item, table, table_footer, table_header,
    table_row, toast, toast_action,
};
