//! Toasts: how long they stay, how a stack caps them, and what each sends
//! as it leaves. The clock is `Time<Real>`, stepped a second a frame.

use core::time::Duration;

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{ChildOf, On, ResMut, Resource};
use bevy_time::TimeUpdateStrategy;
use plurimus::TerminalPlugins;
use plurimus::render::TerminalCamera;
use plurimus::terminal::TerminalSize;
use plurimus::testing::composed_frame;
use plurimus::widgets::{Toast, ToastDismissCause, ToastDismissed, ToastKind, ToastStack, toast};

#[derive(Resource, Default)]
struct Dismissals(Vec<(Entity, ToastDismissCause)>);

fn app() -> App {
    let mut app = App::new();
    app.add_plugins(TerminalPlugins);
    app.insert_resource(TerminalSize::new(40, 12));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(1)));
    app.init_resource::<Dismissals>();
    app.add_observer(
        |dismissed: On<ToastDismissed>, mut log: ResMut<Dismissals>| {
            log.0.push((dismissed.entity, dismissed.cause));
        },
    );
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
