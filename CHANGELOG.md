# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.2.0] - 2026-12-17

Handing the terminal to an editor, a pager or a password prompt, and taking
it back.

### Added

- `backend::crossterm::with_terminal_released(handoff, work)` hands the
  terminal to other work and takes it back: an editor, a pager, a shell, or
  a password prompt such as a curses pinentry. Everything `CrosstermPlugin`
  set up is undone while `work` runs, and set up again after it. The next
  frame redraws every cell and sends the cursor shape and the window title
  again. It also reports a focus loss and regain, which releases every key
  held when the terminal was handed over. A size that changed meanwhile
  arrives as `TerminalResized`.
- Replies the other programs leave in the terminal's input, and keys typed
  while they ran, are discarded instead of read as keys.
- `Handoff` says how the terminal is handed over. By default the shell gets
  its screen back. `Handoff::with_keep_screen(true)` keeps the app's last
  frame and its window title up, for work that may draw nothing, such as a
  password command whose secret is cached.
- On unix, Ctrl+C and Ctrl+\ pressed in the other work do not end the
  app: SIGINT and SIGQUIT are ignored while `work` runs, as C's `system()`
  ignores them.
- The `handoff` example, a notes browser: Enter edits a note in `$VISUAL`
  or `$EDITOR`, `v` pages it in `$PAGER`, and `p` runs a password prompt
  that keeps the screen.

## [1.1.0] - 2026-12-13

Toasts, and modals that shield only what is stacked beneath them.

### Added

- Toasts in `widgets`: short messages stacked in a corner that never take
  focus. `toast(kind, message)` builds one as a `bevy_ui` node tree, so it
  draws the same in a terminal and in a window. Spawned as children of a
  `ToastStack`, toasts are capped at the stack's maximum, the oldest
  leaving first.
- A toast leaves when its life runs out: its kind's by default, or its own
  through `Toast::lasting` and `Toast::sticky`. A timed toast shows the time
  it has left as a run along its bottom border.
- `ToastKind` is an open set with info, success, warning and error built
  in. `ToastTheme` gives each kind a `ToastLook`: its colours, its
  countdown's colour and its life. Info and success last 4 seconds, a
  warning 8, and an error stays until it is dismissed.
- A click dismisses a toast, and a `ToastKeys` press (Escape by default)
  that no focused widget took dismisses the newest. A toast that expires,
  is evicted or is dismissed sends `ToastDismissed` with its
  `ToastDismissCause` first.
- `toast_action(label, key)` puts a button on a toast that sends `Activate`
  when clicked, or when its key is pressed while its toast is the newest
  offering it. Actions never take focus.
- A toast stays clickable while a modal is open, and clicking it leaves the
  modal open.

### Changed

- An open modal shields only what is stacked beneath it. Anything drawn
  above it, whether by `GlobalZIndex`, as a later root or on a camera with a
  higher `Camera::order`, can be clicked and scrolled while it is open,
  inside its rect or out, and doing so leaves it open. A press or a wheel
  tick dismisses only outside every open modal and over nothing stacked
  above them. An app's own layer lifted above its modals is now reachable
  through them; to keep it blocked, stack it beneath them. A modal with no
  `GlobalZIndex` that later roots are drawn over now picks under them too;
  lift it, for example to `Popover::Z`.
- A `bevy_ui` node carrying `ModalOpen` is a modal root, confining input by
  its laid-out rect. Before, a modal root needed a `UiWidget` with a
  `UiArea`.

### Fixed

- Where cameras overlap, a wheel tick goes to the widget on the camera drawn
  last. Before, the stack alone ranked widgets across cameras.
- A press outside an open modal dismisses it while no terminal camera is
  active, as long as the modal has a camera of its own.

## [1.0.0] - 2026-12-07

Initial release.
