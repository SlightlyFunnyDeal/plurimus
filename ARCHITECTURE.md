# Plurimus Architecture

This is the spec plurimus is built toward: what the library does, how it is
divided, and the rules every change keeps. It describes the intended design, not
the code line by line; the code is the reference for how a mechanism works. It
changes only when the feature set does: when a feature flag or top-level module
is added or removed, or when one of the rules below changes.

## Purpose

Plurimus renders Bevy worlds to terminal cells. A program is an ordinary Bevy
`App`: any number of systems produce drawable data during a frame, and one
presenter writes the cells that changed through a ratatui `Backend`.

- **A terminal is a window.** Cameras, input, picking, focus and `bevy_ui`
  layout work against a terminal the way they work against a window, so a
  `bevy_ui` tree of upstream widgets runs unchanged in both.
- **Any backend.** The pipeline draws to any ratatui `Backend`: a real terminal,
  a browser canvas, or an in-memory buffer a test reads back.
- **Every tier is optional.** An app takes the core alone and adds input,
  widgets, layout and world-space pipelines as features.

### Non-goals

- A TUI framework outside Bevy. Plurimus has no event loop or widget tree of its
  own; Bevy's schedule and entity tree are the program.
- A second widget model. Where `bevy_ui_widgets` has a control, plurimus uses
  its components and events.
- Terminal-only escape hatches. An API that works in a terminal and cannot work
  in a window is not added to the core, `terminal` or `ui`. A backend module
  keeps items of its own for the terminal or page it owns: taking it over,
  handing it to other work, restoring it.
- A renderer. 3d draws through `bevy_render` and reads the image back; text is
  measured in cells, never shaped by a font.

## Features

Plurimus is one crate with one feature per tier. The core is always compiled;
every other feature adds modules on top of it and implies no other feature.

| feature     | modules                 | adds                                |
| ----------- | ----------------------- | ----------------------------------- |
| _(always)_  | `render`, `raster`      | the sub-app, cameras, compositor    |
|             | `widget`, `terminal`    | widgets, terminal state             |
|             | `input`                 | terminal input as bevy's messages   |
| `crossterm` | `backend::crossterm`    | a live terminal                     |
| `web`       | `backend::web`          | a WebGL2 canvas in a browser        |
| `ui`        | `ui`, `widgets`, `text` | picking, focus, controls, `bevy_ui` |
| `2d`        | `sprite`                | world-space glyphs and pixel art    |
| `3d`        | `mesh`                  | GPU readback of 3d cameras          |
| `test-util` | `testing`               | input injection, frame snapshots    |

The default is `crossterm` and `ui`. `TerminalPlugins` adds the plugins of the
core and of `ui`: what a terminal, a browser and a headless test share. An app
adds its backend after the group, because a backend takes the terminal or the
page and presents through the core. It adds `2d` and `3d` itself, because those
pipelines need cameras and scenes the app owns.

```mermaid
flowchart LR
    core["core<br/>render, raster, widget, terminal, input"]
    crossterm["crossterm<br/>backend::crossterm"]
    web["web<br/>backend::web"]
    ui["ui<br/>ui, widgets, text"]
    sprite["2d<br/>sprite"]
    mesh["3d<br/>mesh"]
    testing["test-util<br/>testing"]
    group(["TerminalPlugins"])

    crossterm --> core
    web --> core
    ui --> core
    sprite --> core
    mesh --> core
    testing --> core
    group -.-> core
    group -.-> ui
```

## Frame pipeline

Every frame takes the same path. Terminal-relevant data is extracted from the
main world into a render sub-app, rasterized into one buffer per camera,
composited into one frame, and presented as a diff.

```mermaid
flowchart TB
    world["main world<br/>cameras, widgets, nodes, sprites, meshes"]

    subgraph subapp["terminal render sub-app"]
        extract["Extract<br/>main world to render world"]
        rasterize["Rasterize<br/>world-space pass, then ui pass"]
        composite["Composite<br/>merge, post-process, downsample"]
        present["Present<br/>diff against the previous frame"]
    end

    backend["ratatui Backend"]

    world --> extract --> rasterize
    rasterize -->|camera buffers| composite
    composite -->|frame buffer| present
    present -->|changed cells| backend
```

A terminal camera is a Bevy `Camera` placed in the cell grid: the whole
terminal, a fixed rect, a strip docked to an edge, or what the docks leave.
Cameras split the terminal the way they split a window, and composite in
`Camera::order`. A cell has a size in pixels, so layout, picking, projection
and anything else that reasons in a window's pixels see the terminal as a
window.

## Input path

A backend reports what its terminal said, and plurimus writes the messages a
windowing backend would have written for a window. Everything above that line is
Bevy's.

```mermaid
sequenceDiagram
    participant T as terminal or browser
    participant B as backend
    participant S as input sink
    participant P as bevy_picking
    participant U as ui
    participant W as widget

    T->>B: key, mouse, paste, focus, resize
    B->>S: TerminalInput
    Note over S: fills in physical keys, releases,<br/>and modifier keys
    S->>P: KeyboardInput, CursorMoved,<br/>MouseButtonInput, WindowEvent
    P->>U: hover map, pointer events
    U->>W: hits, capture, focus, scroll
    W-->>U: Activate, ValueChange
    Note over U,W: the app observes the same events
```

For side effects no `Backend` method expresses, such as a clipboard copy, a
window title or a cursor shape, an app writes `TerminalRequest` messages, and
the installed backend serves them.

## Modules

| module               | owns                                                |
| -------------------- | --------------------------------------------------- |
| `render`             | sub-app phases, cameras, compositing, the presenter |
| `raster`             | halfblock and braille grids, colour downsampling    |
| `widget`             | `UiWidget`, its area, camera, visibility and order  |
| `terminal`           | size, cell size, cursor, requests, clipboard        |
| `input`              | the input sink, modifiers, synthesized key releases |
| `backend::crossterm` | terminal takeover and restore, event pump, requests |
| `backend::web`       | the canvas, the page's run loop, browser input      |
| `ui`                 | picking, focus, scrolling, overlays, theming        |
| `ui::node`           | `bevy_ui` layout and text drawn into cells          |
| `widgets`            | buttons, sliders, lists, tabs, menus, tables        |
| `text`               | the text engine, a field and a multi-line editor    |
| `sprite`             | glyphs and pixels placed by `Transform`             |
| `mesh`               | a headless render stack, 3d images turned to cells  |
| `testing`            | input injection, clipboard readback, snapshots      |
| `prelude`            | the everyday set for a glob import                  |

## Rules

1. **One presenter.** While plurimus holds the terminal, only the presenter
   writes to it. Everything else produces drawable data or asks for a side
   effect through a request.
2. **Bevy's types are the vocabulary.** Cameras, input messages, pointer events,
   interaction state (`Hovered`, `Pressed`, `Checked`), control events
   (`Activate`, `ValueChange`) and ordering (`ZIndex`, `GlobalZIndex`) are
   Bevy's own. Plurimus does not mirror a type Bevy already has.
3. **Terminal and desktop parity.** A `bevy_ui` tree and its upstream widgets
   behave the same in a terminal and a window. Where a terminal lacks a fact a
   window reports, plurimus derives it; it does not change the API.
4. **One order.** Widgets and `bevy_ui` nodes draw and pick in one stack built
   from the entity tree, the way `bevy_ui` stacks a window.
5. **The core stands alone.** Nothing always compiled needs a real terminal, so
   any `Backend`, a test buffer included, runs the whole pipeline.
6. **Idle frames are cheap.** Widgets redraw when their state changes, and the
   presenter writes only the cells that differ.
7. **One path per item.** Every plurimus item has one module path, and the
   prelude is the only second one. An upstream type the API is written in is
   re-exported in the module that uses it: `Key` in `ui::keys`, `Activate` and
   `ValueChange` at `ui`, the `bevy_ui_widgets` markers in `widgets`. The
   upstream crates themselves are re-exported once, at the root, for everything
   else.

## Public API

Plurimus follows semantic versioning. A type that models an open vocabulary (one
that terminals define, or that grows with an app's needs) is
`#[non_exhaustive]`, and keeps a way to be built from outside: `Default` and
public fields, a constructor, or `const fn with_*` methods. A type stays
exhaustive when an app must handle every case to be correct, so that a new case
fails to compile instead of falling into a `_` arm. Traits are sealed only where
an outside implementation would be a mistake; `TerminalWidget` stays open, since
implementing it is how a widget outside ratatui's `Widget` joins the pipeline.

## Dependencies

- Bevy 0.20, as granular crates and never the `bevy` umbrella. The render
  stack is a dependency of `3d` alone.
- Ratatui: `ratatui-core` for the cell model and the `Backend` seam,
  `ratatui-widgets` and `ratatui-textarea` under `ui`.
- crossterm under `crossterm`; ratzilla and the wasm-bindgen crates
  under `web`.

The minimum supported Rust version is the one Bevy 0.20 sets.

## Testing

Tests drive whole apps headlessly. A test builds a real `App`, injects input the
way a backend reports it, advances frames, and asserts on the composed frame,
all without a terminal. Unit tests live beside the code, integration tests are
one binary per module, and every example compiles as a test. CI checks
formatting, runs clippy and rustdoc with warnings denied, and runs the tests,
which also fail on an orphaned snapshot. It builds every feature alone and
checks that the render stack stays under `3d` and the terminal under
`crossterm`. It compares the public API with the latest release, so a
breaking change fails. It also checks the wasm target, the minimum Rust
version, the package as crates.io receives it, the docs as docs.rs builds them,
typos, cargo-deny, cargo-shear and the workflows themselves. It runs on every
change and once a day, and reports coverage without failing on it. The 3d tests
need a GPU and run by hand.
