//! Serving [`TerminalRequest`]s through the terminal writer.
//!
//! Written during extraction, which runs inside the sub-app world with the
//! main world lent in - so one system reaches both the requests and the
//! backend, and nothing has to be parked in between.
//!
//! The write flushes itself rather than leaning on the presenter's: the
//! presenter skips both draw and flush when no cell differs, and a copy
//! usually changes nothing on screen, so a shared flush would strand the
//! escape until some later redraw.

use std::io::{self, Write};

use crate::render::{Extract, TerminalContext};
use crate::terminal::{ClipboardTarget, TerminalCursorStyle, TerminalRequest};
use bevy_ecs::error::Result as BevyResult;
use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::{Local, Res, ResMut, Resource};
use bevy_log::{warn, warn_once};
use crossterm::clipboard::{ClipboardSelection, ClipboardType, CopyToClipboard};
use crossterm::cursor::SetCursorStyle;
use crossterm::queue;
use crossterm::terminal::SetTitle;
use ratatui_crossterm::CrosstermBackend;

/// Longest base64 payload tmux forwards; past it the sequence is truncated
/// rather than refused, so plurimus refuses instead - a clipboard holding
/// most of what was copied is worse than one holding none of it.
const OSC52_MAX_BASE64: usize = 74_994;

/// Whether [`CrosstermPlugin::clipboard`](crate::backend::crossterm::CrosstermPlugin::clipboard)
/// allowed copying.
#[derive(Resource, Debug, Clone, Copy)]
pub(crate) struct ClipboardEnabled(pub(crate) bool);

/// The cursor shape last asked of the terminal, so an unchanged one costs
/// no escape sequence. `None` is a shape nobody knows.
///
/// Starts at the default because the terminal starts at the user's own
/// shape, so a first frame asking for it writes nothing.
#[derive(Resource, Debug, Clone, Copy)]
pub(crate) struct PreviousCursorStyle(Option<TerminalCursorStyle>);

impl PreviousCursorStyle {
    /// After other work had the terminal, which may have left any shape.
    pub(crate) const UNKNOWN: Self = Self(None);
}

impl Default for PreviousCursorStyle {
    fn default() -> Self {
        Self(Some(TerminalCursorStyle::default()))
    }
}

/// The title last asked for, which taking the terminal back after a
/// hand-off sends again: handing it over gave the window back its own.
#[derive(Resource, Debug, Default)]
pub(crate) struct LastTitle(pub(crate) Option<String>);

/// Reads through a cursor of its own, so any other reader of the stream
/// still sees every request.
pub(crate) fn write_terminal_requests<W: Write + Send + Sync + 'static>(
    requests: Extract<Res<Messages<TerminalRequest>>>,
    mut cursor: Local<MessageCursor<TerminalRequest>>,
    mut context: ResMut<TerminalContext<CrosstermBackend<W>>>,
    clipboard: Res<ClipboardEnabled>,
    mut title: ResMut<LastTitle>,
) -> BevyResult {
    let requests = cursor.read(&requests);
    // The backend is itself a `Write` forwarding to the terminal writer,
    // which is the stable way in; `writer_mut` is behind ratatui's unstable
    // `backend-writer` feature.
    serve(&mut context.backend, requests, clipboard.0, &mut title.0)?;
    Ok(())
}

/// Queues every request and flushes once if any of them wrote, keeping the
/// last title in `title`.
///
/// A request the terminal cannot be asked for - copying with the capability
/// switched off, or an oversized payload - is dropped rather than failing the
/// frame.
fn serve<'a>(
    writer: &mut impl Write,
    requests: impl IntoIterator<Item = &'a TerminalRequest>,
    clipboard: bool,
    title: &mut Option<String>,
) -> io::Result<()> {
    let mut wrote = false;
    for request in requests {
        wrote |= match request {
            TerminalRequest::CopyToClipboard {
                content,
                destination,
            } => write_copy(writer, content, *destination, clipboard)?,
            TerminalRequest::SetTitle(asked) => {
                queue!(writer, SetTitle(asked))?;
                title.get_or_insert_default().clone_from(asked);
                true
            }
        };
    }
    if wrote {
        writer.flush()?;
    }
    Ok(())
}

/// Sets the cursor shape, which no `Backend` method reaches.
///
/// Position and visibility are the presenter's; only the shape needs a
/// crossterm-specific sequence, and a terminal is free to ignore it.
pub(crate) fn write_cursor_style<W: Write + Send + Sync + 'static>(
    wanted: Extract<Res<TerminalCursorStyle>>,
    mut context: ResMut<TerminalContext<CrosstermBackend<W>>>,
    mut previous: ResMut<PreviousCursorStyle>,
) -> BevyResult {
    let wanted = **wanted;
    if previous.0 == Some(wanted) {
        return Ok(());
    }
    previous.0 = Some(wanted);
    crate::backend::crossterm::context::mark_shape_written();
    let writer = &mut context.backend;
    queue!(writer, cursor_style(wanted))?;
    writer.flush()?;
    Ok(())
}

/// A shape this backend has no escape for falls back to the user's own.
const fn cursor_style(style: TerminalCursorStyle) -> SetCursorStyle {
    match style {
        TerminalCursorStyle::BlinkingBlock => SetCursorStyle::BlinkingBlock,
        TerminalCursorStyle::SteadyBlock => SetCursorStyle::SteadyBlock,
        TerminalCursorStyle::BlinkingUnderline => SetCursorStyle::BlinkingUnderScore,
        TerminalCursorStyle::SteadyUnderline => SetCursorStyle::SteadyUnderScore,
        TerminalCursorStyle::BlinkingBar => SetCursorStyle::BlinkingBar,
        TerminalCursorStyle::SteadyBar => SetCursorStyle::SteadyBar,
        _ => SetCursorStyle::DefaultUserShape,
    }
}

fn write_copy(
    writer: &mut impl Write,
    content: &str,
    destination: ClipboardTarget,
    enabled: bool,
) -> io::Result<bool> {
    if !enabled {
        warn_once!(
            "a clipboard write was dropped; enable it with CrosstermPlugin::clipboard(true)"
        );
        return Ok(false);
    }
    let encoded = base64_len(content.len());
    if encoded > OSC52_MAX_BASE64 {
        warn!(
            "dropped a {encoded}-byte clipboard write; OSC 52 carries at most \
             {OSC52_MAX_BASE64} base64 bytes before it is truncated in transit"
        );
        return Ok(false);
    }
    queue!(
        writer,
        CopyToClipboard {
            content,
            destination: ClipboardSelection(vec![clipboard_type(destination)]),
        }
    )?;
    Ok(true)
}

const fn clipboard_type(target: ClipboardTarget) -> ClipboardType {
    match target {
        ClipboardTarget::Clipboard => ClipboardType::Clipboard,
        ClipboardTarget::Primary => ClipboardType::Primary,
    }
}

/// Base64 encodes three bytes into four, padded to a multiple of four, so
/// the length is known without paying for the encoding.
const fn base64_len(bytes: usize) -> usize {
    bytes.div_ceil(3) * 4
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use crate::ratatui_core::layout::Position;
    use crate::ratatui_core::text::Line;
    use crate::render::{
        CorePlugin, PresenterPlugin, TerminalCamera, TerminalRenderApp, TerminalRenderAppExt,
    };
    use crate::terminal::{TerminalCursor, TerminalSize};
    use crate::widget::UiWidget;
    use bevy_app::{App, Last};
    use bevy_ecs::prelude::{IntoScheduleConfigs, MessageWriter, run_once};

    use std::sync::atomic::AtomicUsize;

    use crate::backend::crossterm::handoff::{Handoffs, repaint_after_handoff};
    use crate::terminal::{LastCopied, RequestSystems};

    use super::*;

    /// A buffered writer the test keeps a handle on, so bytes can be read
    /// back without ratatui's unstable `backend-writer` accessors.
    ///
    /// Buffered on purpose: the real tty writer is a `BufWriter`, so a
    /// sequence that is written but never flushed reaches nobody, and a
    /// write-through double would hide exactly that.
    #[derive(Clone, Default)]
    struct SharedWriter(Arc<Mutex<Buffered>>);

    #[derive(Default)]
    struct Buffered {
        pending: Vec<u8>,
        flushed: Vec<u8>,
    }

    impl SharedWriter {
        /// Only what actually left the buffer.
        fn written(&self) -> String {
            let buffered = self.0.lock().expect("writer lock");
            String::from_utf8(buffered.flushed.clone()).expect("escape sequences are utf-8")
        }
    }

    impl Write for SharedWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0
                .lock()
                .expect("writer lock")
                .pending
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            let mut buffered = self.0.lock().expect("writer lock");
            let pending = std::mem::take(&mut buffered.pending);
            buffered.flushed.extend(pending);
            Ok(())
        }
    }

    /// The plugin's extract systems over a writer the test reads, with a
    /// hand-off count of the test's own.
    fn app_serving_requests(clipboard: bool) -> (App, SharedWriter) {
        let writer = SharedWriter::default();
        let mut app = App::new();
        app.add_plugins((CorePlugin, crate::input::TermPlugin));
        app.insert_resource(TerminalSize::new(10, 2));
        app.add_plugins(PresenterPlugin::new(CrosstermBackend::new(writer.clone())));
        app.add_extract_systems(
            (
                repaint_after_handoff::<SharedWriter>,
                (
                    write_terminal_requests::<SharedWriter>,
                    write_cursor_style::<SharedWriter>,
                ),
            )
                .chain(),
        );
        let handoffs = Box::leak(Box::new(AtomicUsize::new(0)));
        app.sub_app_mut(TerminalRenderApp)
            .insert_resource(Handoffs::new(handoffs))
            .insert_resource(ClipboardEnabled(clipboard))
            .insert_resource(PreviousCursorStyle::default())
            .insert_resource(LastTitle::default());
        (app, writer)
    }

    fn hand_off(app: &App) {
        app.sub_app(TerminalRenderApp)
            .world()
            .resource::<Handoffs>()
            .bump();
    }

    fn served(requests: &[TerminalRequest], clipboard: bool) -> String {
        let mut writer = Vec::new();
        serve(&mut writer, requests, clipboard, &mut None).expect("serve into a Vec");
        String::from_utf8(writer).expect("escape sequences are utf-8")
    }

    #[test]
    fn a_copy_becomes_osc52_with_the_base64_of_its_content() {
        // "hi" base64-encodes to "aGk=".
        let written = served(&[TerminalRequest::copy("hi")], true);

        assert!(written.contains("\x1b]52;c;aGk="), "{written:?}");
    }

    #[test]
    fn the_destination_picks_the_selection_character() {
        let primary = TerminalRequest::CopyToClipboard {
            content: "hi".into(),
            destination: ClipboardTarget::Primary,
        };

        assert!(served(&[primary], true).contains("]52;p;"));
        assert!(served(&[TerminalRequest::copy("hi")], true).contains("]52;c;"));
    }

    // The flag is the only place a refusal can live, so it has to refuse.
    #[test]
    fn a_copy_writes_nothing_while_the_capability_is_off() {
        assert_eq!(served(&[TerminalRequest::copy("hi")], false), "");
    }

    // A truncated clipboard is worse than an empty one: the user pastes
    // something that looks whole.
    #[test]
    fn an_oversized_copy_is_dropped_rather_than_truncated() {
        let huge = "x".repeat(OSC52_MAX_BASE64);

        assert_eq!(served(&[TerminalRequest::copy(huge)], true), "");
    }

    #[test]
    fn a_title_needs_no_capability_flag() {
        assert!(
            served(&[TerminalRequest::SetTitle("plurimus".into())], false).contains("plurimus")
        );
    }

    #[test]
    fn requests_are_written_in_the_order_they_were_sent() {
        let written = served(
            &[
                TerminalRequest::SetTitle("first".into()),
                TerminalRequest::copy("hi"),
            ],
            true,
        );

        let title = written.find("first").expect("the title");
        let copy = written.find("]52;").expect("the copy");
        assert!(title < copy, "one channel keeps their order: {written:?}");
    }

    // Against a table rather than the same arithmetic, which would only
    // prove the expression equals itself.
    #[test]
    fn base64_length_matches_what_encoding_would_produce() {
        for (bytes, expected) in [(0, 0), (1, 4), (2, 4), (3, 4), (4, 8), (6, 8), (7, 12)] {
            assert_eq!(base64_len(bytes), expected, "{bytes} bytes");
        }
    }

    // A copy changes nothing on screen, so a request that rode the
    // presenter's flush would sit in the writer until some later redraw.
    #[test]
    fn a_request_reaches_the_terminal_on_a_frame_that_draws_nothing() {
        let (mut app, writer) = app_serving_requests(true);
        app.update();
        let before = writer.written();

        app.world_mut().write_message(TerminalRequest::copy("hi"));
        app.update();

        let after = writer.written();
        assert!(
            after.len() > before.len() && after.contains("]52;c;aGk="),
            "nothing on screen moved, so only the request itself explains new bytes: {after:?}"
        );
    }

    #[test]
    fn a_request_is_served_once_and_not_replayed() {
        let (mut app, writer) = app_serving_requests(true);
        app.world_mut().write_message(TerminalRequest::copy("hi"));
        app.update();
        let after_first = writer.written();

        app.update();

        assert_eq!(writer.written(), after_first, "a second frame repeats it");
    }

    #[test]
    fn a_served_request_stays_readable_by_other_readers() {
        let (mut app, _writer) = app_serving_requests(true);
        app.world_mut().write_message(TerminalRequest::copy("hi"));
        app.update();

        let requests = app.world().resource::<Messages<TerminalRequest>>();
        let mut cursor = MessageCursor::default();
        let seen: Vec<_> = cursor.read(requests).collect();
        assert_eq!(seen, [&TerminalRequest::copy("hi")]);
    }

    #[test]
    fn a_copy_written_after_the_echo_is_echoed_the_next_frame() {
        let (mut app, _writer) = app_serving_requests(true);
        app.add_systems(
            Last,
            (|mut requests: MessageWriter<TerminalRequest>| {
                requests.write(TerminalRequest::copy("late"));
            })
            .run_if(run_once)
            .after(RequestSystems::Echo),
        );
        app.update();
        app.update();

        assert_eq!(
            app.world().resource::<LastCopied>().0.as_deref(),
            Some("late")
        );
    }

    #[test]
    fn a_shape_reaches_the_terminal_and_the_default_takes_it_back() {
        let (mut app, writer) = app_serving_requests(false);
        app.update();
        // DECSCUSR is the only ` q`-terminated sequence here; the frame's
        // own clear and cursor hide are not it.
        assert!(
            !writer.written().contains(" q"),
            "the terminal starts at its own shape, so nothing is asked: {:?}",
            writer.written()
        );

        *app.world_mut().resource_mut::<TerminalCursorStyle>() = TerminalCursorStyle::SteadyBar;
        app.update();

        assert!(
            writer.written().contains("\x1b[6 q"),
            "{:?}",
            writer.written()
        );

        *app.world_mut().resource_mut::<TerminalCursorStyle>() = TerminalCursorStyle::Default;
        app.update();

        assert!(
            writer.written().ends_with("\x1b[0 q"),
            "a bar stays a bar unless the default is asked for: {:?}",
            writer.written()
        );
    }

    #[test]
    fn an_unchanged_shape_is_not_reissued() {
        let (mut app, writer) = app_serving_requests(false);
        *app.world_mut().resource_mut::<TerminalCursorStyle>() =
            TerminalCursorStyle::BlinkingUnderline;
        app.update();
        let after_first = writer.written();

        app.update();

        assert_eq!(
            writer.written(),
            after_first,
            "a settled shape costs nothing"
        );
    }

    // Each side caches exactly what it applies: the presenter the cell, this
    // backend the shape. Pairing them would reissue a move whenever a shape
    // changed, and a shape whenever a caret moved.
    #[test]
    fn a_shape_change_moves_no_cursor() {
        let (mut app, writer) = app_serving_requests(false);
        app.world_mut().resource_mut::<TerminalCursor>().cell = Some(Position::new(3, 1));
        app.update();
        let after_placing = writer.written();

        *app.world_mut().resource_mut::<TerminalCursorStyle>() = TerminalCursorStyle::SteadyBar;
        app.update();

        let added = writer.written()[after_placing.len()..].to_owned();
        assert!(
            added.contains(" q"),
            "the shape reaches the terminal: {added:?}"
        );
        assert!(
            !added.contains("\x1b[2;4H") && !added.contains("\x1b[?25h"),
            "and asks for no move or show: {added:?}"
        );
    }
    // A hand-off leaves the terminal showing what the other work drew, with
    // its own cursor shape and title, while nothing on the app's side moved.
    #[test]
    fn a_hand_off_repaints_the_frame_and_reissues_the_shape_and_title() {
        let (mut app, writer) = app_serving_requests(false);
        app.world_mut().spawn(TerminalCamera::default());
        app.world_mut().spawn(UiWidget::new(Line::from("cells")));
        app.world_mut()
            .write_message(TerminalRequest::SetTitle("notes".into()));
        *app.world_mut().resource_mut::<TerminalCursorStyle>() = TerminalCursorStyle::SteadyBar;
        app.update();
        let before = writer.written().len();

        hand_off(&app);
        app.update();

        let after = &writer.written()[before..];
        for (what, sequence) in [
            ("the frame, cleared", "\x1b[2J"),
            ("the frame's cells", "cells"),
            ("the shape", "\x1b[6 q"),
            ("the title", "notes"),
        ] {
            assert!(after.contains(sequence), "{what}: {after:?}");
        }
    }

    #[test]
    fn without_a_hand_off_an_idle_frame_writes_nothing() {
        let (mut app, writer) = app_serving_requests(false);
        app.world_mut()
            .write_message(TerminalRequest::SetTitle("notes".into()));
        *app.world_mut().resource_mut::<TerminalCursorStyle>() = TerminalCursorStyle::SteadyBar;
        app.update();
        let before = writer.written();

        app.update();

        assert_eq!(writer.written(), before);
    }

    // The other work may leave a shape of its own, so even the default the
    // app has not changed is asked for again.
    #[test]
    fn a_hand_off_asks_for_the_default_shape_again() {
        let (mut app, writer) = app_serving_requests(false);
        app.update();
        let before = writer.written().len();

        hand_off(&app);
        app.update();

        let after = &writer.written()[before..];
        assert!(after.contains("\x1b[0 q"), "{after:?}");
    }
}
