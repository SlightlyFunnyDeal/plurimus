#![doc = include_str!("../README.md")]
#![cfg_attr(docsrs_plurimus, feature(doc_cfg))]

#[cfg(any(feature = "crossterm", feature = "web"))]
pub mod backend;
pub mod input;
#[cfg(feature = "3d")]
pub mod mesh;
mod plugins;
pub mod prelude;
pub mod raster;
pub mod render;
#[cfg(feature = "2d")]
pub mod sprite;
pub mod terminal;
#[cfg(feature = "test-util")]
pub mod testing;
#[cfg(feature = "ui")]
pub mod text;
#[cfg(feature = "ui")]
pub mod ui;
pub mod widget;
#[cfg(feature = "ui")]
pub mod widgets;

pub use plugins::TerminalPlugins;

pub use bevy_camera;
pub use bevy_extract;
pub use bevy_input;
#[cfg(feature = "ui")]
pub use bevy_input_focus;
#[cfg(feature = "ui")]
pub use bevy_picking;
#[cfg(feature = "ui")]
pub use bevy_text;
#[cfg(feature = "ui")]
pub use bevy_ui_widgets;
pub use ratatui_core;
#[cfg(feature = "crossterm")]
pub use ratatui_crossterm;
#[cfg(feature = "ui")]
pub use ratatui_textarea;
#[cfg(feature = "ui")]
pub use ratatui_widgets;
#[cfg(feature = "ui")]
pub use tui_scrollview;
