//! A terminal reports nothing while unfocused, so the release of a key or
//! button held across a focus loss is one no backend will ever send. What has
//! to be true is an ordering claim only an assembled app can prove: the release
//! covers keys pressed in the losing frame too, since alt-tab's own keys arrive
//! in that batch.
//!
//! With no backend attached the app claims every capability, so the focus tests
//! run on the tier that expires nothing - the one where the held-key registry
//! has only this path to be drained by.

use std::time::Duration;

use bevy_app::App;
use bevy_input::ButtonInput;
use bevy_input::keyboard::KeyCode;
use plurimus::input::{InputCapabilities, MouseButton, ReleaseTimeout, TermPlugin};
use plurimus::render::CorePlugin;
use plurimus::testing::{
    character, send_focus, send_press_at, write_focus, write_key, write_press_at,
};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((CorePlugin, TermPlugin));
    app
}

fn is_held(app: &App, code: KeyCode) -> bool {
    app.world().resource::<ButtonInput<KeyCode>>().pressed(code)
}

#[test]
fn losing_focus_ends_a_hold_the_terminal_never_will() {
    let mut app = app();
    write_key(&mut app, character('w'));
    app.update();
    assert!(is_held(&app, KeyCode::KeyW));

    send_focus(&mut app, false);
    assert!(
        !is_held(&app, KeyCode::KeyW),
        "the key is still down after the terminal stopped reporting it"
    );
}

// The press and the focus loss in one frame is the alt-tab a key triggers:
// the release must still win, since it is written after the press is
// recorded - and in that same frame.
#[test]
fn a_key_pressed_in_the_losing_frame_does_not_survive_it() {
    let mut app = app();
    write_key(&mut app, character('w'));
    write_focus(&mut app, false);
    app.update();

    assert!(!is_held(&app, KeyCode::KeyW));
}

fn is_button_held(app: &App) -> bool {
    app.world()
        .resource::<ButtonInput<MouseButton>>()
        .pressed(MouseButton::Left)
}

#[test]
fn losing_focus_ends_a_button_hold_too() {
    let mut app = app();
    send_press_at(&mut app, 2, 2);
    assert!(is_button_held(&app));

    send_focus(&mut app, false);
    assert!(!is_button_held(&app));
}

#[test]
fn a_button_pressed_in_the_losing_frame_does_not_survive_it() {
    let mut app = app();
    write_press_at(&mut app, 2, 2);
    write_focus(&mut app, false);
    app.update();

    assert!(!is_button_held(&app));
}

// A legacy terminal never reports a release, so a key nothing releases
// ends after `ReleaseTimeout`; one that reports releases is left to them.
#[test]
fn a_held_key_expires_only_where_the_terminal_sends_no_release() {
    let legacy = InputCapabilities::none();
    let kitty = InputCapabilities::none().with_key_release(true);
    let hour = Duration::from_secs(3600);
    let cases = [
        (legacy, Duration::ZERO, false),
        (legacy, hour, true),
        (kitty, Duration::ZERO, true),
    ];
    for (capabilities, timeout, is_still_held) in cases {
        let mut app = app();
        app.insert_resource(capabilities);
        app.insert_resource(ReleaseTimeout(timeout));

        write_key(&mut app, character('w'));
        app.update();

        assert_eq!(
            is_held(&app, KeyCode::KeyW),
            is_still_held,
            "{capabilities:?} after {timeout:?}"
        );
    }
}
