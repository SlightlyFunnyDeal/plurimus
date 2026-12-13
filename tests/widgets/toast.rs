//! Toasts: how long they stay, how a stack caps them, and what each sends
//! as it leaves. The clock is `Time<Real>`, stepped a second a frame.

use core::time::Duration;

use bevy_app::App;
use bevy_color::Color;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{ChildOf, On, ResMut, Resource};
use bevy_text::TextColor;
use bevy_time::TimeUpdateStrategy;
use bevy_ui::{BackgroundColor, BorderColor};
use plurimus::TerminalPlugins;
use plurimus::bevy_input_focus::InputFocus;
use plurimus::bevy_picking::Pickable;
use plurimus::bevy_picking::events::PointerClick;
use plurimus::ratatui_core::layout::Rect;
use plurimus::ratatui_core::style::Color as CellColor;
use plurimus::ratatui_widgets::paragraph::Paragraph;
use plurimus::render::TerminalCamera;
use plurimus::terminal::{CellSize, TerminalSize};
use plurimus::testing::{
    character, click, composed_buffer, composed_frame, press_key, repeat_key, scroll_at, set_focus,
};
use plurimus::text::text_field;
use plurimus::ui::Activate;
use plurimus::ui::keys::{Key, KeyBinding};
use plurimus::ui::modal::{DismissCause, ModalDismiss, ModalOpen};
use plurimus::ui::node::ComputedNodeRect;
use plurimus::ui::style::StylistDisabled;
use plurimus::widget::{UiArea, UiWidget};
use plurimus::widgets::{
    Toast, ToastDismissCause, ToastDismissed, ToastKind, ToastLook, ToastStack, ToastTheme, button,
    toast, toast_action,
};

#[derive(Resource, Default)]
struct Dismissals(Vec<(Entity, ToastDismissCause)>);

#[derive(Resource, Default)]
struct ModalDismissals(Vec<DismissCause>);

#[derive(Resource, Default)]
struct Clicks(Vec<Entity>);

#[derive(Resource, Default)]
struct Activations(Vec<Entity>);

/// A 40x12 terminal whose clock steps a second a frame, logging toast and
/// modal dismissals and activations. A dismissed modal closes.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins(TerminalPlugins);
    app.insert_resource(TerminalSize::new(40, 12));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(1)));
    app.init_resource::<Dismissals>();
    app.init_resource::<ModalDismissals>();
    app.init_resource::<Clicks>();
    app.init_resource::<Activations>();
    app.add_observer(
        |dismissed: On<ToastDismissed>, mut log: ResMut<Dismissals>| {
            log.0.push((dismissed.entity, dismissed.cause));
        },
    );
    app.add_observer(
        |dismiss: On<ModalDismiss>,
         mut log: ResMut<ModalDismissals>,
         mut commands: bevy_ecs::prelude::Commands| {
            log.0.push(dismiss.cause);
            commands.entity(dismiss.entity).remove::<ModalOpen>();
        },
    );
    app.add_observer(|activate: On<Activate>, mut log: ResMut<Activations>| {
        log.0.push(activate.entity);
    });
    app.world_mut().spawn(TerminalCamera::default());
    app.update();
    app
}

fn stack(app: &mut App, max: usize) -> Entity {
    app.world_mut().spawn(ToastStack::new(max)).id()
}

fn say(app: &mut App, stack: Entity, kind: ToastKind, message: &str) -> Entity {
    app.world_mut()
        .spawn((toast(kind, message), ChildOf(stack)))
        .id()
}

fn seconds(app: &mut App, count: u32) {
    for _ in 0..count {
        app.update();
    }
}

fn shows(app: &App, message: &str) -> bool {
    composed_frame(app).contains(message)
}

fn dismissals(app: &App) -> Vec<(Entity, ToastDismissCause)> {
    app.world().resource::<Dismissals>().0.clone()
}

#[test]
fn a_toast_leaves_the_frame_its_life_runs_out() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let saved = say(&mut app, stack, ToastKind::INFO, "saved");

    seconds(&mut app, 3);
    assert!(shows(&app, "saved"), "{}", composed_frame(&app));

    seconds(&mut app, 1);
    assert!(!shows(&app, "saved"), "{}", composed_frame(&app));
    assert!(app.world().get_entity(saved).is_err());
    assert_eq!(dismissals(&app), vec![(saved, ToastDismissCause::Expired)]);
}

#[test]
fn a_warning_lives_twice_as_long_as_news() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    say(&mut app, stack, ToastKind::WARNING, "stale");

    seconds(&mut app, 7);
    assert!(shows(&app, "stale"));
    seconds(&mut app, 1);
    assert!(!shows(&app, "stale"));
}

#[test]
fn an_error_stays_until_it_is_dismissed() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    say(&mut app, stack, ToastKind::ERROR, "failed");
    let sticky = say(&mut app, stack, ToastKind::INFO, "pinned");
    app.world_mut().entity_mut(sticky).insert(Toast::sticky());

    seconds(&mut app, 120);

    assert!(shows(&app, "failed"));
    assert!(shows(&app, "pinned"));
    assert!(app.world().get_entity(sticky).is_ok());
    assert_eq!(dismissals(&app), []);
}

#[test]
fn a_lasting_toast_outlives_its_kind_or_falls_short_of_it() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let short = say(&mut app, stack, ToastKind::WARNING, "short");
    app.world_mut()
        .entity_mut(short)
        .insert(Toast::lasting(Duration::from_secs(2)));
    let long = say(&mut app, stack, ToastKind::INFO, "long");
    app.world_mut()
        .entity_mut(long)
        .insert(Toast::lasting(Duration::from_secs(10)));

    seconds(&mut app, 2);
    assert!(!shows(&app, "short"));
    assert!(shows(&app, "long"));
    seconds(&mut app, 8);
    assert!(!shows(&app, "long"));
}

#[test]
fn a_kind_the_theme_does_not_name_lives_as_news() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    say(&mut app, stack, ToastKind::new("retry"), "offline");

    seconds(&mut app, 3);
    assert!(shows(&app, "offline"));
    seconds(&mut app, 1);
    assert!(!shows(&app, "offline"));
}

#[test]
fn a_fourth_toast_evicts_the_oldest() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let first = say(&mut app, stack, ToastKind::ERROR, "one");
    app.update();
    for message in ["two", "three"] {
        say(&mut app, stack, ToastKind::ERROR, message);
        app.update();
    }
    say(&mut app, stack, ToastKind::ERROR, "four");
    app.update();

    assert!(!shows(&app, "one"), "{}", composed_frame(&app));
    for message in ["two", "three", "four"] {
        assert!(shows(&app, message), "{}", composed_frame(&app));
    }
    assert_eq!(dismissals(&app), vec![(first, ToastDismissCause::Evicted)]);
}

/// Spawned in one frame, toasts are ordered by insertion, not by query
/// order: the first two inserted go.
#[test]
fn toasts_spawned_in_one_frame_evict_in_the_order_they_were_inserted() {
    let mut app = app();
    let stack = stack(&mut app, 2);
    let spawned: Vec<Entity> = ["one", "two", "three", "four"]
        .into_iter()
        .map(|message| say(&mut app, stack, ToastKind::ERROR, message))
        .collect();
    app.update();

    assert_eq!(
        dismissals(&app),
        vec![
            (spawned[0], ToastDismissCause::Evicted),
            (spawned[1], ToastDismissCause::Evicted),
        ]
    );
    assert!(shows(&app, "three") && shows(&app, "four"));
}

#[test]
fn a_stack_of_none_holds_nothing() {
    let mut app = app();
    let stack = stack(&mut app, 0);
    say(&mut app, stack, ToastKind::ERROR, "unseen");
    app.update();

    assert!(!shows(&app, "unseen"));
}

#[test]
fn a_stack_lowered_below_its_count_evicts_down_to_it() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    for message in ["one", "two", "three"] {
        say(&mut app, stack, ToastKind::ERROR, message);
    }
    app.update();

    app.world_mut().entity_mut(stack).insert(ToastStack::new(1));
    app.update();

    assert!(!shows(&app, "one") && !shows(&app, "two"));
    assert!(shows(&app, "three"));
}

#[test]
fn a_stack_draws_boxed_toasts_in_its_corner() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    say(&mut app, stack, ToastKind::ERROR, "the day would not parse");
    say(&mut app, stack, ToastKind::ERROR, "saved");
    app.update();

    insta::assert_snapshot!(composed_frame(&app));
}

fn message_color(app: &App, toast: Entity) -> TextColor {
    let children = app
        .world()
        .get::<bevy_ecs::hierarchy::Children>(toast)
        .unwrap();
    *app.world().get::<TextColor>(children[0]).unwrap()
}

fn border(app: &App, toast: Entity) -> BorderColor {
    *app.world().get::<BorderColor>(toast).unwrap()
}

/// The colours the cells of a toast's top-left corner and first message
/// cell were drawn in.
fn drawn(app: &App, toast: Entity) -> (CellColor, CellColor, CellColor) {
    let rect = app.world().get::<ComputedNodeRect>(toast).unwrap();
    let buffer = composed_buffer(app);
    let corner = &buffer[(rect.rect.x, rect.rect.y)];
    let message = &buffer[(rect.content.x, rect.content.y)];
    (corner.fg, corner.bg, message.fg)
}

#[test]
fn each_kind_is_drawn_in_its_look() {
    let mut app = app();
    let stack = stack(&mut app, 4);
    let kinds = [
        (ToastKind::INFO, (0x5f, 0x8f, 0xd7)),
        (ToastKind::SUCCESS, (0x5f, 0xaf, 0x6f)),
        (ToastKind::WARNING, (0xd7, 0xaf, 0x5f)),
        (ToastKind::ERROR, (0xd7, 0x5f, 0x5f)),
    ];
    let toasts: Vec<Entity> = kinds
        .iter()
        .map(|&(kind, _)| say(&mut app, stack, kind, "said"))
        .collect();
    app.update();

    for (toast, (_, (red, green, blue))) in toasts.into_iter().zip(kinds) {
        assert_eq!(
            drawn(&app, toast),
            (
                CellColor::Rgb(red, green, blue),
                CellColor::Rgb(0x1c, 0x1c, 0x24),
                CellColor::Rgb(0xe4, 0xe4, 0xe8),
            ),
            "{}",
            composed_frame(&app)
        );
    }
}

#[test]
fn a_theme_changed_under_a_standing_toast_restyles_it() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let failed = say(&mut app, stack, ToastKind::ERROR, "failed");
    app.update();

    retheme(&mut app, ToastKind::ERROR, |_| {
        ToastLook::new(Color::BLACK, Color::WHITE, Color::srgb(1.0, 0.0, 0.0))
    });
    app.update();

    assert_eq!(border(&app, failed), BorderColor::all(Color::WHITE));
    assert_eq!(
        message_color(&app, failed),
        TextColor(Color::srgb(1.0, 0.0, 0.0))
    );
}

#[test]
fn a_kind_changed_on_a_standing_toast_restyles_it() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let said = say(&mut app, stack, ToastKind::ERROR, "said");
    app.update();

    app.world_mut().entity_mut(said).insert(ToastKind::SUCCESS);
    app.update();

    let success = *app
        .world()
        .resource::<ToastTheme>()
        .look(ToastKind::SUCCESS);
    assert_eq!(border(&app, said), BorderColor::all(success.border));
}

#[test]
fn a_toast_opted_out_of_the_stylist_keeps_the_app_s_colours() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let own = app
        .world_mut()
        .spawn((
            toast(ToastKind::ERROR, "own"),
            StylistDisabled,
            BackgroundColor(Color::WHITE),
            BorderColor::all(Color::BLACK),
            ChildOf(stack),
        ))
        .id();
    app.update();

    assert_eq!(
        *app.world().get::<BackgroundColor>(own).unwrap(),
        BackgroundColor(Color::WHITE)
    );
    assert_eq!(border(&app, own), BorderColor::all(Color::BLACK));
}

/// An app spawns toasts from its own systems; the first frame one is
/// drawn in already wears its look.
#[test]
fn a_toast_spawned_in_update_is_styled_in_its_first_frame() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let mut pending = Some(stack);
    app.add_systems(
        bevy_app::Update,
        move |mut commands: bevy_ecs::prelude::Commands| {
            if let Some(stack) = pending.take() {
                commands.spawn((toast(ToastKind::ERROR, "failed"), ChildOf(stack)));
            }
        },
    );
    app.update();

    let failed = app
        .world_mut()
        .query_filtered::<Entity, bevy_ecs::prelude::With<Toast>>()
        .single(app.world())
        .unwrap();
    assert_eq!(
        drawn(&app, failed).0,
        CellColor::Rgb(0xd7, 0x5f, 0x5f),
        "{}",
        composed_frame(&app)
    );
}

const RUN: Color = Color::srgb(1.0, 0.0, 1.0);

const RUN_CELL: CellColor = CellColor::Rgb(0xff, 0x00, 0xff);

/// Replaces `kind`'s look in the theme with `look` of it.
fn retheme(app: &mut App, kind: ToastKind, look: impl FnOnce(ToastLook) -> ToastLook) {
    let theme = app.world().resource::<ToastTheme>().clone();
    let look = look(*theme.look(kind));
    app.insert_resource(theme.with(kind, look));
}

/// News saying `message` and living `life`, whose countdown is drawn in
/// [`RUN`]. Eight cells of message and a cell of padding each side leave
/// ten between the corners.
fn timed(app: &mut App, life: u64, message: &str) -> Entity {
    retheme(app, ToastKind::INFO, |look| {
        look.with_life(Some(Duration::from_secs(life)))
            .with_countdown(RUN)
    });
    let stack = stack(app, 3);
    say(app, stack, ToastKind::INFO, message)
}

/// How many cells of the toast's bottom border are drawn in `colour`.
fn run_cells(app: &App, toast: Entity, colour: CellColor) -> usize {
    let rect = app.world().get::<ComputedNodeRect>(toast).unwrap().rect;
    let buffer = composed_buffer(app);
    let bottom = rect.y + rect.height - 1;
    (rect.x..rect.x + rect.width)
        .filter(|&x| buffer[(x, bottom)].fg == colour)
        .count()
}

fn countdown_of(app: &App, toast: Entity) -> Option<Entity> {
    let children = app.world().get::<bevy_ecs::hierarchy::Children>(toast)?;
    children
        .iter()
        .copied()
        .find(|&child| app.world().get::<bevy_ui::widget::Text>(child).is_none())
}

#[test]
fn a_timed_toast_s_bottom_edge_shortens_with_its_life() {
    let mut app = app();
    let toast = timed(&mut app, 10, "abcdefgh");

    seconds(&mut app, 2);
    assert_eq!(
        run_cells(&app, toast, RUN_CELL),
        8,
        "{}",
        composed_frame(&app)
    );
    seconds(&mut app, 1);
    assert_eq!(
        run_cells(&app, toast, RUN_CELL),
        7,
        "{}",
        composed_frame(&app)
    );
    seconds(&mut app, 2);
    assert_eq!(
        run_cells(&app, toast, RUN_CELL),
        5,
        "{}",
        composed_frame(&app)
    );
    seconds(&mut app, 4);
    assert_eq!(
        run_cells(&app, toast, RUN_CELL),
        1,
        "{}",
        composed_frame(&app)
    );
}

#[test]
fn a_countdown_halfway_through_is_drawn_over_the_border() {
    let mut app = app();
    timed(&mut app, 10, "abcdefgh");
    seconds(&mut app, 5);

    insta::assert_snapshot!(plurimus::testing::composed_styled_frame(&app));
}

/// A countdown is laid out again only when a cell of it changes, not every
/// frame its share does.
#[test]
fn a_countdown_is_written_only_when_a_cell_changes() {
    let mut app = app();
    let toast = timed(&mut app, 100, "abcdefgh");
    seconds(&mut app, 3);
    let countdown = countdown_of(&app, toast).unwrap();
    let written = |app: &App| {
        app.world()
            .entity(countdown)
            .get_ref::<bevy_ui::Node>()
            .unwrap()
            .last_changed()
    };

    let before = written(&app);
    seconds(&mut app, 1);
    assert_eq!(written(&app), before, "97% and 96% are both nine cells");
    assert_eq!(run_cells(&app, toast, RUN_CELL), 9);

    seconds(&mut app, 7);
    assert_ne!(written(&app), before, "89% is eight cells");
    assert_eq!(run_cells(&app, toast, RUN_CELL), 8);
}

#[test]
fn a_sticky_toast_has_no_countdown_until_it_is_timed() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let failed = say(&mut app, stack, ToastKind::ERROR, "failed");
    seconds(&mut app, 2);
    assert_eq!(countdown_of(&app, failed), None);

    app.world_mut()
        .entity_mut(failed)
        .insert(Toast::lasting(Duration::from_secs(10)));
    seconds(&mut app, 2);
    assert!(countdown_of(&app, failed).is_some());

    app.world_mut().entity_mut(failed).insert(Toast::sticky());
    app.update();
    assert_eq!(countdown_of(&app, failed), None);
}

#[test]
fn a_countdown_coloured_none_draws_nothing() {
    let mut app = app();
    retheme(&mut app, ToastKind::INFO, |look| {
        look.with_countdown(Color::NONE)
    });
    let stack = stack(&mut app, 3);
    let said = say(&mut app, stack, ToastKind::INFO, "abcdefgh");
    seconds(&mut app, 2);

    let width = app
        .world()
        .get::<ComputedNodeRect>(said)
        .unwrap()
        .rect
        .width;
    let border = CellColor::Rgb(0x5f, 0x8f, 0xd7);
    assert_eq!(
        run_cells(&app, said, border),
        usize::from(width),
        "{}",
        composed_frame(&app)
    );
}

/// Seven seconds left of twenty-three, over twenty-three cells, is seven
/// cells; `7.0 / 23.0 * 23.0` is a hair under seven in `f32`.
#[test]
fn a_countdown_on_a_cell_s_edge_is_not_a_cell_short() {
    let mut app = app();
    let toast = timed(&mut app, 23, &"a".repeat(21));
    seconds(&mut app, 16);

    assert_eq!(
        run_cells(&app, toast, RUN_CELL),
        7,
        "{}",
        composed_frame(&app)
    );
}

/// Under four-by-eight-pixel cells an app sizes the stack and the toast in
/// those pixels; the countdown still lies over the bottom border, in whole
/// cells.
#[test]
fn a_countdown_follows_the_border_under_another_cell_size() {
    let mut app = app();
    app.insert_resource(CellSize { x: 4.0, y: 8.0 });
    retheme(&mut app, ToastKind::INFO, |look| {
        look.with_life(Some(Duration::from_secs(10)))
            .with_countdown(RUN)
    });
    let stack = app
        .world_mut()
        .spawn((
            ToastStack::new(3),
            bevy_ui::Node {
                position_type: bevy_ui::PositionType::Absolute,
                right: bevy_ui::Val::Px(4.0),
                bottom: bevy_ui::Val::Px(8.0),
                ..bevy_ui::Node::default()
            },
        ))
        .id();
    let said = app
        .world_mut()
        .spawn((
            toast(ToastKind::INFO, "abcdefgh"),
            bevy_ui::Node {
                border: bevy_ui::UiRect::axes(bevy_ui::Val::Px(4.0), bevy_ui::Val::Px(8.0)),
                padding: bevy_ui::UiRect::horizontal(bevy_ui::Val::Px(4.0)),
                ..bevy_ui::Node::default()
            },
            ChildOf(stack),
        ))
        .id();
    seconds(&mut app, 5);

    assert_eq!(
        run_cells(&app, said, RUN_CELL),
        5,
        "{}",
        composed_frame(&app)
    );
    insta::assert_snapshot!(plurimus::testing::composed_styled_frame(&app));
}

/// A modal over `area`.
fn modal(app: &mut App, area: Rect) -> Entity {
    app.world_mut()
        .spawn((
            UiWidget::new(Paragraph::new("modal")),
            UiArea::Fixed(area),
            ModalOpen,
        ))
        .id()
}

/// A full-terminal node beneath everything, recording the clicks it gets.
fn ground(app: &mut App) -> Entity {
    app.world_mut()
        .spawn(full())
        .observe(|click: On<PointerClick>, mut log: ResMut<Clicks>| {
            log.0.push(click.entity);
        })
        .id()
}

/// A node filling the terminal.
fn full() -> bevy_ui::Node {
    bevy_ui::Node {
        width: bevy_ui::Val::Percent(100.0),
        height: bevy_ui::Val::Percent(100.0),
        ..bevy_ui::Node::default()
    }
}

/// The first cell of `node`'s content.
fn inside(app: &App, node: Entity) -> (u16, u16) {
    let content = app.world().get::<ComputedNodeRect>(node).unwrap().content;
    (content.x, content.y)
}

fn click_inside(app: &mut App, node: Entity) {
    let (x, y) = inside(app, node);
    click(app, x, y);
}

fn modal_dismissals(app: &App) -> Vec<DismissCause> {
    app.world().resource::<ModalDismissals>().0.clone()
}

#[test]
fn a_click_dismisses_a_toast() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let said = say(&mut app, stack, ToastKind::ERROR, "failed");
    seconds(&mut app, 2);

    click_inside(&mut app, said);

    assert!(app.world().get_entity(said).is_err());
    assert_eq!(dismissals(&app), vec![(said, ToastDismissCause::Clicked)]);
}

#[test]
fn a_toast_that_ignores_the_pointer_lets_a_click_through() {
    let mut app = app();
    let ground = ground(&mut app);
    let stack = stack(&mut app, 3);
    let said = say(&mut app, stack, ToastKind::ERROR, "failed");
    app.world_mut().entity_mut(said).insert(Pickable::IGNORE);
    seconds(&mut app, 2);

    click_inside(&mut app, said);

    assert!(app.world().get_entity(said).is_ok());
    assert_eq!(app.world().resource::<Clicks>().0, vec![ground]);
}

#[test]
fn a_click_reaches_a_toast_beside_an_open_modal_and_leaves_it_open() {
    let mut app = app();
    let ground = ground(&mut app);
    let modal = modal(&mut app, Rect::new(0, 0, 20, 6));
    let stack = stack(&mut app, 3);
    let said = say(&mut app, stack, ToastKind::ERROR, "failed");
    seconds(&mut app, 2);

    click_inside(&mut app, said);

    assert_eq!(dismissals(&app), vec![(said, ToastDismissCause::Clicked)]);
    assert!(app.world().entity(modal).contains::<ModalOpen>());
    assert_eq!(modal_dismissals(&app), []);
    assert!(!app.world().resource::<Clicks>().0.contains(&ground));
}

#[test]
fn a_click_reaches_a_toast_over_an_open_modal_and_leaves_it_open() {
    let mut app = app();
    let modal = modal(&mut app, Rect::new(0, 0, 40, 12));
    let stack = stack(&mut app, 3);
    let said = say(&mut app, stack, ToastKind::ERROR, "failed");
    seconds(&mut app, 2);

    click_inside(&mut app, said);

    assert_eq!(dismissals(&app), vec![(said, ToastDismissCause::Clicked)]);
    assert!(app.world().entity(modal).contains::<ModalOpen>());
}

#[test]
fn under_an_open_modal_a_toast_that_ignores_the_pointer_gives_way_to_the_barrier() {
    let mut app = app();
    let ground = ground(&mut app);
    let modal = modal(&mut app, Rect::new(0, 0, 20, 6));
    let stack = stack(&mut app, 3);
    let said = say(&mut app, stack, ToastKind::ERROR, "failed");
    app.world_mut().entity_mut(said).insert(Pickable::IGNORE);
    seconds(&mut app, 2);

    click_inside(&mut app, said);

    assert!(app.world().get_entity(said).is_ok());
    assert!(!app.world().entity(modal).contains::<ModalOpen>());
    assert_eq!(modal_dismissals(&app), vec![DismissCause::Press]);
    assert!(!app.world().resource::<Clicks>().0.contains(&ground));
}

#[test]
fn a_wheel_tick_over_a_toast_leaves_an_open_modal_open() {
    let mut app = app();
    let modal = modal(&mut app, Rect::new(0, 0, 20, 6));
    let stack = stack(&mut app, 3);
    let said = say(&mut app, stack, ToastKind::ERROR, "failed");
    seconds(&mut app, 2);

    let (x, y) = inside(&app, said);
    scroll_at(&mut app, x, y, 1);

    assert!(app.world().entity(modal).contains::<ModalOpen>());
    assert_eq!(modal_dismissals(&app), []);
    assert!(app.world().get_entity(said).is_ok());
}

/// A sticky toast saying `message` with a `retry` action on `r`.
fn offering(app: &mut App, stack: Entity, message: &str) -> (Entity, Entity) {
    let toast = say(app, stack, ToastKind::ERROR, message);
    let action = app
        .world_mut()
        .spawn((
            toast_action("retry", KeyBinding::new(character('r'))),
            ChildOf(toast),
        ))
        .id();
    (toast, action)
}

fn activations(app: &App) -> Vec<Entity> {
    app.world().resource::<Activations>().0.clone()
}

#[test]
fn an_action_s_key_activates_it_on_the_newest_toast() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let (_, older) = offering(&mut app, stack, "first");
    app.update();
    let (newer_toast, newer) = offering(&mut app, stack, "second");
    app.update();

    press_key(&mut app, character('r'));

    assert_eq!(activations(&app), vec![newer]);
    assert_ne!(older, newer);
    assert!(
        app.world().get_entity(newer_toast).is_ok(),
        "the app decides"
    );
}

#[test]
fn a_focused_field_keeps_an_action_s_key() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    offering(&mut app, stack, "failed");
    let field = app.world_mut().spawn(text_field("")).id();
    set_focus(&mut app, field);
    app.update();

    press_key(&mut app, character('r'));

    assert_eq!(activations(&app), []);
}

/// A disabled action takes no key, as it takes no click: the key goes on
/// to the next toast down that offers it.
#[test]
fn a_disabled_action_passes_its_key_to_an_older_toast() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let (_, older) = offering(&mut app, stack, "first");
    app.update();
    let (_, newer) = offering(&mut app, stack, "second");
    app.world_mut()
        .entity_mut(newer)
        .insert(plurimus::ui::InteractionDisabled);
    app.update();

    press_key(&mut app, character('r'));

    assert_eq!(activations(&app), vec![older]);
}

#[test]
fn a_click_on_an_action_activates_it_and_leaves_the_toast() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let (toast, action) = offering(&mut app, stack, "failed");
    seconds(&mut app, 2);

    click_inside(&mut app, action);

    assert_eq!(activations(&app), vec![action]);
    assert!(app.world().get_entity(toast).is_ok());
    assert_eq!(dismissals(&app), []);
}

#[test]
fn an_action_is_drawn_as_a_chip_in_its_toast_s_colours() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let (_, action) = offering(&mut app, stack, "failed");
    seconds(&mut app, 2);

    let cell = &composed_buffer(&app)[inside(&app, action)];
    assert_eq!(cell.symbol(), "r", "{}", composed_frame(&app));
    assert_eq!(
        (cell.fg, cell.bg),
        (
            CellColor::Rgb(0x1c, 0x1c, 0x24),
            CellColor::Rgb(0xd7, 0x5f, 0x5f)
        )
    );
}

#[test]
fn tab_never_lands_on_an_action() {
    let mut app = app();
    let group = app
        .world_mut()
        .spawn((bevy_input_focus::tab_navigation::TabGroup::new(0), full()))
        .id();
    let stack = stack(&mut app, 3);
    app.world_mut().entity_mut(stack).insert(ChildOf(group));
    let (_, action) = offering(&mut app, stack, "failed");
    let only = app.world_mut().spawn((button("only"), ChildOf(group))).id();
    app.update();

    for _ in 0..3 {
        press_key(&mut app, Key::Tab);
        let focus = app.world().resource::<InputFocus>().get();
        assert_ne!(focus, Some(action));
        assert_eq!(focus, Some(only));
    }
}

#[test]
fn escape_dismisses_the_newest_toast() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    say(&mut app, stack, ToastKind::ERROR, "first");
    app.update();
    let newest = say(&mut app, stack, ToastKind::ERROR, "second");
    app.update();

    press_key(&mut app, Key::Escape);

    assert_eq!(dismissals(&app), vec![(newest, ToastDismissCause::Key)]);
    assert!(shows(&app, "first"));
}

#[test]
fn a_held_escape_dismisses_nothing() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    say(&mut app, stack, ToastKind::ERROR, "failed");
    app.update();

    repeat_key(&mut app, Key::Escape);

    assert_eq!(dismissals(&app), []);
}

/// Upstream's field blurs on `Escape` and lets the press go on; that press
/// is the field's. The next reaches the toast.
#[test]
fn escape_from_upstream_s_field_blurs_it_before_it_dismisses() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let failed = say(&mut app, stack, ToastKind::ERROR, "failed");
    let field = app
        .world_mut()
        .spawn((
            bevy_ui::Node {
                width: bevy_ui::Val::Px(10.0),
                height: bevy_ui::Val::Px(1.0),
                ..bevy_ui::Node::default()
            },
            plurimus::bevy_ui_widgets::TextInput,
        ))
        .id();
    set_focus(&mut app, field);
    app.update();

    press_key(&mut app, Key::Escape);
    assert_eq!(app.world().resource::<InputFocus>().get(), None);
    assert_eq!(dismissals(&app), []);

    press_key(&mut app, Key::Escape);
    assert_eq!(dismissals(&app), vec![(failed, ToastDismissCause::Key)]);
}

/// plurimus's field leaves `Escape` unbound, so nothing wants the press.
#[test]
fn escape_from_a_text_field_that_ignores_it_dismisses() {
    let mut app = app();
    let stack = stack(&mut app, 3);
    let failed = say(&mut app, stack, ToastKind::ERROR, "failed");
    let field = app.world_mut().spawn(text_field("")).id();
    set_focus(&mut app, field);
    app.update();

    press_key(&mut app, Key::Escape);

    assert_eq!(dismissals(&app), vec![(failed, ToastDismissCause::Key)]);
}
