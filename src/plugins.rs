//! The plugin group an app adds to get every enabled tier at once.

use bevy_app::{PluginGroup, PluginGroupBuilder};

use crate::input::TermPlugin;
use crate::render::CorePlugin;
#[cfg(feature = "ui")]
use crate::ui::{UiPlugin, node::NodePlugin};
#[cfg(feature = "ui")]
use crate::widgets::WidgetsPlugin;

/// What a terminal app, a browser app and a headless test share, in the order
/// it needs: [`CorePlugin`], [`TermPlugin`], then `UiPlugin`, `WidgetsPlugin`
/// and `NodePlugin` with the `ui` feature.
///
/// A backend is not a member: the launcher adds `CrosstermPlugin` or
/// `WebPlugin` after the group, since a backend presents through the render
/// sub-app `CorePlugin` creates and panics without it. Neither are the 2d and
/// 3d pipelines, which an app assembles with plugins of its own.
///
/// Each member stays its own plugin, so an app disables one -
/// `TerminalPlugins.build().disable::<NodePlugin>()` - or configures it.
#[derive(Debug)]
pub struct TerminalPlugins;

impl PluginGroup for TerminalPlugins {
    fn build(self) -> PluginGroupBuilder {
        let group = PluginGroupBuilder::start::<Self>()
            .add(CorePlugin)
            .add(TermPlugin);
        #[cfg(feature = "ui")]
        let group = group.add(UiPlugin).add(WidgetsPlugin).add(NodePlugin);
        group
    }
}
