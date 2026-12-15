//! The render pipeline: it turns a Bevy world into cells and hands them to a
//! ratatui `Backend`.
//!
//! Everything here means something against any backend - a test harness, a
//! GPU surface, a file - and the terminal itself is
//! [`terminal`](crate::terminal) and [`input`](crate::input).
//!
//! [`CorePlugin`] installs a dedicated render sub-app. Each frame the
//! [`ExtractSchedule`] copies terminal-relevant data out of the main world,
//! then the [`TerminalRender`] schedule runs three phases in order:
//! [`Rasterize`](TerminalRenderSystems::Rasterize) writes cells into per-camera
//! [`CameraBuffer`]s, [`Composite`](TerminalRenderSystems::Composite) merges
//! those into one [`FrameBuffer`] in camera order, and
//! [`Present`](TerminalRenderSystems::Present) diffs that frame against the
//! previous one so [`PresenterPlugin`] writes only the changed cells through
//! any ratatui [`Backend`](ratatui_core::backend::Backend).
//!
//! Alongside the pipeline sits [`TerminalCamera`], a placement resolved
//! against [`TerminalSize`]; the subcell primitives are in
//! [`raster`](crate::raster) and the widget primitive drawn in the ui pass is
//! in [`widget`].

pub(crate) mod camera;
mod camera_sync;
pub(crate) mod compositor;
mod present;
mod sub_app;
pub(crate) mod viewport;

pub use bevy_extract::{Extract, ExtractSchedule, MainEntity, MainWorld};
pub use camera::{CameraBuffer, DefaultCamera, ExtractedCamera, TerminalCamera, camera_buffer_mut};
pub use compositor::FrameBuffer;
#[cfg(feature = "crossterm")]
pub(crate) use present::Presented;
pub use present::{PresenterPlugin, TerminalContext};
pub use sub_app::{
    CompositeSystems, RasterizeSystems, TerminalRender, TerminalRenderApp, TerminalRenderAppExt,
    TerminalRenderSystems,
};
pub use viewport::{CameraSystems, CameraViewports, Edge, ResolvedViewport};

use crate::raster::ColorDepth;
use crate::terminal::{CellSize, TerminalCursor, TerminalSize};
use crate::widget;
use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::IntoScheduleConfigs;

/// Registers the terminal render sub-app and core rendering resources.
#[derive(Debug)]
pub struct CorePlugin;

impl Plugin for CorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TerminalSize>();
        app.init_resource::<CellSize>();
        app.init_resource::<DefaultCamera>();
        app.init_resource::<ColorDepth>();
        app.init_resource::<TerminalCursor>();
        app.configure_sets(
            PreUpdate,
            (
                CameraSystems::SyncSize,
                CameraSystems::PropagateCameras,
                CameraSystems::ResolveViewports,
            )
                .chain(),
        );
        app.add_systems(
            PreUpdate,
            camera::update_default_camera.in_set(CameraSystems::SyncSize),
        );
        widget::placement::install(app);
        app.add_systems(
            PreUpdate,
            viewport::resolve_camera_viewports.in_set(CameraSystems::ResolveViewports),
        );
        sub_app::install(app);
        app.add_extract_systems(widget::raster::extract_widgets);
        app.add_terminal_systems(RasterizeSystems::Ui, widget::raster::rasterize_widgets);
    }
}
