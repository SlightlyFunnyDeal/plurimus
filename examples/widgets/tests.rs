use bevy_app::App;
use bevy_color::Color;
use bevy_ecs::prelude::Without;
use bevy_ui::widget::Text;
use bevy_ui::{BackgroundColor, Node};
use plurimus::bevy_input::keyboard::Key;
use plurimus::bevy_input_focus::{InputFocus, IsFocused};
use plurimus::bevy_text::EditableText;
use plurimus::input::{InputCapabilities, KeyModifiers};
use plurimus::terminal::TerminalSize;
use plurimus::testing::{
    character, click, composed_frame, press_key, press_key_with, scroll_at, set_focus,
};
use plurimus::ui::ComputedWidgetArea;
use plurimus::ui::modal::ModalOpen;
use plurimus::ui::node::ComputedNodeRect;
use plurimus::ui::scroll::ScrollArea;
use plurimus::ui::style::UiLabel;
use plurimus::widgets::{MenuButton, Pane, RadioGroup, SliderValue, Toast};

use super::*;

const THEMED_FOCUSABLES: usize = 11;

const TEST_SIZE: TerminalSize = TerminalSize::new(100, 32);

fn headless_app() -> App {
    let mut app = App::new();
    app.insert_resource(TEST_SIZE);
    add_demo(&mut app);
    // Twice: nodes are picked against the previous frame's layout, so
    // nothing on the bevy_ui side is clickable after one tick.
    app.update();
    app.update();
    app
}

fn is_pane_highlighted(app: &mut App, title: &str) -> bool {
    let world = app.world_mut();
    let mut panes = world.query_filtered::<(Entity, &UiLabel), With<Pane>>();
    let pane = panes
        .iter(world)
        .find(|(_, label)| label.0.to_string() == title)
        .map(|(pane, _)| pane)
        .expect("pane exists");
    world.is_focus_within(pane)
}

// The radio group keeps its arrows, so the loop is entered from the top:
// up from the button reaches the group.
#[test]
fn wraparound_edge_loops_focus_between_ends() {
    let mut app = headless_app();
    let button = single::<(With<Button>, Without<MenuButton>, Without<Node>)>(&mut app);
    let group = single::<(With<RadioGroup>, Without<Node>)>(&mut app);
    click_center(&mut app, button);

    press_key(&mut app, Key::ArrowUp);
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(group));

    press_key(&mut app, Key::ArrowUp);
    assert_eq!(app.world().resource::<DemoState>().themed.radio, "pop");
}

#[test]
fn focus_highlights_the_pane_holding_it() {
    let mut app = headless_app();
    assert!(!is_pane_highlighted(&mut app, "controls"));

    click(&mut app, 3, 2);
    assert!(is_pane_highlighted(&mut app, "controls"));
}

fn themed_slider(app: &App) -> f32 {
    app.world().resource::<DemoState>().themed.slider
}

#[test]
fn clicking_the_track_seeks_and_arrows_step_the_slider() {
    let mut app = headless_app();
    click(&mut app, 3, 3);
    let sought = themed_slider(&app);
    assert!(sought < SLIDER_START, "{sought}");

    press_key(&mut app, Key::ArrowRight);
    let stepped = themed_slider(&app);
    assert!(
        (stepped - sought - SLIDER_KEY_STEP).abs() < f32::EPSILON,
        "{sought} -> {stepped}"
    );
}

#[test]
fn menu_opens_over_widgets_and_reset_item_clears_state() {
    let mut app = headless_app();
    app.world_mut().resource_mut::<DemoState>().themed.presses = 3;
    assert!(!composed_frame(&app).contains("reset"));

    click(&mut app, 26, 0);
    app.update();
    let open = composed_frame(&app);
    assert!(open.contains("reset") && open.contains("quit"), "{open}");

    click(&mut app, 27, 2);
    app.update();
    assert_eq!(app.world().resource::<DemoState>().themed.presses, 0);
    assert!(!composed_frame(&app).contains("reset"));
}

#[test]
fn arrows_move_the_listbox_selection() {
    let mut app = headless_app();
    click(&mut app, 3, 10);
    press_key(&mut app, Key::ArrowDown);
    press_key(&mut app, Key::Enter);

    let choice = app.world().resource::<DemoState>().themed.choice.clone();
    assert_eq!(choice, "beta");
    assert!(composed_frame(&app).contains("▪ beta"));
}

#[test]
fn typing_edits_the_single_line_field() {
    let mut app = headless_app();
    click(&mut app, 3, 16);
    press_key(&mut app, Key::End);
    press_key(&mut app, character('!'));

    let frame = composed_frame(&app);
    assert!(frame.contains(&format!("{FIELD_TEXT}!")), "{frame}");
}

#[test]
fn typing_edits_the_multi_line_editor() {
    let mut app = headless_app();
    click(&mut app, 3, 18);
    press_key(&mut app, character('z'));

    let frame = composed_frame(&app);
    assert!(frame.contains("za multi-line"), "{frame}");
}

#[test]
fn the_wheel_scrolls_the_log_and_moves_its_scrollbar() {
    let mut app = headless_app();
    let before = composed_frame(&app);
    assert!(before.contains("03-02: boot"), "{before}");

    for _ in 0..4 {
        scroll_at(&mut app, 10, 24, 1);
    }

    // Four lines is two entries, because every entry is two rows tall.
    let after = composed_frame(&app);
    assert!(!after.contains("03-02: boot"), "{after}");
    assert!(after.contains("03-11: input"), "{after}");
}

#[test]
fn reset_menu_item_restores_widget_visuals() {
    let mut app = headless_app();
    click(&mut app, 3, 4);
    click(&mut app, 3, 5);
    click(&mut app, 3, 3);
    let dirty = composed_frame(&app);
    assert!(dirty.contains("[x]") && dirty.contains("(•)"), "{dirty}");

    click(&mut app, 26, 0);
    app.update();
    click(&mut app, 27, 2);
    app.update();

    let reset = composed_frame(&app);
    assert!(!reset.contains("[x]") && !reset.contains("(•)"), "{reset}");
    let world = app.world_mut();
    let mut sliders = world.query::<&SliderValue>();
    assert!(
        sliders
            .iter(world)
            .all(|value| (value.0 - SLIDER_START).abs() < f32::EPSILON)
    );
}

#[test]
fn every_themed_widget_renders() {
    let app = headless_app();
    let frame = composed_frame(&app);
    let expected = [
        "controls",
        "[ press me ]",
        "[ ] enable tachyons",
        "( ) snap",
        "options",
        "alpha",
        "text",
        FIELD_TEXT,
        "a multi-line editor:",
        "log",
        "03-02: boot",
        "  cold start, 214 cells drawn",
    ];
    for fragment in expected {
        assert!(frame.contains(fragment), "{fragment} missing:\n{frame}");
    }
}

fn single<D: bevy_ecs::query::QueryFilter>(app: &mut App) -> Entity {
    let world = app.world_mut();
    world.query_filtered::<Entity, D>().single(world).unwrap()
}

fn click_center(app: &mut App, entity: Entity) {
    let area = app
        .world()
        .get::<ComputedWidgetArea>(entity)
        .expect("widget has a computed area")
        .0;
    click(app, area.x + area.width / 2, area.y + area.height / 2);
}

fn click_node_center(app: &mut App, entity: Entity) {
    let rect = app
        .world()
        .get::<ComputedNodeRect>(entity)
        .expect("node is laid out")
        .rect;
    click(app, rect.x + rect.width / 2, rect.y + rect.height / 2);
}

#[test]
fn clicking_a_bevy_ui_node_activates_the_widget_behind_it() {
    let mut app = headless_app();
    let button = single::<(With<Button>, With<Node>)>(&mut app);
    click_node_center(&mut app, button);

    assert_eq!(app.world().resource::<DemoState>().bevy_ui.presses, 1);
}

#[test]
fn typing_edits_the_bevy_ui_side_field() {
    let mut app = headless_app();
    let field = single::<(With<NodeTextInput>, With<Node>)>(&mut app);
    click_node_center(&mut app, field);
    press_key(&mut app, character('?'));

    let value = app
        .world()
        .get::<EditableText>(field)
        .unwrap()
        .value()
        .to_string();
    assert_eq!(value, format!("{FIELD_TEXT}?"));
}

#[test]
fn tab_walks_from_the_themed_side_to_the_bevy_ui_side() {
    let mut app = headless_app();
    let themed_button = single::<(With<Button>, Without<MenuButton>, Without<Node>)>(&mut app);
    let bevy_ui_button = single::<(With<Button>, With<Node>)>(&mut app);
    click_center(&mut app, themed_button);

    for _ in 0..THEMED_FOCUSABLES {
        press_key(&mut app, Key::Tab);
        if app.world().resource::<InputFocus>().get() == Some(bevy_ui_button) {
            return;
        }
    }
    panic!("tab never crossed to the bevy_ui side");
}

#[test]
fn both_sides_render_their_widgets() {
    let app = headless_app();
    let frame = composed_frame(&app);
    assert_eq!(frame.matches("enable tachyons").count(), 2, "{frame}");
    assert_eq!(frame.matches("press me").count(), 2, "{frame}");
    assert_eq!(frame.matches(FIELD_TEXT).count(), 2, "{frame}");
}

#[test]
fn typing_d_in_the_editor_leaves_widgets_enabled() {
    let mut app = headless_app();
    let button = single::<(With<Button>, Without<MenuButton>, Without<Node>)>(&mut app);
    click(&mut app, 3, 18);
    press_key(&mut app, character('d'));

    assert!(app.world().get::<InteractionDisabled>(button).is_none());
    assert!(composed_frame(&app).contains("da multi-line"));
}

#[test]
fn the_menu_item_toggles_every_widget_disabled() {
    let mut app = headless_app();
    let button = single::<(With<Button>, Without<MenuButton>, Without<Node>)>(&mut app);
    let bevy_ui_button = single::<(With<Button>, With<Node>)>(&mut app);

    click(&mut app, 26, 0);
    app.update();
    assert!(composed_frame(&app).contains(themed::DISABLE_ITEM));
    click(&mut app, 27, 3);
    app.update();
    assert!(app.world().get::<InteractionDisabled>(button).is_some());
    assert!(
        app.world()
            .get::<InteractionDisabled>(bevy_ui_button)
            .is_some()
    );

    click(&mut app, 26, 0);
    app.update();
    click(&mut app, 27, 3);
    app.update();
    assert!(app.world().get::<InteractionDisabled>(button).is_none());
    assert!(
        app.world()
            .get::<InteractionDisabled>(bevy_ui_button)
            .is_none()
    );
}

#[test]
fn focus_lifts_the_background_of_bevy_ui_widgets() {
    let mut app = headless_app();
    let checkbox = single::<(With<Checkbox>, With<Node>)>(&mut app);
    assert_eq!(
        app.world().get::<BackgroundColor>(checkbox).unwrap().0,
        Color::NONE
    );

    set_focus(&mut app, checkbox);
    app.update();

    let filled = app.world().get::<BackgroundColor>(checkbox).unwrap().0;
    assert_ne!(filled, Color::NONE, "focused bevy_ui widget has no fill");
}

// Two tiers, two encodings: a kitty terminal sends a real shift key
// before the tab, a legacy one folds shift into the message's modifiers
// (which is what crossterm's BackTab becomes).
#[test]
fn shift_tab_walks_focus_backwards_on_the_kitty_tier() {
    let mut app = headless_app();
    let button = single::<(With<Button>, Without<MenuButton>, Without<Node>)>(&mut app);
    click_center(&mut app, button);

    press_key(&mut app, Key::Tab);
    let forward = app.world().resource::<InputFocus>().get();
    assert_ne!(forward, Some(button));

    press_key_with(&mut app, Key::Tab, KeyModifiers::none().with_shift(true));
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(button));
}

#[test]
fn shift_tab_walks_focus_backwards_on_the_legacy_tier() {
    let mut app = headless_app();
    app.insert_resource(InputCapabilities::none());
    let button = single::<(With<Button>, Without<MenuButton>, Without<Node>)>(&mut app);
    click_center(&mut app, button);

    press_key(&mut app, Key::Tab);
    assert_ne!(app.world().resource::<InputFocus>().get(), Some(button));

    press_key_with(&mut app, Key::Tab, KeyModifiers::default().with_shift(true));
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(button));
}

#[test]
fn t_raises_a_toast_and_escape_leaves_focus_before_it_closes_it() {
    let mut app = headless_app();
    press_key(&mut app, character('t'));
    assert!(composed_frame(&app).contains("saved the demo"));

    let button = single::<(With<Button>, Without<MenuButton>, Without<Node>)>(&mut app);
    set_focus(&mut app, button);
    press_key(&mut app, Key::Escape);
    assert_eq!(app.world().resource::<InputFocus>().get(), None);
    assert!(composed_frame(&app).contains("saved the demo"));

    press_key(&mut app, Key::Escape);
    assert!(!composed_frame(&app).contains("saved the demo"));
}

#[test]
fn the_error_toast_retries_on_r() {
    let mut app = headless_app();
    for _ in 0..4 {
        press_key(&mut app, character('t'));
    }
    let frame = composed_frame(&app);
    assert!(frame.contains("could not sync"), "{frame}");
    assert!(frame.contains("retry"), "{frame}");

    press_key(&mut app, character('r'));
    let frame = composed_frame(&app);
    assert!(!frame.contains("could not sync"), "{frame}");
    assert!(frame.contains("reconnected"), "{frame}");
}

fn open_dialog(app: &mut App) -> Entity {
    click(app, 26, 0);
    app.update();
    click(app, 27, 4);
    app.update();
    single::<With<dialog::Dialog>>(app)
}

fn node_button(app: &mut App, label: &str) -> Entity {
    let world = app.world_mut();
    let mut buttons = world.query_filtered::<(Entity, &Text), (With<Button>, With<Node>)>();
    buttons
        .iter(world)
        .find(|(_, text)| text.0 == label)
        .map(|(button, _)| button)
        .expect("button exists")
}

#[test]
fn the_dialog_item_opens_a_modal_dialog_focused_on_close() {
    let mut app = headless_app();
    let dialog = open_dialog(&mut app);

    assert!(app.world().get::<ModalOpen>(dialog).is_some());
    let frame = composed_frame(&app);
    assert!(frame.contains("a modal dialog"), "{frame}");
    let close = node_button(&mut app, "close");
    assert_eq!(app.world().resource::<InputFocus>().get(), Some(close));
}

#[test]
fn a_toast_raised_from_the_dialog_is_clickable_and_leaves_it_open() {
    let mut app = headless_app();
    let dialog = open_dialog(&mut app);
    let raise = node_button(&mut app, "toast");
    click_node_center(&mut app, raise);
    app.update();
    let frame = composed_frame(&app);
    assert!(frame.contains("raised from the dialog"), "{frame}");

    let raised = single::<With<Toast>>(&mut app);
    click_node_center(&mut app, raised);
    app.update();

    assert!(app.world().get_entity(raised).is_err(), "the click took it");
    assert!(
        app.world().get_entity(dialog).is_ok(),
        "and the dialog stayed"
    );
}

#[test]
fn a_press_or_a_tick_outside_the_dialog_closes_it() {
    let mut app = headless_app();
    let dialog = open_dialog(&mut app);
    click(&mut app, 2, 10);
    app.update();
    assert!(app.world().get_entity(dialog).is_err(), "a press closes it");

    let dialog = open_dialog(&mut app);
    let log = single::<(With<ScrollArea>, Without<Node>)>(&mut app);
    let area = app.world().get::<ComputedWidgetArea>(log).unwrap().0;
    scroll_at(&mut app, area.x + 1, area.y + 1, 1);
    app.update();
    assert!(
        app.world().get_entity(dialog).is_err(),
        "and so does a tick"
    );
}
