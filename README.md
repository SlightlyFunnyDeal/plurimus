# Plurimus

[![Crate Badge]][Crate] [![Docs Badge]][Docs] [![CI Badge]][CI]
[![Deps Badge]][Deps] [![License Badge]][License]

A Bevy-native terminal renderer: cameras, widgets, and 2d/3d pipelines drawn to
terminal cells.

| 2d: `pong`                          | 3d: `animated_mesh`              |
| ----------------------------------- | -------------------------------- |
| ![Pong: paddles, ball, score][Pong] | ![bevy's fox, running][Fox Demo] |

Plurimus renders a Bevy world to the terminal the way `bevy_render` renders one
to a window. Your program is an ordinary Bevy `App`. Any number of systems
contribute to a frame, and one presenter writes only the cells that changed.
`TerminalCamera`s split the screen the way cameras split a window, so a map, a
sidebar and a minimap can be three cameras. The cell model and the widgets come
from ratatui.

The design is described in [ARCHITECTURE.md][Architecture].

## Features

The core is always compiled. Its modules (`render`, `raster`, `widget`,
`terminal` and `input`) draw to any ratatui `Backend` and turn terminal input
into bevy's input messages. Each feature adds modules on top of it.

| feature     | modules                 | gives you                           |
| ----------- | ----------------------- | ----------------------------------- |
| `crossterm` | `backend::crossterm`    | a live terminal                     |
| `web`       | `backend::web`          | a WebGL2 canvas in a browser        |
| `ui`        | `ui`, `widgets`, `text` | picking, focus, controls, `bevy_ui` |
| `2d`        | `sprite`                | world-space glyphs and pixel art    |
| `3d`        | `mesh`                  | GPU camera readback                 |
| `test-util` | `testing`               | headless input and frame snapshots  |

The defaults are `crossterm` and `ui`, and `default-features = false` builds the
core alone. `TerminalPlugins` adds the core's plugins, plus the interaction,
widget and `bevy_ui` plugins when `ui` is on. Add the backend after the group,
and add the 2d and 3d plugins yourself.

## Quick start

```toml
[dependencies]
plurimus = "1"
bevy_app = "0.20"
bevy_ecs = "0.20"
```

Add any other bevy crates you use at 0.20, and cargo resolves them to the same
versions plurimus uses. Crates that appear in plurimus's public API are
re-exported at its root: `ratatui_core`, `bevy_camera`, `bevy_extract` and
`bevy_input` always; `ratatui_widgets`, `ratatui_textarea`, `tui_scrollview`,
`bevy_input_focus`, `bevy_picking`, `bevy_text` and `bevy_ui_widgets` with `ui`;
and `ratatui_crossterm` with `crossterm`.

```rust,no_run
use std::time::Duration;

use bevy_app::{App, AppExit, ScheduleRunnerPlugin, Startup};
use bevy_ecs::prelude::Commands;
use plurimus::prelude::*;
use plurimus::ratatui_widgets::block::Block;
use plurimus::ratatui_widgets::paragraph::Paragraph;

fn main() -> AppExit {
    App::new()
        .add_plugins((
            ScheduleRunnerPlugin::run_loop(Duration::from_millis(16)),
            TerminalPlugins,
            CrosstermPlugin::default(),
        ))
        .add_systems(Startup, spawn_ui)
        .run()
}

fn spawn_ui(mut commands: Commands) {
    commands.spawn(TerminalCamera::default());
    commands.spawn((
        UiWidget::new(Paragraph::new("hello, terminal").block(Block::bordered())),
        UiArea::Fill,
    ));
}
```

A terminal has no window to pace the app, so without `ScheduleRunnerPlugin` it
updates once and stops. To quit, write an `AppExit` message. The crossterm
backend restores the terminal as the app exits.

## Testing headlessly

Only the presenter touches the terminal, so a test can run a real app without
one and read the composed `FrameBuffer` from the render sub-app:

```rust
use bevy_app::App;
use plurimus::prelude::*;
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::render::{FrameBuffer, TerminalRenderApp};

let mut app = App::new();
app.add_plugins(CorePlugin);
app.insert_resource(TerminalSize::new(24, 3));
app.world_mut().spawn(TerminalCamera::default());
app.world_mut().spawn((UiWidget::new(Paragraph::new("ready")), UiArea::Fill));
app.update();

let frame = &app.sub_app(TerminalRenderApp).world().resource::<FrameBuffer>().0;
let top_row: String = (0..frame.area.width)
    .filter_map(|x| frame.cell((x, 0)).map(|cell| cell.symbol()))
    .collect();
assert!(top_row.starts_with("ready"));
```

The `test-util` feature adds a `testing` module that does this for you.
`composed_frame` returns the frame as text and `composed_buffer` returns it as a
ratatui `Buffer`. The module can also send keys, clicks and scrolls the way a
backend reports them. Enable it for your tests:

```toml
[dev-dependencies]
plurimus = { version = "1", features = ["test-util"] }
```

## Examples

The published crate doesn't include the examples, so clone the repository to
run them. It uses SHA-256 object IDs, which need Git 2.30 or newer:

```sh
git clone https://github.com/SlightlyFunnyDeal/plurimus
cd plurimus
cargo run --example pong --features 2d
```

Run any other example with `cargo run --example <name> --features <features>`,
taking the features from this table:

| example         | features                | shows                            |
| --------------- | ----------------------- | -------------------------------- |
| `basic`         | _(default)_             | every stock ratatui widget       |
| `headless`      | `--no-default-features` | the core alone, a `TestBackend`  |
| `widgets`       | _(default)_             | the control library, two layouts |
| `todo`          | _(default)_             | terminal, or `-- --desktop`      |
| `table`         | _(default)_             | a sortable table with vim keys   |
| `tabs`          | _(default)_             | tab bars in every look           |
| `pong`          | `2d`                    | 2d sprites, a widget score line  |
| `ratman`        | `2d`                    | a maze chase in pixel art        |
| `lander`        | `3d`                    | 3d readback with a widget HUD    |
| `animated_mesh` | `3d`                    | bevy's running fox, orbit camera |
| `web`           | `web,ui`                | the browser tier, built as below |

### In the browser

`web`, `ratman` and `lander` build for `wasm32-unknown-unknown` and run as
static pages. Build one with the `wasm-bindgen` CLI at the version `Cargo.lock`
pins, then serve the `examples` directory:

```sh
cargo build --profile wasm-release --example ratman \
  --target wasm32-unknown-unknown --no-default-features --features web,ui,2d
wasm-bindgen --target web --out-dir examples/ratman/pkg \
  target/wasm32-unknown-unknown/wasm-release/examples/ratman.wasm
python -m http.server -d examples
```

For another example, change the name and features, and open its directory on the
server. The lander needs hardware WebGPU. Chrome on Linux falls back to software
rendering unless you start it with
`--enable-unsafe-webgpu --enable-features=Vulkan`.

[Try ratman and the lander in the browser.][Demos]

## Requirements

- Rust 1.97.1 or newer (edition 2024).
- Bevy 0.20 and ratatui-core 0.1.
- A terminal that crossterm supports. With the kitty keyboard protocol,
  plurimus gets real key releases. Truecolor, 256-color and 16-color terminals
  are detected.
- For the `web` feature, a browser with WebGL2.
- For the `3d` feature, a GPU adapter. In a browser, that means hardware WebGPU.

## Status

Plurimus follows semantic versioning from 1.0, so breaking changes wait for a
major release. [CHANGELOG.md][Changelog] lists the changes in each release.

## Contributing

[CONTRIBUTING.md][Contributing] lists the checks a change has to pass and how
pull requests are merged. Report security issues privately, as
[SECURITY.md][Security] describes, and not in a public issue.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE][Apache])
- MIT license ([LICENSE-MIT][MIT])

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

[Apache]: https://github.com/SlightlyFunnyDeal/plurimus/blob/main/LICENSE-APACHE
[Architecture]: https://github.com/SlightlyFunnyDeal/plurimus/blob/main/ARCHITECTURE.md
[Changelog]: https://github.com/SlightlyFunnyDeal/plurimus/blob/main/CHANGELOG.md
[Contributing]: https://github.com/SlightlyFunnyDeal/plurimus/blob/main/CONTRIBUTING.md
[Crate]: https://crates.io/crates/plurimus
[Demos]: https://slightlyfunnydeal.github.io/plurimus/
[Crate Badge]: https://img.shields.io/crates/v/plurimus?logo=rust&style=flat-square&color=E05D44
[Docs]: https://docs.rs/plurimus
[Docs Badge]: https://img.shields.io/docsrs/plurimus?logo=rust&style=flat-square
[CI]: https://github.com/SlightlyFunnyDeal/plurimus/actions/workflows/ci.yml
[CI Badge]: https://img.shields.io/github/actions/workflow/status/SlightlyFunnyDeal/plurimus/ci.yml?style=flat-square&logo=github
[Deps]: https://deps.rs/repo/github/SlightlyFunnyDeal/plurimus
[Deps Badge]: https://deps.rs/repo/github/SlightlyFunnyDeal/plurimus/status.svg?style=flat-square
[License]: https://github.com/SlightlyFunnyDeal/plurimus#license
[License Badge]: https://img.shields.io/crates/l/plurimus?style=flat-square
[MIT]: https://github.com/SlightlyFunnyDeal/plurimus/blob/main/LICENSE-MIT
[Security]: https://github.com/SlightlyFunnyDeal/plurimus/blob/main/SECURITY.md
[Fox Demo]: https://raw.githubusercontent.com/SlightlyFunnyDeal/plurimus/HEAD/examples/animated_mesh/demo.gif
[Pong]: https://raw.githubusercontent.com/SlightlyFunnyDeal/plurimus/HEAD/examples/pong/demo.gif
