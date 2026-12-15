use bevy_input::ButtonState;
use bevy_input::keyboard::Key;
use crossterm::event::{
    KeyCode as CtKeyCode, KeyEvent, KeyEventKind, KeyModifiers as CtModifiers, MouseButton,
    MouseEvent, MouseEventKind,
};

use crossterm::event::Event;

use crate::input::{InputCapabilities, InputSystems, KeyModifiers};
use crate::terminal::{TerminalResized, TerminalSize};
use bevy_app::{App, First};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::{IntoScheduleConfigs, Local, Res, World};
use bevy_ecs::system::{IntoSystem, System};
use bevy_input::ButtonInput;
use bevy_input::keyboard::KeyCode;
use bevy_window::Window;

use super::{
    EventSinks, TerminalPointer, autorepeat_press_at, convert_key, convert_mouse,
    learn_capabilities, pump_events, report_handoff,
};

fn key_event(code: CtKeyCode, kind: KeyEventKind) -> Event {
    let mut key = KeyEvent::new(code, CtModifiers::NONE);
    key.kind = kind;
    Event::Key(key)
}

fn held(code: CtKeyCode) -> [Event; 2] {
    [
        key_event(code, KeyEventKind::Release),
        key_event(code, KeyEventKind::Press),
    ]
}

const MOVED: Event = Event::Mouse(MouseEvent {
    kind: MouseEventKind::Moved,
    column: 1,
    row: 1,
    modifiers: CtModifiers::NONE,
});

#[test]
fn a_release_then_press_of_one_key_is_the_repeat_it_is() {
    assert_eq!(autorepeat_press_at(&held(CtKeyCode::Char('w'))), Some(1));
}

#[test]
fn a_mouse_report_between_the_two_does_not_break_the_pair() {
    let [release, press] = held(CtKeyCode::Right);
    let batch = [release, MOVED, MOVED, press];
    assert_eq!(
        autorepeat_press_at(&batch),
        Some(3),
        "the events between the pair keep their own places"
    );
}

#[test]
fn another_key_between_the_two_does_break_the_pair() {
    let [release, press] = held(CtKeyCode::Char('w'));
    let batch = [
        release,
        key_event(CtKeyCode::Char('d'), KeyEventKind::Press),
        press,
    ];
    assert_eq!(autorepeat_press_at(&batch), None);
}

#[test]
fn a_release_that_ends_a_hold_stays_a_release() {
    let release = key_event(CtKeyCode::Char('w'), KeyEventKind::Release);
    assert_eq!(autorepeat_press_at(std::slice::from_ref(&release)), None);
    assert_eq!(autorepeat_press_at(&[release, MOVED]), None);
}

#[test]
fn a_press_first_is_never_the_start_of_a_pair() {
    let batch = [
        key_event(CtKeyCode::Char('w'), KeyEventKind::Press),
        key_event(CtKeyCode::Char('w'), KeyEventKind::Release),
    ];
    assert_eq!(autorepeat_press_at(&batch), None);
}

#[test]
fn converts_char_with_modifiers() {
    let key = KeyEvent::new(CtKeyCode::Char('q'), CtModifiers::CONTROL);
    let message = convert_key(key).unwrap();
    assert_eq!(message.key, Key::Character("q".into()));
    assert!(message.modifiers.ctrl);
    assert!(!message.modifiers.alt);
    assert_eq!(message.state, ButtonState::Pressed);
    assert!(!message.repeat);
}

// A shifted symbol keeps whatever the terminal said: `:` and `;` are
// different characters, and nothing in the event says which key was hit.
#[test]
fn shift_is_restored_on_back_tab_and_letters_and_kept_as_sent_on_symbols() {
    let (none, shift) = (CtModifiers::NONE, CtModifiers::SHIFT);
    let character = |text: &str| Key::Character(text.into());
    let cases = [
        (CtKeyCode::BackTab, none, Key::Tab, true),
        (CtKeyCode::BackTab, shift, Key::Tab, true),
        (CtKeyCode::Char('W'), none, character("W"), true),
        (CtKeyCode::Char('W'), shift, character("W"), true),
        (CtKeyCode::Char('w'), none, character("w"), false),
        (CtKeyCode::Char(':'), none, character(":"), false),
        (CtKeyCode::Char(':'), shift, character(":"), true),
        (CtKeyCode::Tab, none, Key::Tab, false),
    ];
    for (code, modifiers, key, is_shifted) in cases {
        let message = convert_key(KeyEvent::new(code, modifiers)).unwrap();
        assert_eq!(message.key, key, "{code:?} {modifiers:?}");
        assert_eq!(
            message.modifiers.shift, is_shifted,
            "{code:?} {modifiers:?}"
        );
    }
}

#[test]
fn key_codes_convert_to_their_key_or_are_dropped() {
    use crossterm::event::ModifierKeyCode;

    let (none, press, release) = (
        CtModifiers::NONE,
        KeyEventKind::Press,
        KeyEventKind::Release,
    );
    let pressed = |key| Some((key, ButtonState::Pressed));
    let released = |key| Some((key, ButtonState::Released));
    let cases = [
        (CtKeyCode::KeypadBegin, none, press, None),
        (CtKeyCode::CapsLock, none, press, pressed(Key::CapsLock)),
        (CtKeyCode::NumLock, none, release, released(Key::NumLock)),
        (CtKeyCode::ScrollLock, none, press, pressed(Key::ScrollLock)),
        (
            CtKeyCode::Modifier(ModifierKeyCode::RightShift),
            CtModifiers::SHIFT,
            release,
            released(Key::Shift),
        ),
        (
            CtKeyCode::Modifier(ModifierKeyCode::IsoLevel3Shift),
            none,
            press,
            None,
        ),
        (CtKeyCode::F(0), none, press, None),
        (CtKeyCode::F(1), none, press, pressed(Key::F1)),
        (CtKeyCode::F(12), none, press, pressed(Key::F12)),
        (CtKeyCode::F(13), none, press, None),
    ];
    for (code, modifiers, kind, expected) in cases {
        let mut event = KeyEvent::new(code, modifiers);
        event.kind = kind;
        let converted = convert_key(event).map(|message| (message.key, message.state));
        assert_eq!(converted, expected, "{code:?} {kind:?}");
    }
}

#[test]
fn converts_mouse_kinds_to_the_sinks_terms() {
    assert_eq!(
        convert_mouse(MouseEventKind::Down(MouseButton::Left)),
        TerminalPointer::Button(crate::input::MouseButton::Left, ButtonState::Pressed)
    );
    assert_eq!(
        convert_mouse(MouseEventKind::Drag(MouseButton::Left)),
        TerminalPointer::Moved
    );
    assert_eq!(
        convert_mouse(MouseEventKind::ScrollDown),
        TerminalPointer::Wheel(0, -1)
    );
    assert_eq!(
        convert_mouse(MouseEventKind::ScrollLeft),
        TerminalPointer::Wheel(1, 0)
    );
}

fn learned(batch: &[Event]) -> InputCapabilities {
    learn_capabilities(batch, InputCapabilities::none())
}

#[test]
fn a_release_proves_releases_and_nothing_else() {
    let batch = [
        key_event(CtKeyCode::Char('a'), KeyEventKind::Press),
        key_event(CtKeyCode::Char('a'), KeyEventKind::Release),
    ];
    assert_eq!(
        learned(&batch),
        InputCapabilities::none().with_key_release(true)
    );
}

#[test]
fn a_modifier_key_proves_modifier_keys_and_nothing_else() {
    let shift = CtKeyCode::Modifier(crossterm::event::ModifierKeyCode::LeftShift);
    assert_eq!(
        learned(&[key_event(shift, KeyEventKind::Press)]),
        InputCapabilities::none().with_modifier_keys(true)
    );
}

#[test]
fn a_press_proves_nothing_and_nothing_is_unlearned() {
    let press = [key_event(CtKeyCode::Char('a'), KeyEventKind::Press)];
    assert_eq!(learned(&press), InputCapabilities::none());

    let known = InputCapabilities::none()
        .with_key_release(true)
        .with_modifier_keys(true);
    assert_eq!(learn_capabilities(&press, known), known);
}

// The sink reads what the pump learns; bevy refuses the pair at
// initialization, which no injected test reaches.
#[test]
fn the_pump_shares_its_resources_with_the_sink() {
    IntoSystem::into_system(pump_events).initialize(&mut World::new());
}

/// A key held on the first frame, and a hand-off reported on the second
/// with the terminal measured at `measured`.
fn app_handing_off(measured: (u16, u16)) -> App {
    let mut app = App::new();
    app.add_plugins((crate::render::CorePlugin, crate::input::TermPlugin));
    app.insert_resource(TerminalSize::new(10, 2));
    app.add_systems(
        First,
        (move |mut sinks: EventSinks, size: Res<TerminalSize>, mut frame: Local<u8>| {
            match *frame {
                0 => sinks.input.key(
                    Key::Character("a".into()),
                    ButtonState::Pressed,
                    false,
                    KeyModifiers::none(),
                ),
                1 => report_handoff(&mut sinks, *size, Ok(measured)),
                _ => {}
            }
            *frame += 1;
        })
        .in_set(InputSystems::Pump),
    );
    app.update();
    app
}

// The other work received the key's release, so the app must not keep it
// held, and the terminal is back in front.
#[test]
fn a_hand_off_releases_held_keys_and_leaves_the_window_focused() {
    let mut app = app_handing_off((10, 2));
    assert!(
        app.world()
            .resource::<ButtonInput<KeyCode>>()
            .pressed(KeyCode::KeyA)
    );

    app.update();

    assert!(
        !app.world()
            .resource::<ButtonInput<KeyCode>>()
            .pressed(KeyCode::KeyA)
    );
    let mut windows = app.world_mut().query::<&Window>();
    assert!(windows.single(app.world()).unwrap().focused);
}

#[test]
fn a_hand_off_reports_a_size_that_changed_meanwhile() {
    let mut resized = app_handing_off((12, 3));
    let mut unchanged = app_handing_off((10, 2));
    let sizes_written = |app: &mut App| -> Vec<TerminalResized> {
        app.world_mut()
            .resource_mut::<Messages<TerminalResized>>()
            .drain()
            .collect()
    };
    sizes_written(&mut resized);
    sizes_written(&mut unchanged);

    resized.update();
    unchanged.update();

    assert_eq!(sizes_written(&mut resized), [TerminalResized::new(12, 3)]);
    assert_eq!(sizes_written(&mut unchanged), []);
}
