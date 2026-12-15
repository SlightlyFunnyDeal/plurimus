//! Handing the terminal to other work and taking it back: an editor, a
//! pager, a shell, or a password prompt that draws on the terminal.
//!
//! [`context`](super::context) releases and retakes the terminal; this file
//! is the call an app makes, and how the frame learns the terminal came
//! back. The frame waits while the work runs, so nothing reads input or
//! draws meanwhile, and the systems here compare a count of hand-offs with
//! the one they saw last.

use std::io::{self, Write};
use std::sync::atomic::{AtomicUsize, Ordering};

use bevy_ecs::error::Result as BevyResult;
use bevy_ecs::prelude::{Local, Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use crossterm::queue;
use crossterm::terminal::SetTitle;
use ratatui_crossterm::CrosstermBackend;

use super::context;
use super::request::{LastTitle, PreviousCursorStyle};
use crate::render::{Presented, TerminalContext};

/// How [`with_terminal_released`] hands the terminal over.
///
/// The default gives the shell its screen back while the work runs, which
/// is what an editor, a pager or a shell wants.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Handoff {
    /// Keeps the alternate screen, with the last frame drawn on it, and the
    /// app's window title while the terminal is handed over, so work that
    /// may draw nothing - a command that prompts only when a password is
    /// not cached - does not flash the shell's screen.
    pub keep_screen: bool,
}

impl Handoff {
    /// Sets [`keep_screen`](Self::keep_screen).
    #[must_use]
    pub const fn with_keep_screen(mut self, keep_screen: bool) -> Self {
        self.keep_screen = keep_screen;
        self
    }
}

/// Runs `work` with the terminal handed back, then takes the terminal again.
///
/// For work that needs the terminal while it runs: an editor, a pager, a
/// shell, or a password prompt such as a curses pinentry. Call it from a
/// system. Everything [`CrosstermPlugin`](super::CrosstermPlugin) set up is
/// undone first - raw mode, the alternate screen, mouse capture, bracketed
/// paste, focus reporting, the kitty keyboard flags, the cursor shape and
/// the window title - and set up again once `work` returns. The next frame
/// repaints every cell, and reports a focus loss and regain, which releases
/// every key and button held when the terminal was handed over, as a window
/// reports when another program takes the keyboard. A size changed while
/// away arrives as a resize.
///
/// `work` is any blocking code. It need not start a program itself: waiting
/// on a thread that runs one works the same.
///
/// The programs `work` runs may leave replies to their own terminal queries
/// behind, which would read as keys once they exit. Taking the terminal
/// back waits for the terminal to answer a query of its own, then discards
/// everything that came before, keys typed meanwhile included. A terminal
/// that never answers costs a two-second wait, as at startup.
///
/// # The frame waits
///
/// The frame does not advance while `work` runs: nothing reads input and
/// nothing draws, so `work`'s programs have the terminal to themselves.
/// Nothing here times `work` out, so `work` that waits on something without
/// a timeout brings its own. When the frame resumes, `Time<Real>` has
/// advanced by the whole call, and `Time<Virtual>` by at most its
/// `max_delta`, 250 ms by default.
///
/// # Ctrl+C
///
/// With raw mode off, Ctrl+C in a program that keeps the terminal's signals
/// on reaches every process in the foreground group, this one included. On
/// unix, SIGINT and SIGQUIT are therefore ignored while `work` runs, as C's
/// `system()` ignores them, and handed back after. That covers this process
/// only: a child started before the call keeps its own handlers. On Windows
/// a console Ctrl+C is not handled.
///
/// # Keeping the screen
///
/// With [`Handoff::with_keep_screen`] the last frame stays up. A program
/// that switches screens itself, as curses programs do, returns to the main
/// screen when it exits, and that screen then stays up until `work` ends.
///
/// When plurimus does not hold the terminal - no `CrosstermPlugin` was
/// built, the terminal was restored, or this call is inside another call's
/// `work` - `work` simply runs.
///
/// ```no_run
/// use std::path::Path;
/// use std::process::{Command, ExitStatus};
///
/// use plurimus::backend::crossterm::{Handoff, with_terminal_released};
///
/// fn edit(path: &Path) -> std::io::Result<ExitStatus> {
///     with_terminal_released(Handoff::default(), || {
///         Command::new("vi").arg(path).status()
///     })?
/// }
/// ```
///
/// # Errors
///
/// Fails when the terminal cannot be taken back, for example because it was
/// closed. `work`'s result is dropped then, and what was set up again is
/// undone as the app exits.
pub fn with_terminal_released<T>(handoff: Handoff, work: impl FnOnce() -> T) -> io::Result<T> {
    if !context::is_held() {
        return Ok(work());
    }
    context::hand_over(handoff.keep_screen);
    let done = {
        #[cfg(unix)]
        let _ignored = interrupts::Ignored::new();
        work()
    };
    context::take_back()?;
    Ok(done)
}

/// A count of hand-offs that took the terminal back, which both worlds read
/// to notice one, and its value when the app was built: a hand-off in a
/// startup system comes before any frame looks.
#[derive(Resource, Clone, Copy)]
pub(crate) struct HandoffCounter {
    count: &'static AtomicUsize,
    built_at: usize,
}

impl HandoffCounter {
    pub(crate) fn new(count: &'static AtomicUsize) -> Self {
        Self {
            count,
            built_at: count.load(Ordering::Relaxed),
        }
    }

    /// The terminal's own count.
    pub(crate) fn terminal() -> Self {
        Self::new(context::retaken())
    }

    /// Counts a hand-off, as taking the terminal back does.
    #[cfg(test)]
    pub(crate) fn bump(&self) {
        self.count.fetch_add(1, Ordering::Relaxed);
    }
}

/// Notices the terminal being taken back.
#[derive(SystemParam)]
pub(crate) struct TakenBack<'w, 's> {
    counter: Res<'w, HandoffCounter>,
    seen: Local<'s, Option<usize>>,
}

impl TakenBack<'_, '_> {
    /// Whether a hand-off took the terminal back since the last call, or
    /// for the first call, since the app was built.
    pub(crate) fn since_last_call(&mut self) -> bool {
        let count = self.counter.count.load(Ordering::Relaxed);
        self.seen.replace(count).unwrap_or(self.counter.built_at) != count
    }
}

/// Repaints the terminal after a hand-off: the presenter forgets what it
/// drew, and the cursor shape and the title go out again, since handing the
/// terminal over reset the one and gave the window back its own.
pub(crate) fn repaint_after_handoff<W: Write + Send + Sync + 'static>(
    mut taken_back: TakenBack,
    mut presented: Presented,
    mut style: ResMut<PreviousCursorStyle>,
    title: Res<LastTitle>,
    mut context: ResMut<TerminalContext<CrosstermBackend<W>>>,
) -> BevyResult {
    if !taken_back.since_last_call() {
        return Ok(());
    }
    presented.forget();
    *style = PreviousCursorStyle::default();
    if let Some(title) = &title.0 {
        let writer = &mut context.backend;
        queue!(writer, SetTitle(title))?;
        writer.flush()?;
    }
    Ok(())
}

#[cfg(unix)]
mod interrupts {
    use std::{mem, ptr};

    /// SIGINT and SIGQUIT ignored while it lives, and handed back to what
    /// they were when it drops, unwinding included.
    pub(super) struct Ignored([(libc::c_int, Option<libc::sigaction>); 2]);

    impl Ignored {
        pub(super) fn new() -> Self {
            Self([libc::SIGINT, libc::SIGQUIT].map(|signal| (signal, ignore(signal))))
        }
    }

    impl Drop for Ignored {
        fn drop(&mut self) {
            for (signal, previous) in &self.0 {
                if let Some(previous) = previous {
                    // SAFETY: `previous` is the action the kernel reported
                    // for `signal`, so it is valid to install again.
                    unsafe {
                        libc::sigaction(*signal, previous, ptr::null_mut());
                    }
                }
            }
        }
    }

    /// Ignores `signal`, answering what it did before, or `None` when the
    /// kernel refused and nothing changed.
    fn ignore(signal: libc::c_int) -> Option<libc::sigaction> {
        // SAFETY: a zeroed `sigaction` is a valid value (no flags, an empty
        // mask, `SIG_DFL`), both outlive the calls, and `SIG_IGN` installs
        // no handler that could run.
        unsafe {
            let mut ignore: libc::sigaction = mem::zeroed();
            ignore.sa_sigaction = libc::SIG_IGN;
            libc::sigemptyset(&raw mut ignore.sa_mask);
            let mut previous: libc::sigaction = mem::zeroed();
            (libc::sigaction(signal, &raw const ignore, &raw mut previous) == 0).then_some(previous)
        }
    }

    #[cfg(test)]
    mod tests {
        use std::{mem, ptr};

        use super::Ignored;

        fn disposition(signal: libc::c_int) -> libc::sighandler_t {
            // SAFETY: a null new action only reads the current one.
            unsafe {
                let mut current: libc::sigaction = mem::zeroed();
                libc::sigaction(signal, ptr::null(), &raw mut current);
                current.sa_sigaction
            }
        }

        #[test]
        fn interrupts_are_ignored_while_it_lives_and_handed_back_after() {
            let before = [disposition(libc::SIGINT), disposition(libc::SIGQUIT)];
            {
                let _ignored = Ignored::new();
                assert_eq!(
                    [disposition(libc::SIGINT), disposition(libc::SIGQUIT)],
                    [libc::SIG_IGN, libc::SIG_IGN]
                );
            }
            assert_eq!(
                [disposition(libc::SIGINT), disposition(libc::SIGQUIT)],
                before
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy_ecs::system::SystemId;
    use bevy_ecs::world::World;

    use super::*;

    #[test]
    fn work_simply_runs_when_no_terminal_is_held() {
        assert!(!context::is_held(), "no test takes a terminal over");

        assert_eq!(with_terminal_released(Handoff::default(), || 7).unwrap(), 7);
    }

    fn looking_at(count: &'static AtomicUsize) -> (World, SystemId<(), bool>) {
        let mut world = World::new();
        world.insert_resource(HandoffCounter::new(count));
        let look = world.register_system(|mut taken_back: TakenBack| taken_back.since_last_call());
        (world, look)
    }

    #[test]
    fn a_hand_off_is_seen_once() {
        static HANDOFFS: AtomicUsize = AtomicUsize::new(3);
        let (mut world, look) = looking_at(&HANDOFFS);

        assert!(!world.run_system(look).unwrap(), "earlier apps' hand-offs");
        HANDOFFS.fetch_add(1, Ordering::Relaxed);
        assert!(world.run_system(look).unwrap());
        assert!(!world.run_system(look).unwrap(), "seen already");
    }

    #[test]
    fn a_hand_off_before_the_first_frame_is_seen() {
        static HANDOFFS: AtomicUsize = AtomicUsize::new(3);
        let (mut world, look) = looking_at(&HANDOFFS);

        HANDOFFS.fetch_add(1, Ordering::Relaxed);

        assert!(world.run_system(look).unwrap());
    }
}
