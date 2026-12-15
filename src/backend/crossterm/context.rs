//! Terminal lifecycle: raw mode, alternate screen, input modes, and
//! restoration.
//!
//! Every mode entered here has to be undone, including when the process dies
//! badly, so restoration is idempotent and installed as a panic hook rather
//! than left to a `Drop`. Color depth is detected from the environment at the
//! same time; what the keyboard reports is learned later, from what arrives.

use std::fmt;
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::raster::ColorDepth;
use crate::terminal::TerminalSize;
use bevy_ecs::prelude::Resource;
use crossterm::cursor::{Hide, SetCursorStyle, Show};
use crossterm::event::{
    DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
    EnableFocusChange, EnableMouseCapture, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{Command, execute, queue};
use ratatui_crossterm::CrosstermBackend;

/// The terminal plurimus took over.
///
/// Restore runs from panic hooks with no app state, so it lives here.
static TERMINAL: TerminalState = TerminalState::new();

/// What was done to the terminal, so that restoring undoes it only if it
/// was done.
///
/// Restoring takes each flag rather than reading it: a panic restores from
/// the hook and again as the world drops, and a second pop would take an
/// entry pushed by whatever ran before this process.
struct TerminalState {
    kitty_pushed: AtomicBool,
    shape_written: AtomicBool,
    title_pushed: AtomicBool,
}

impl TerminalState {
    const fn new() -> Self {
        Self {
            kitty_pushed: AtomicBool::new(false),
            shape_written: AtomicBool::new(false),
            title_pushed: AtomicBool::new(false),
        }
    }

    /// Queues the alternate screen, the hidden cursor and the saved title.
    fn queue_screen(&self, writer: &mut impl Write) -> io::Result<()> {
        queue!(writer, EnterAlternateScreen, Hide, PushTitle)?;
        self.title_pushed.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Queues the input modes, kitty's after the screen they belong to:
    /// a terminal keeps one stack of keyboard flags per screen.
    fn queue_input_modes(
        &self,
        writer: &mut impl Write,
        kitty: bool,
        mouse: bool,
        paste: bool,
    ) -> io::Result<()> {
        if kitty {
            queue!(
                writer,
                PushKeyboardEnhancementFlags(
                    KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                        | KeyboardEnhancementFlags::REPORT_EVENT_TYPES
                        | KeyboardEnhancementFlags::REPORT_ALTERNATE_KEYS
                        | KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES
                )
            )?;
            self.kitty_pushed.store(true, Ordering::Relaxed);
        }
        if mouse {
            queue!(writer, EnableMouseCapture)?;
        }
        if paste {
            queue!(writer, EnableBracketedPaste)?;
        }
        // Unconditional: mode 1004 reports nothing about the user and costs
        // nothing, and a focus loss is what releases every held key.
        queue!(writer, EnableFocusChange)?;
        Ok(())
    }

    /// Undoes every mode the setup entered and flushes, best-effort: a write
    /// that fails leaves the rest to be tried. Keeping the screen keeps the
    /// alternate screen and the saved title.
    fn release(&self, writer: &mut impl Write, leave_screen: bool) {
        if self.kitty_pushed.swap(false, Ordering::Relaxed) {
            let _ = queue!(writer, PopKeyboardEnhancementFlags);
        }
        if self.shape_written.swap(false, Ordering::Relaxed) {
            let _ = queue!(writer, SetCursorStyle::DefaultUserShape);
        }
        if leave_screen && self.title_pushed.swap(false, Ordering::Relaxed) {
            let _ = queue!(writer, PopTitle);
        }
        let _ = queue!(
            writer,
            DisableMouseCapture,
            DisableBracketedPaste,
            DisableFocusChange
        );
        if leave_screen {
            let _ = queue!(writer, LeaveAlternateScreen);
        }
        let _ = execute!(writer, Show);
    }
}

/// XTWINOPS 22;0: saves the icon name and the window title, the pair
/// crossterm's `SetTitle` replaces with OSC 0. The escape that reads a title
/// back is widely disabled as a data-exfiltration risk, so the terminal's own
/// stack is the only reliable way to hand it back.
struct PushTitle;

impl Command for PushTitle {
    fn write_ansi(&self, f: &mut impl fmt::Write) -> fmt::Result {
        f.write_str("\x1b[22;0t")
    }

    #[cfg(windows)]
    fn execute_winapi(&self) -> io::Result<()> {
        Ok(())
    }
}

/// XTWINOPS 23;0: restores what [`PushTitle`] saved.
struct PopTitle;

impl Command for PopTitle {
    fn write_ansi(&self, f: &mut impl fmt::Write) -> fmt::Result {
        f.write_str("\x1b[23;0t")
    }

    #[cfg(windows)]
    fn execute_winapi(&self) -> io::Result<()> {
        Ok(())
    }
}

/// Restores the terminal when the render world is torn down.
#[derive(Resource)]
pub(crate) struct RestoreOnDrop;

impl Drop for RestoreOnDrop {
    fn drop(&mut self) {
        restore();
    }
}

pub(crate) fn mark_shape_written() {
    TERMINAL.shape_written.store(true, Ordering::Relaxed);
}

pub(crate) fn init<W: Write + Send + Sync + 'static>(
    mut writer: W,
    mouse: bool,
    paste: bool,
) -> io::Result<(CrosstermBackend<W>, TerminalSize, ColorDepth)> {
    terminal::enable_raw_mode()?;
    let kitty = terminal::supports_keyboard_enhancement().unwrap_or(false);
    TERMINAL.queue_screen(&mut writer)?;
    TERMINAL.queue_input_modes(&mut writer, kitty, mouse, paste)?;
    writer.flush()?;
    let (cols, rows) = terminal::size()?;
    Ok((
        CrosstermBackend::new(writer),
        TerminalSize::new(cols, rows),
        detect_color_depth(),
    ))
}

fn detect_color_depth() -> ColorDepth {
    color_depth_from_env(
        std::env::var("COLORTERM").ok().as_deref(),
        std::env::var("TERM").ok().as_deref(),
    )
}

fn color_depth_from_env(colorterm: Option<&str>, term: Option<&str>) -> ColorDepth {
    match (colorterm, term) {
        (Some("truecolor" | "24bit"), _) => ColorDepth::TrueColor,
        (_, Some(term)) if term.contains("256color") => ColorDepth::Ansi256,
        _ => ColorDepth::Ansi16,
    }
}

#[cfg(unix)]
pub(crate) fn open_tty() -> io::Result<std::fs::File> {
    std::fs::File::options().write(true).open("/dev/tty")
}

/// Chains terminal restoration in front of the current panic hook.
///
/// [`CrosstermPlugin`](crate::backend::crossterm::CrosstermPlugin) installs this automatically; call it
/// directly only when building a custom terminal lifecycle.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        restore();
        previous(panic_info);
    }));
}

/// Restores the terminal taken over by [`CrosstermPlugin`](crate::backend::crossterm::CrosstermPlugin).
///
/// Idempotent and best-effort - safe to call from `atexit` hooks or other
/// abnormal-exit paths that bypass Rust's drop order (a C library calling
/// `exit()`, `std::process::exit`). Targets the controlling terminal when
/// available (falling back to stdout), which is also where crossterm
/// applies raw mode - restoration works even when stdout is redirected.
pub fn restore() {
    TERMINAL.release(&mut restore_writer(), true);
    let _ = terminal::disable_raw_mode();
}

fn restore_writer() -> Box<dyn Write> {
    #[cfg(unix)]
    if let Ok(tty) = open_tty() {
        return Box::new(tty);
    }
    Box::new(io::stdout())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colorterm_truecolor_wins_then_term_256color_then_ansi16_is_the_floor() {
        let cases = [
            (
                Some("truecolor"),
                Some("xterm-256color"),
                ColorDepth::TrueColor,
            ),
            (Some("24bit"), None, ColorDepth::TrueColor),
            (None, Some("xterm-256color"), ColorDepth::Ansi256),
            (Some("yes"), Some("screen-256color"), ColorDepth::Ansi256),
            (None, Some("xterm"), ColorDepth::Ansi16),
            (None, Some("linux"), ColorDepth::Ansi16),
            (None, None, ColorDepth::Ansi16),
            (None, Some("dumb"), ColorDepth::Ansi16),
        ];
        for (colorterm, term, expected) in cases {
            assert_eq!(
                color_depth_from_env(colorterm, term),
                expected,
                "COLORTERM={colorterm:?} TERM={term:?}"
            );
        }
    }

    fn ansi(command: &impl Command) -> String {
        let mut written = String::new();
        command
            .write_ansi(&mut written)
            .expect("write into a String");
        written
    }

    #[test]
    fn the_title_stack_saves_and_restores_icon_and_window_together() {
        assert_eq!(ansi(&PushTitle), "\x1b[22;0t");
        assert_eq!(ansi(&PopTitle), "\x1b[23;0t");
    }

    fn queued(kitty: bool, mouse: bool, paste: bool) -> String {
        let mut writer = Vec::new();
        TerminalState::new()
            .queue_input_modes(&mut writer, kitty, mouse, paste)
            .expect("queue into a Vec");
        String::from_utf8(writer).expect("escape sequences are utf-8")
    }

    // Mode 1004 is the only thing that makes a terminal report focus, and
    // nothing else emits it: mouse capture sends 1000/1002/1003/1015/1006.
    #[test]
    fn focus_reporting_is_enabled_whatever_else_is_asked_for() {
        assert!(
            queued(false, false, false).contains("\x1b[?1004h"),
            "a focus loss is never reported without it"
        );
        assert!(queued(true, true, true).contains("\x1b[?1004h"));
    }

    #[test]
    fn the_optional_modes_stay_optional() {
        let none = queued(false, false, false);
        assert!(!none.contains("?1000h"), "mouse capture is off: {none:?}");
        assert!(!none.contains("?2004h"), "bracketed paste is off: {none:?}");

        let all = queued(false, true, true);
        assert!(all.contains("?1000h") && all.contains("?2004h"));
    }
    /// A record that has done all three things restoring undoes.
    fn taken_over() -> TerminalState {
        let state = TerminalState::new();
        state.kitty_pushed.store(true, Ordering::Relaxed);
        state.shape_written.store(true, Ordering::Relaxed);
        state.title_pushed.store(true, Ordering::Relaxed);
        state
    }

    fn released(state: &TerminalState, leave_screen: bool) -> String {
        let mut writer = Vec::new();
        state.release(&mut writer, leave_screen);
        String::from_utf8(writer).expect("escape sequences are utf-8")
    }

    // Pinned whole: kitty's flags must come off before the screen they were
    // pushed on is left, and the cursor is shown last.
    #[test]
    fn restoring_undoes_everything_in_order() {
        let expected = [
            ansi(&PopKeyboardEnhancementFlags),
            ansi(&SetCursorStyle::DefaultUserShape),
            ansi(&PopTitle),
            ansi(&DisableMouseCapture),
            ansi(&DisableBracketedPaste),
            ansi(&DisableFocusChange),
            ansi(&LeaveAlternateScreen),
            ansi(&Show),
        ]
        .concat();

        assert_eq!(released(&taken_over(), true), expected);
    }

    #[test]
    fn restoring_twice_pops_nothing_the_second_time() {
        let state = taken_over();
        released(&state, true);

        let again = released(&state, true);

        assert!(
            !again.contains(&ansi(&PopKeyboardEnhancementFlags))
                && !again.contains(&ansi(&PopTitle)),
            "a second pop takes what ran before this process pushed: {again:?}"
        );
    }

    #[test]
    fn keeping_the_screen_keeps_the_alternate_screen_and_the_title() {
        let state = taken_over();

        let kept = released(&state, false);

        assert!(
            !kept.contains(&ansi(&LeaveAlternateScreen)) && !kept.contains(&ansi(&PopTitle)),
            "{kept:?}"
        );
        assert!(
            kept.contains(&ansi(&PopKeyboardEnhancementFlags))
                && kept.contains(&ansi(&DisableMouseCapture)),
            "the input modes go either way: {kept:?}"
        );
        assert!(
            state.title_pushed.load(Ordering::Relaxed),
            "the title is still the app's, so restoring later pops it"
        );
    }

    #[test]
    fn the_setup_pushes_kitty_flags_on_the_screen_it_entered() {
        let state = TerminalState::new();
        let mut writer = Vec::new();
        state.queue_screen(&mut writer).expect("queue into a Vec");
        state
            .queue_input_modes(&mut writer, true, false, false)
            .expect("queue into a Vec");
        let written = String::from_utf8(writer).expect("escape sequences are utf-8");

        let entered = written.find("\x1b[?1049h").expect("the alternate screen");
        let pushed = written.find("\x1b[>").expect("the kitty flags");
        assert!(entered < pushed, "{written:?}");
        assert!(state.kitty_pushed.load(Ordering::Relaxed));
        assert!(state.title_pushed.load(Ordering::Relaxed));
    }
}
