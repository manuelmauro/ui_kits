//! Whole screens run as an idle app runs them: every kit animation asks
//! for the frames it moves in, and for no other (see the ADR *Animations
//! ask for the frames they move in*). An app here runs as the strictest
//! reactive app with nothing else to wake it does: the frame of the last
//! input, then each frame the one before asked for
//! ([`ui_testkit::left_alone`]).

use std::collections::BTreeMap;

use bevy::{input::touch::TouchPhase, prelude::*, ui::InteractionDisabled, ui_widgets::Button};
use headless_ui::{
    anim::{AfterFade, FadeOut},
    headless::{Carousel, Pager},
    interaction::{Interactive, VisualState},
    overscroll::EdgeGlow,
    safe_area::SafeAreaRoot,
    scroll::Scroll,
};
use ui_testkit::{
    REST_LIMIT, a_frame_after, all, asking, changes_in_a_frame, frames, frames_stop, layout_app,
    left_alone, load_faces, one, rect, showing, touch,
};

/// Frames for a screen to be in place: a chart draws its parts a frame after
/// it is laid out.
const IN_PLACE: usize = 5;

/// An app with neon_ui and its faces, in a phone's window `height` dp tall.
fn neon(height: u32) -> App {
    let mut app = layout_app(412, height, neon_ui::NeonUiPlugins);
    load_faces(&mut app, neon_ui::theme::FACES);
    app
}

/// An app with pastel_ui and its faces, in a phone's window `height` dp
/// tall.
fn pastel(height: u32) -> App {
    let mut app = layout_app(412, height, pastel_ui::PastelUiPlugins);
    load_faces(&mut app, pastel_ui::theme::FACES);
    app
}

/// The tea party in each kit, in a window `height` dp tall.
fn tea_parties(height: u32) -> [(&'static str, App); 2] {
    [
        (
            "neon",
            showing(neon(height), screens::neon::tea_party(), IN_PLACE),
        ),
        (
            "pastel",
            showing(pastel(height), screens::pastel::tea_party(), IN_PLACE),
        ),
    ]
}

/// The neon gallery, with its carousel.
fn gallery() -> App {
    showing(neon(900), screens::neon::gallery(), IN_PLACE)
}

/// A long list in each kit, in a window 600 dp tall.
fn lists() -> [(&'static str, App); 2] {
    [
        (
            "neon",
            showing(neon(600), screens::neon::list(40), IN_PLACE),
        ),
        (
            "pastel",
            showing(pastel(600), screens::pastel::list(40), IN_PLACE),
        ),
    ]
}

/// What Bevy itself writes each frame for a UI root with nothing in it:
/// what a settled screen of one root writes.
fn at_rest() -> BTreeMap<String, usize> {
    let mut app = layout_app(412, 900, ());
    app.world_mut().spawn(Node::default());
    frames(&mut app, IN_PLACE);
    changes_in_a_frame(&mut app)
}

/// Flings `app`'s scroll from `from`, its finger moving `by` dp a frame
/// for four frames once past the slop, and lifts it in the next frame. The
/// lift is left to run.
fn fling(app: &mut App, from: Vec2, by: f32) {
    let mut finger = from;
    touch(app, TouchPhase::Started, finger);
    app.update();
    finger.y += 20.0 * by.signum();
    touch(app, TouchPhase::Moved, finger);
    app.update();
    for _ in 0..4 {
        finger.y += by;
        touch(app, TouchPhase::Moved, finger);
        app.update();
    }
    touch(app, TouchPhase::Ended, finger);
}

/// Where the fling tests' finger lands: on the list, clear of the
/// checkboxes' boxes.
const FLING_FROM: Vec2 = Vec2::new(206.0, 300.0);

/// A list flung and left alone runs its fling out: an idle app draws it
/// until it stops, short of the end, and the last frame it runs moves it.
///
/// Wrong answers: a fling that asks for no frame, as a game's pacing must
/// then guess it busy: the list stops where the lift left it, and moves
/// on at the next input. And one that asks a frame too many, its last
/// move drawn a frame before the last frame, which only another motion on
/// the screen would hide: the last frame moves the list.
#[test]
fn an_idle_app_runs_a_fling_out() {
    for (name, mut app) in lists() {
        fling(&mut app, FLING_FROM, -10.0);
        let (_, last) = frames_stop(&mut app);
        assert!(last.contains_key("ScrollPosition"), "{name}: {last:?}");
        assert_eq!(changes_in_a_frame(&mut app), at_rest(), "{name}");
        let scroll = one::<Scroll>(&mut app);
        let at = app.world().get::<ScrollPosition>(scroll).unwrap().y;
        assert!(
            at > 100.0 && at < 600.0,
            "{name}: short of the end, at {at}"
        );
    }
}

/// The glows lit and put out in an app since it began counting them, and
/// when the last went out, in seconds of its clock.
#[derive(Resource, Default)]
struct Glows {
    lit: usize,
    out: Option<f32>,
}

/// Counts the glows `app` lights and puts out from now on.
fn count_glows(app: &mut App) {
    app.init_resource::<Glows>()
        .add_observer(|_: On<Add<EdgeGlow>>, mut glows: ResMut<Glows>| glows.lit += 1)
        .add_observer(
            |_: On<Remove<EdgeGlow>>, mut glows: ResMut<Glows>, time: Res<Time<Real>>| {
                glows.out = Some(time.elapsed_secs());
            },
        );
}

/// Runs `app` on as [`left_alone`] does, and checks the glow went out in
/// the last frame it ran: it asked for no frame past the one that put the
/// glow out.
fn glow_goes_out_last(app: &mut App, name: &str) {
    let (_, _) = frames_stop(app);
    let now = app.world().resource::<Time<Real>>().elapsed_secs();
    assert_eq!(
        app.world().resource::<Glows>().out,
        Some(now),
        "{name}: out in the last frame"
    );
    assert_eq!(changes_in_a_frame(app), at_rest(), "{name}: left part way");
    assert!(all::<With<EdgeGlow>>(app).is_empty(), "{name}: out");
}

/// A fling that runs into an end of its list lights that edge, and an
/// idle app draws the glow until it is out, whatever input came last, at
/// the top and at the bottom.
///
/// Wrong answer: frames asked for only while the fling moves, the guess
/// a game's pacing makes from `ScrollDrag::flinging`: the fling stops in
/// the frame it lights the edge, and the glow stays lit, part way through
/// its fade, until the next input. Ruled out by: the glow lit by the
/// fling and not the drag (the finger never pulls past the end), then
/// out in the last frame. A glow that asks only for its top edge is ruled
/// out by the bottom.
#[test]
fn an_idle_app_fades_a_flings_glow_out() {
    for (name, mut app) in lists() {
        let scroll = one::<Scroll>(&mut app);
        app.world_mut().get_mut::<ScrollPosition>(scroll).unwrap().y = 150.0;
        frames(&mut app, 2);
        fling(&mut app, FLING_FROM, 15.0);
        count_glows(&mut app);
        glow_goes_out_last(&mut app, name);
        assert_eq!(
            app.world().resource::<Glows>().lit,
            1,
            "{name}: by the fling"
        );
        let at = app.world().get::<ScrollPosition>(scroll).unwrap().y;
        assert_eq!(at, 0.0, "{name}: at the top");
    }
    for (name, mut app) in lists() {
        let scroll = one::<Scroll>(&mut app);
        let end = {
            let node = app.world().get::<ComputedNode>(scroll).unwrap();
            (node.content_size().y - node.size().y) * node.inverse_scale_factor()
        };
        app.world_mut().get_mut::<ScrollPosition>(scroll).unwrap().y = end - 150.0;
        frames(&mut app, 2);
        fling(&mut app, FLING_FROM, -15.0);
        count_glows(&mut app);
        glow_goes_out_last(&mut app, name);
        assert_eq!(
            app.world().resource::<Glows>().lit,
            1,
            "{name}: by the fling"
        );
        let at = app.world().get::<ScrollPosition>(scroll).unwrap().y;
        assert!(
            (at - end).abs() < 0.5,
            "{name}: at the bottom, {at} of {end}"
        );
    }
}

/// A finger that lands and rests on a list whose glow a fling lit, on
/// rows that take no press, holds nothing: the glow fades out under it all the same, drawn to the end.
///
/// Wrong answer: frames left to the finger whenever one is down, as if
/// it held the glow: the glow stays lit, part way, under a still finger.
#[test]
fn an_idle_app_fades_a_glow_under_a_resting_finger() {
    for (name, mut app) in lists() {
        // Rows that take no press, so the finger sets nothing off.
        for control in all::<With<Interactive>>(&mut app) {
            app.world_mut()
                .entity_mut(control)
                .insert(InteractionDisabled);
        }
        let scroll = one::<Scroll>(&mut app);
        app.world_mut().get_mut::<ScrollPosition>(scroll).unwrap().y = 150.0;
        frames_stop(&mut app);
        fling(&mut app, FLING_FROM, 15.0);
        count_glows(&mut app);
        // The fling runs until it strikes the top.
        while app.world().resource::<Glows>().lit == 0 {
            app.update();
        }
        touch(&mut app, TouchPhase::Started, FLING_FROM);
        glow_goes_out_last(&mut app, name);
    }
}

/// A finger held still lets an idle app sleep, though what it holds is
/// not at rest: a scroll pulled past its top, its edge lit, and a carousel
/// dragged between pages. The finger moves them, and wakes the app for
/// it.
///
/// Wrong answers: a held glow, or a carousel under the finger, taken for
/// one that moves on its own and asking for every frame, which keeps a
/// phone at its full frame rate for as long as a finger rests on it.
#[test]
fn an_idle_app_sleeps_under_a_still_finger() {
    for (name, mut app) in tea_parties(600) {
        let scroll = one::<Scroll>(&mut app);
        let scroll = rect(&app, scroll);
        let mut finger = Vec2::new(scroll.center().x, scroll.min.y + 40.0);
        touch(&mut app, TouchPhase::Started, finger);
        app.update();
        for _ in 0..4 {
            finger.y += 30.0;
            touch(&mut app, TouchPhase::Moved, finger);
            app.update();
        }
        frames_stop(&mut app);
        assert_eq!(all::<With<EdgeGlow>>(&mut app).len(), 1, "{name}: lit");
    }
    let mut app = gallery();
    let carousel = one::<Carousel>(&mut app);
    drag_carousel(&mut app, carousel);
    frames_stop(&mut app);
    let pan = app.world().get::<Carousel>(carousel);
    assert!(pan.unwrap().dragging(), "under the finger");
}

/// Drags `carousel` a third of the way to its next page, and leaves the
/// finger down on it.
fn drag_carousel(app: &mut App, carousel: Entity) -> Vec2 {
    let mut finger = rect(app, carousel).center();
    touch(app, TouchPhase::Started, finger);
    app.update();
    for _ in 0..3 {
        finger.x -= 30.0;
        touch(app, TouchPhase::Moved, finger);
        app.update();
    }
    finger
}

/// A carousel dragged a third of the way to its next page, 30 dp a
/// frame (1800 dp/s), then held still under the finger for a second
/// before it lifts, springs back to its page: the finger had stopped
/// (Android's `ASSUME_POINTER_STOPPED_TIME`, 40 ms), so it doesn't flick.
/// An idle app runs a frame only for input or when the frame before asked
/// for it, so the lift, a second on, comes in the frame after the last it
/// asked for.
///
/// Wrong answer: a stop told by a whole frame between, with no frame
/// asked for once the finger rests: the lift comes in the frame after the
/// last move, reads as a flick at 1800 dp/s, and turns the page.
#[test]
fn a_carousel_held_still_before_its_lift_springs_back() {
    let mut app = gallery();
    let carousel = one::<Carousel>(&mut app);
    let mut finger = rect(&app, carousel).center();
    touch(&mut app, TouchPhase::Started, finger);
    app.update();
    let mut asked = false;
    for _ in 0..3 {
        finger.x -= 30.0;
        touch(&mut app, TouchPhase::Moved, finger);
        asked = asking(&mut app, App::update).1;
    }
    for _ in 0..REST_LIMIT {
        if !asked {
            break;
        }
        asked = asking(&mut app, App::update).1;
    }
    assert!(!asked, "frames never stop coming under the resting finger");
    touch(&mut app, TouchPhase::Ended, finger);
    a_frame_after(&mut app, 1.0);
    frames_stop(&mut app);
    assert_eq!(app.world().get::<Pager>(carousel).unwrap().page, 0);
}

/// A carousel dragged part way and let go of springs to its page,
/// which an idle app draws to the end.
///
/// Wrong answer: a spring that asks for no frame after a lift: the pages
/// stay where the finger left them.
#[test]
fn an_idle_app_springs_a_let_go_carousel_to_its_page() {
    let mut app = gallery();
    let carousel = one::<Carousel>(&mut app);
    let finger = drag_carousel(&mut app, carousel);
    touch(&mut app, TouchPhase::Ended, finger);
    left_alone(&mut app, &at_rest());
    let pan = *app.world().get::<Carousel>(carousel).unwrap();
    let page = app.world().get::<Pager>(carousel).unwrap().page;
    assert!(pan.settled(), "at rest");
    assert_eq!(pan.pan(), page as f32, "on its page");
}

/// A button pressed and let go eases back to its look at rest, which an
/// idle app draws to the end.
///
/// Wrong answer: a skin's ease that asks for no frame: the button stays
/// part way back from its pressed look until the next input.
#[test]
fn an_idle_app_eases_a_let_go_press_to_rest() {
    for (name, mut app) in tea_parties(900) {
        let button = all::<With<Button>>(&mut app)[0];
        let at = rect(&app, button).center();
        touch(&mut app, TouchPhase::Started, at);
        frames(&mut app, 3);
        touch(&mut app, TouchPhase::Ended, at);
        left_alone(&mut app, &at_rest());
        let state = app.world().get::<VisualState>(button).copied();
        assert_eq!(state, Some(VisualState::Idle), "{name}");
    }
}

/// A screen faded out from code, and left alone, fades to the end.
///
/// Wrong answer: a fade that asks for no frame: the screen stays as
/// faint as the frame that began it left it.
#[test]
fn an_idle_app_fades_a_screen_to_the_end() {
    for (_, mut app) in tea_parties(900) {
        let root = one::<SafeAreaRoot>(&mut app);
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.5, AfterFade::Stay));
        left_alone(&mut app, &at_rest());
    }
}

/// A carousel turned to another page from code, and left alone, springs
/// all the way there.
///
/// Wrong answer: a carousel's spring that asks for no frame: the pages
/// stay where the frame of the turn left them.
#[test]
fn an_idle_app_springs_a_carousel_to_its_page() {
    let mut app = gallery();
    let carousel = one::<Carousel>(&mut app);
    app.world_mut().get_mut::<Pager>(carousel).unwrap().page = 1;
    left_alone(&mut app, &at_rest());
    let pan = *app.world().get::<Carousel>(carousel).unwrap();
    assert!(pan.settled());
    assert_eq!(pan.pan(), 1.0);
}

/// A fade of endless seconds never gets anywhere, as `FadeOut` says, so it
/// asks for no frame: the screen it covers lets an idle app sleep.
///
/// Wrong answers: a fade taken as on its way while it isn't over, which
/// an endless one never is: the app never sleeps again. And one put on
/// that asks for the frame to start in, though it never starts.
#[test]
fn an_endless_fade_lets_an_idle_app_sleep() {
    for (name, mut app) in tea_parties(900) {
        let root = one::<SafeAreaRoot>(&mut app);
        fade_in_last(&mut app, root, FadeOut::new(f32::INFINITY, AfterFade::Stay));
        let (ran, _) = frames_stop(&mut app);
        assert_eq!(ran, 1, "{name}: not even as it is put on");
        assert_eq!(changes_in_a_frame(&mut app), at_rest(), "{name}");
    }
}

/// Skins whose easing takes endless seconds never get anywhere, so a
/// button pressed and held asks for no frame to ease to its pressed look,
/// whether it is endless in everything or only in its colours or its
/// glow or motion: an ease that can't end is on no way.
///
/// Wrong answer: a look taken as on its way while it isn't at its
/// target, which one that never moves never is: the app never sleeps
/// again. And an ease taken to end if any of its rates moves, or a rate
/// of 0 taken to move.
#[test]
fn endless_easing_lets_an_idle_app_sleep() {
    let endless = f32::INFINITY;
    for (seconds, slow) in [(endless, endless), (endless, 0.3), (0.3, endless)] {
        for (name, mut app) in tea_parties(900) {
            if name == "neon" {
                app.insert_resource(neon_ui::skin::SkinEasing::from_seconds(seconds, slow));
            } else {
                app.insert_resource(pastel_ui::skin::SkinEasing::from_seconds(seconds, slow));
            }
            let button = all::<With<Button>>(&mut app)[0];
            let at = rect(&app, button).center();
            touch(&mut app, TouchPhase::Started, at);
            frames_stop(&mut app);
            let state = app.world().get::<VisualState>(button).copied();
            assert_eq!(state, Some(VisualState::Pressed), "{name}: held");
            if seconds == slow {
                // Nothing moves at all, so nothing is written.
                assert_eq!(changes_in_a_frame(&mut app), at_rest(), "{name}");
            }
        }
    }
}

/// An over fade put on again, in a frame, asks for no frame: it has
/// nowhere to go.
///
/// Wrong answer: a fade put on taken as on its way when it has just come
/// to its end.
#[test]
fn a_fade_put_on_again_once_over_lets_an_idle_app_sleep() {
    for (name, mut app) in tea_parties(900) {
        let root = one::<SafeAreaRoot>(&mut app);
        let fade = FadeOut::new(0.25, AfterFade::Stay);
        app.world_mut().entity_mut(root).insert(fade);
        left_alone(&mut app, &at_rest());
        fade_in_last(&mut app, root, fade);
        let (ran, _) = frames_stop(&mut app);
        assert_eq!(ran, 1, "{name}");
    }
}

/// Pauses the game's clock, `Time<Virtual>`, as a pause menu does.
fn pause_game_time(app: &mut App) {
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
}

/// Whether Bevy's runner would run another frame for the requests `app`
/// still keeps: it reads every one kept, not only the last frame's.
fn requests_kept(app: &App) -> usize {
    app.world()
        .resource::<Messages<bevy::window::RequestRedraw>>()
        .len()
}

/// With the game's clock paused, as under a pause menu, the kit's UI
/// still moves, and an idle app draws each motion to its end and then
/// sleeps: a press eased back, a fade, a carousel's spring and a pulled
/// glow let go of. Bevy keeps no request past the frame after the last.
///
/// Wrong answers: motion stepped by the game's clock, which stands still:
/// nothing moves, and each motion asks for every frame for as long as the
/// pause lasts. And requests left to Bevy's message update, which waits
/// on a fixed step that a paused clock never takes: the last request is
/// kept, and Bevy's runner, which reads every one kept, runs frame after
/// frame.
#[test]
fn an_idle_app_with_game_time_paused_draws_the_ui_to_rest() {
    for (name, mut app) in tea_parties(900) {
        let button = all::<With<Button>>(&mut app)[0];
        let at = rect(&app, button).center();
        touch(&mut app, TouchPhase::Started, at);
        frames(&mut app, 3);
        pause_game_time(&mut app);
        touch(&mut app, TouchPhase::Ended, at);
        left_alone(&mut app, &at_rest());
        let state = app.world().get::<VisualState>(button).copied();
        assert_eq!(state, Some(VisualState::Idle), "{name}: eased back");
        assert_eq!(requests_kept(&app), 0, "{name}: after the press");

        let root = one::<SafeAreaRoot>(&mut app);
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.5, AfterFade::Stay));
        left_alone(&mut app, &at_rest());
        assert_eq!(requests_kept(&app), 0, "{name}: after the fade");
    }
    for (name, mut app) in tea_parties(600) {
        pause_game_time(&mut app);
        let scroll = one::<Scroll>(&mut app);
        let scroll = rect(&app, scroll);
        let mut finger = Vec2::new(scroll.center().x, scroll.min.y + 40.0);
        touch(&mut app, TouchPhase::Started, finger);
        app.update();
        for _ in 0..4 {
            finger.y += 30.0;
            touch(&mut app, TouchPhase::Moved, finger);
            app.update();
        }
        touch(&mut app, TouchPhase::Ended, finger);
        left_alone(&mut app, &at_rest());
        assert!(all::<With<EdgeGlow>>(&mut app).is_empty(), "{name}: out");
    }
    let mut app = gallery();
    pause_game_time(&mut app);
    let carousel = one::<Carousel>(&mut app);
    app.world_mut().get_mut::<Pager>(carousel).unwrap().page = 1;
    left_alone(&mut app, &at_rest());
    assert_eq!(app.world().get::<Carousel>(carousel).unwrap().pan(), 1.0);
}

/// With the game's clock paused, a flick still turns a carousel's page:
/// how fast a finger moves is measured by the clock that runs.
///
/// Wrong answer: a swipe's speed timed by the game's clock, under which
/// every move takes no time: no speed is measured, and a short flick,
/// which turns the page with the clock running, springs back.
#[test]
fn a_flick_turns_a_carousel_with_game_time_paused() {
    let flicked = |paused: bool| {
        let mut app = gallery();
        if paused {
            pause_game_time(&mut app);
        }
        let carousel = one::<Carousel>(&mut app);
        let mut finger = rect(&app, carousel).center();
        touch(&mut app, TouchPhase::Started, finger);
        app.update();
        for _ in 0..3 {
            finger.x -= 12.0;
            touch(&mut app, TouchPhase::Moved, finger);
            app.update();
        }
        touch(&mut app, TouchPhase::Ended, finger);
        left_alone(&mut app, &at_rest());
        app.world().get::<Pager>(carousel).unwrap().page
    };
    assert_eq!(flicked(false), 1, "a flick");
    assert_eq!(flicked(true), 1, "paused");
}

/// A button pressed, held still for `held` seconds, during which an idle
/// app sleeps, and let go: its frame's colour in the frame of the lift.
fn first_step_of_a_release(app: &mut App, held: f32) -> BorderColor {
    let button = all::<With<Button>>(app)[0];
    let at = rect(app, button).center();
    touch(app, TouchPhase::Started, at);
    frames_stop(app);
    touch(app, TouchPhase::Ended, at);
    a_frame_after(app, held);
    *app.world().get::<BorderColor>(button).unwrap()
}

/// A press let go of after the app slept under the finger eases back from
/// the same first step as one let go of at once: the lift starts the
/// motion, and the time slept is not its own.
///
/// Wrong answer: an ease's first step the whole time since the frame
/// before, which takes in the sleep: after a second's press (a quarter
/// second, as Bevy caps the game's clock) the button snaps back in one
/// frame instead of easing.
#[test]
fn a_motion_set_off_after_a_sleep_starts_from_a_frame_step() {
    for ((name, mut at_once), (_, mut slept)) in tea_parties(900).into_iter().zip(tea_parties(900))
    {
        let at_once = first_step_of_a_release(&mut at_once, ui_testkit::DT);
        let slept = first_step_of_a_release(&mut slept, 1.0);
        assert_eq!(slept, at_once, "{name}");
    }
}

/// A screen faded from a game's system in `Last`, after the kit's fades
/// ticked in that frame, still fades to the end in an idle app: a fade
/// just put on asks for the frame that starts it, and the screen's nodes
/// are dimmed to nothing and inert by the end.
///
/// Wrong answers: a fade that asks only once it has ticked: put on after
/// the frame's tick, nothing asks for the next frame, and the screen stays
/// unfaded until the next input; and a fade that lets go of what it marks
/// after the frame's shares are worked out, in that frame, leaving the
/// screen drawn in full and on the pointer while the fade runs (ruled out
/// by a button's painted border, clear at the end, and off the pointer).
#[test]
fn an_idle_app_fades_a_screen_faded_late_in_the_frame() {
    for (name, mut app) in tea_parties(900) {
        let root = one::<SafeAreaRoot>(&mut app);
        let button = all::<With<Button>>(&mut app)[0];
        let border = |app: &App| app.world().get::<BorderColor>(button).unwrap().top.alpha();
        assert!(border(&app) > 0.0, "{name}: a border that shows");
        fade_in_last(&mut app, root, FadeOut::new(0.5, AfterFade::Stay));
        left_alone(&mut app, &at_rest());
        assert_eq!(border(&app), 0.0, "{name}: faded out");
        assert_eq!(
            app.world().get::<bevy::picking::Pickable>(button),
            Some(&bevy::picking::Pickable::IGNORE),
            "{name}: off the pointer"
        );
    }
}

/// A fade a game puts on `root` in the next frame's `Last`, after the
/// kit's fades ticked.
#[derive(Resource)]
struct FadeNow(Entity, FadeOut);

/// Has the next frame put `fade` on `root` from a game's system in `Last`.
fn fade_in_last(app: &mut App, root: Entity, fade: FadeOut) {
    app.insert_resource(FadeNow(root, fade)).add_systems(
        Last,
        |now: Option<Res<FadeNow>>, mut commands: Commands| {
            if let Some(now) = now {
                commands.entity(now.0).insert(now.1);
                commands.remove_resource::<FadeNow>();
            }
        },
    );
}

/// The kit systems that read a clock only to time input (when a finger
/// moved or lifted), and so move nothing by it.
const TIMING_INPUT: [&str; 4] = [
    "headless_ui::scroll::follow_fingers",
    "headless_ui::scroll::forget_lost_drags",
    "headless_ui::headless::pager::end_swipes",
    "headless_ui::headless::pager::hold_swipes_still",
];

/// Each system of the kits in `app`'s schedules that reads a clock but
/// writes no request for a frame, and isn't one that only times input.
fn on_a_clock_asking_for_nothing(mut app: App) -> Vec<String> {
    use bevy::window::RequestRedraw;
    app.update();
    let world = app.world();
    let clocks = [
        world.component_id::<Time>(),
        world.component_id::<Time<Real>>(),
        world.component_id::<Time<Virtual>>(),
        world.component_id::<Time<Fixed>>(),
    ]
    .map(|id| id.expect("the clocks are in"));
    let requests = world
        .component_id::<Messages<RequestRedraw>>()
        .expect("requests are registered");
    let mut found = Vec::new();
    for (_, schedule) in world.resource::<Schedules>().iter() {
        let Ok(systems) = schedule.systems_with_access() else {
            continue;
        };
        for (_, system) in systems {
            let name = system.system().name().to_string();
            let kit = ["headless_ui::", "neon_ui::", "pastel_ui::"]
                .iter()
                .any(|kit| name.contains(kit));
            if !kit || TIMING_INPUT.contains(&name.as_str()) {
                continue;
            }
            let access = system.access().to_filtered_access_set();
            let access = access.combined_access();
            let on_a_clock = clocks.iter().any(|&clock| access.has_read(clock));
            if on_a_clock && !access.has_write(requests) {
                found.push(name);
            }
        }
    }
    found
}

/// Every system of the kits that reads a clock asks for frames, through
/// `NextFrame`, unless it only times input: a motion a kit adds can't
/// move by the clock and leave an idle app to stall it part way, with no
/// test of its own to show it.
///
/// Wrong answer: a system that moves something by `Res<Time>` and writes
/// no request, as each animation did before it asked. Ruled out by: the
/// check finding exactly such a system in a probe app, and none in the
/// kits.
#[test]
fn every_kit_system_on_a_clock_asks_for_frames() {
    assert_eq!(
        on_a_clock_asking_for_nothing(neon(600)),
        Vec::<String>::new()
    );
    assert_eq!(
        on_a_clock_asking_for_nothing(pastel(600)),
        Vec::<String>::new()
    );
    // The check sees a kit system that moves by the clock and asks for
    // nothing: one of headless_ui's, by its name, in a probe.
    let mut app = neon(600);
    app.add_systems(Update, probe::headless_ui::eases_silently);
    assert_eq!(
        on_a_clock_asking_for_nothing(app),
        ["pacing::probe::headless_ui::eases_silently"]
    );
}

/// A system named as headless_ui's would be.
mod probe {
    pub(super) mod headless_ui {
        use bevy::prelude::*;

        pub(in super::super) fn eases_silently(time: Res<Time>, mut nodes: Query<&mut Node>) {
            for mut node in &mut nodes {
                node.left = px(time.elapsed_secs());
            }
        }
    }
}
