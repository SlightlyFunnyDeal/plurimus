//! A notes browser that hands the terminal to other programs and takes it
//! back: Enter edits the selected note in `$VISUAL` or `$EDITOR` (`vi` if
//! neither is set), `v` pages it in `$PAGER` (`less`), and `p` runs a
//! password prompt that keeps the browser on screen. Up and down choose a
//! note, `q` or ctrl-c quits.
//!
//! The prompt is the `HANDOFF_COMMAND` environment variable, run by `sh`
//! with no stdin and its output read back, as a library calling a
//! password command would run it. The default asks on `/dev/tty` and
//! answers how many characters it read.
//!
//! Press ctrl-c inside `less`: the pager takes it, and the browser,
//! which ignores it while the terminal is handed over, is still there
//! after.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use bevy_app::{App, AppExit, ScheduleRunnerPlugin, Startup, Update};
use bevy_ecs::prelude::{
    Commands, Component, DetectChanges, IntoScheduleConfigs, MessageReader, MessageWriter, Query,
    Res, ResMut, Resource, With,
};
use plurimus::backend::crossterm::{CrosstermPlugin, Handoff, with_terminal_released};
use plurimus::bevy_input::ButtonState;
use plurimus::bevy_input::keyboard::{Key, KeyboardInput};
use plurimus::input::HeldModifiers;
use plurimus::ratatui_core::buffer::Buffer;
use plurimus::ratatui_core::layout::{Constraint, Layout, Rect};
use plurimus::ratatui_core::style::{Modifier, Style};
use plurimus::ratatui_core::widgets::{StatefulWidget, Widget};
use plurimus::render::{CorePlugin, TerminalCamera};
use plurimus::widget::UiWidget;
use ratatui_widgets::block::Block;
use ratatui_widgets::list::{List, ListState};
use ratatui_widgets::paragraph::{Paragraph, Wrap};
use tempfile::TempDir;

const SEEDS: [(&str, &str); 3] = [
    (
        "groceries.md",
        "# Groceries\n\n- oat milk\n- lemons\n- rye bread\n",
    ),
    (
        "ideas.md",
        "# Ideas\n\nA notes browser that hands the terminal to the editor\nand takes it back.\n",
    ),
    (
        "meeting.md",
        "# Monday\n\n- ship the hand-off\n- write the changelog\n",
    ),
];

/// Asks on the terminal while its own stdin is null, so it must open
/// `/dev/tty`, the way a pinentry run by a password command does.
const DEFAULT_PROMPT: &str = r#"printf '\033[999;1H\033[2Kpassphrase: ' > /dev/tty
stty -echo < /dev/tty
IFS= read -r secret < /dev/tty
stty echo < /dev/tty
printf '%s' "$secret" | wc -c"#;

fn main() -> io::Result<AppExit> {
    let notes = Notes::seeded()?;
    let mut app = App::new();
    app.add_plugins((
        ScheduleRunnerPlugin::run_loop(Duration::from_millis(16)),
        CorePlugin,
        CrosstermPlugin::default(),
    ));
    app.insert_resource(notes);
    app.add_systems(Startup, spawn_view);
    app.add_systems(Update, (handle_keys, redraw).chain());
    Ok(app.run())
}

/// The notes on disk, which one is chosen, and what the last hand-off did.
#[derive(Resource)]
struct Notes {
    dir: TempDir,
    names: Vec<String>,
    selected: usize,
    preview: String,
    status: String,
}

impl Notes {
    /// A temporary directory holding a few notes, removed on exit.
    fn seeded() -> io::Result<Self> {
        let dir = tempfile::tempdir()?;
        for (name, text) in SEEDS {
            fs::write(dir.path().join(name), text)?;
        }
        let mut notes = Self {
            dir,
            names: SEEDS.iter().map(|(name, _)| (*name).to_owned()).collect(),
            selected: 0,
            preview: String::new(),
            status: "enter edits, v pages, p asks for a passphrase, q quits".into(),
        };
        notes.read_selected();
        Ok(notes)
    }

    fn selected_path(&self) -> PathBuf {
        self.dir.path().join(&self.names[self.selected])
    }

    /// Reads the chosen note again, which the editor may have changed.
    fn read_selected(&mut self) {
        self.preview = fs::read_to_string(self.selected_path())
            .unwrap_or_else(|error| format!("could not read the note: {error}"));
    }

    fn select(&mut self, step: isize) {
        self.selected = self
            .selected
            .saturating_add_signed(step)
            .min(self.names.len().saturating_sub(1));
        self.read_selected();
    }
}

#[derive(Component)]
struct View;

fn spawn_view(mut commands: Commands, notes: Res<Notes>) {
    commands.spawn(TerminalCamera::default());
    commands.spawn((View, UiWidget::new(NotesView::of(&notes))));
}

fn redraw(notes: Res<Notes>, mut view: Query<&mut UiWidget, With<View>>) {
    if notes.is_changed() {
        for mut widget in &mut view {
            *widget = UiWidget::new(NotesView::of(&notes));
        }
    }
}

fn handle_keys(
    mut keys: MessageReader<KeyboardInput>,
    held: HeldModifiers,
    mut notes: ResMut<Notes>,
    mut exit: MessageWriter<AppExit>,
) {
    for key in keys.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        let ctrl = held.get().ctrl;
        match &key.logical_key {
            Key::ArrowUp => notes.select(-1),
            Key::ArrowDown => notes.select(1),
            Key::Enter if !key.repeat => {
                let path = notes.selected_path();
                let editor = program(&["VISUAL", "EDITOR"], "vi");
                notes.status = finished(&editor, edit_or_page(&editor, &path));
                notes.read_selected();
            }
            Key::Character(c) if c == "v" && !ctrl && !key.repeat => {
                let pager = program(&["PAGER"], "less");
                notes.status = finished(&pager, edit_or_page(&pager, &notes.selected_path()));
            }
            Key::Character(c) if c == "p" && !ctrl && !key.repeat => {
                notes.status = prompt();
            }
            Key::Character(c) if (c == "q" && !ctrl) || (c == "c" && ctrl) => {
                exit.write(AppExit::Success);
            }
            _ => {}
        }
    }
}

/// The program the first set variable names, with its arguments, or
/// `fallback`.
fn program(variables: &[&str], fallback: &str) -> String {
    variables
        .iter()
        .filter_map(|variable| std::env::var(variable).ok())
        .find(|program| !program.trim().is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}

/// Runs `program` on `path` with the terminal handed to it, leaving the
/// screen so it gets the whole terminal.
fn edit_or_page(program: &str, path: &Path) -> io::Result<std::process::ExitStatus> {
    let mut words = program.split_whitespace();
    let name = words.next().unwrap_or_default();
    with_terminal_released(Handoff::default(), || {
        Command::new(name).args(words).arg(path).status()
    })?
}

fn finished(program: &str, status: io::Result<std::process::ExitStatus>) -> String {
    match status {
        Ok(status) if status.success() => format!("back from {program}"),
        Ok(status) => format!("{program} exited with {status}"),
        Err(error) => format!("could not run {program}: {error}"),
    }
}

/// Runs the prompt with the browser kept on screen: it may draw nothing,
/// as a password command does when the secret is cached.
fn prompt() -> String {
    let command = std::env::var("HANDOFF_COMMAND").unwrap_or_else(|_| DEFAULT_PROMPT.to_owned());
    let ran = with_terminal_released(Handoff::default().with_keep_screen(true), || {
        Command::new("sh")
            .arg("-c")
            .arg(&command)
            .stdin(Stdio::null())
            .stderr(Stdio::inherit())
            .output()
    });
    match ran.and_then(|output| output) {
        Ok(output) if output.status.success() => format!(
            "the prompt answered {:?}",
            String::from_utf8_lossy(&output.stdout).trim()
        ),
        Ok(output) => format!("the prompt exited with {}", output.status),
        Err(error) => format!("could not run the prompt: {error}"),
    }
}

/// What the browser shows: the notes, the chosen one's text, and a status
/// line.
struct NotesView {
    names: Vec<String>,
    selected: usize,
    preview: String,
    status: String,
}

impl NotesView {
    fn of(notes: &Notes) -> Self {
        Self {
            names: notes.names.clone(),
            selected: notes.selected,
            preview: notes.preview.clone(),
            status: notes.status.clone(),
        }
    }
}

impl Widget for &NotesView {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        let [main, status] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);
        let [list, preview] =
            Layout::horizontal([Constraint::Length(20), Constraint::Min(1)]).areas(main);
        StatefulWidget::render(
            List::new(self.names.iter().map(String::as_str))
                .block(Block::bordered().title("notes"))
                .highlight_style(Style::new().add_modifier(Modifier::REVERSED)),
            list,
            buffer,
            &mut ListState::default().with_selected(Some(self.selected)),
        );
        Paragraph::new(self.preview.as_str())
            .wrap(Wrap { trim: false })
            .block(Block::bordered().title(self.names[self.selected].as_str()))
            .render(preview, buffer);
        Paragraph::new(self.status.as_str()).render(status, buffer);
    }
}

#[cfg(test)]
mod tests {
    use super::{Notes, handle_keys, redraw, spawn_view};
    use bevy_app::{App, Startup, Update};
    use bevy_ecs::prelude::IntoScheduleConfigs;
    use plurimus::bevy_input::keyboard::Key;
    use plurimus::input::TermPlugin;
    use plurimus::render::CorePlugin;
    use plurimus::terminal::TerminalSize;
    use plurimus::testing::{composed_frame, write_key};

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((CorePlugin, TermPlugin));
        app.insert_resource(TerminalSize::new(60, 12));
        app.insert_resource(Notes::seeded().expect("a temporary directory"));
        app.add_systems(Startup, spawn_view);
        app.add_systems(Update, (handle_keys, redraw).chain());
        app.update();
        app
    }

    #[test]
    fn the_browser_lists_the_notes_and_previews_the_first() {
        let frame = composed_frame(&app());

        for name in ["groceries.md", "ideas.md", "meeting.md"] {
            assert!(frame.contains(name), "{name} missing:\n{frame}");
        }
        assert!(frame.contains("oat milk"), "{frame}");
    }

    #[test]
    fn choosing_a_note_previews_it() {
        let mut app = app();

        write_key(&mut app, Key::ArrowDown);
        app.update();

        let frame = composed_frame(&app);
        assert!(frame.contains("takes it back"), "{frame}");
        assert!(!frame.contains("oat milk"), "{frame}");
    }
}
