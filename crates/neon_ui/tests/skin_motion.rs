//! Traces of a skinned button easing between its looks (idle, hover,
//! pressed, disabled) on a fixed 60 fps clock, as `insta` snapshots: the
//! colours it is drawn in, its glow and its nudge, frame by frame.

mod support;

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui::{InteractionDisabled, Pressed},
    ui_widgets::Button,
};
use headless_ui::{
    anim::{AfterFade, FadeOut},
    paint::Paint,
    schedule::UiPhase,
};
use neon_ui::{controls::NeonTextButton, skin::SkinEasing};
use support::{Align::*, Column, Row, fixed, hex};

fn button(app: &mut App) -> Entity {
    app.world_mut()
        .commands()
        .spawn_scene(bsn! { @NeonTextButton { @label: "GO" } });
    app.update();
    app.update();
    ui_testkit::one::<Button>(app)
}

/// What a frame does to the button.
#[derive(Clone, Copy)]
enum Input {
    Hover(bool),
    Press(bool),
    Disable(bool),
}

const COLUMNS: [Column; 9] = [
    Column("frame", 5, Right),
    Column("input", 9, Left),
    Column("phase", 6, Left),
    Column("fill", 9, Left),
    Column("edge", 9, Left),
    Column("text", 9, Left),
    Column("glow", 9, Left),
    Column("blur", 4, Right),
    Column("nudge", 0, Left),
];

/// Runs `script`, each input followed by its count of frames, and writes
/// each frame's look of `button` after it runs.
fn trace(app: &mut App, button: Entity, script: &[(Input, usize)], every: usize) -> String {
    let label = app.world().get::<Children>(button).unwrap()[0];
    let text_of = |app: &App| {
        let mut stack = vec![label];
        while let Some(e) = stack.pop() {
            if let Some(color) = app.world().get::<TextColor>(e) {
                return color.0;
            }
            stack.extend(app.world().get::<Children>(e).into_iter().flatten());
        }
        Color::NONE
    };
    let mut rows: Vec<Row> = Vec::new();
    let mut frame = 0;
    let mut before = String::new();
    for &(input, frames) in script {
        let name = match input {
            Input::Hover(on) => {
                app.world_mut().entity_mut(button).insert(Hovered(on));
                if on { "hover" } else { "hover off" }
            }
            Input::Press(true) => {
                app.world_mut().entity_mut(button).insert(Pressed);
                "press"
            }
            Input::Press(false) => {
                app.world_mut().entity_mut(button).remove::<Pressed>();
                "let go"
            }
            Input::Disable(true) => {
                app.world_mut()
                    .entity_mut(button)
                    .insert(InteractionDisabled);
                "disable"
            }
            Input::Disable(false) => {
                app.world_mut()
                    .entity_mut(button)
                    .remove::<InteractionDisabled>();
                "enable"
            }
        };
        for i in 0..frames {
            frame += 1;
            app.update();
            let world = app.world();
            let fill = world.get::<BackgroundColor>(button).unwrap().0;
            let edge = world.get::<BorderColor>(button).unwrap().right;
            let shadow = &world.get::<BoxShadow>(button).unwrap().0[0];
            let blur = match shadow.blur_radius {
                Val::Px(px) => fixed(px, 1),
                other => format!("{other:?}"),
            };
            let nudge_px = world.get::<UiTransform>(button).unwrap().translation.x;
            let nudge = match nudge_px {
                Val::Px(px) => fixed(px, 2),
                other => format!("{other:?}"),
            };
            let input = if i == 0 { name } else { "" };
            let look = [
                hex(fill),
                hex(edge),
                hex(text_of(app)),
                hex(shadow.color),
                blur,
                nudge,
            ];
            // Exactly, where the hex columns round.
            let now = format!(
                "{:?} {:?} {:?} {:?} {:?}",
                fill.to_linear(),
                edge.to_linear(),
                shadow.color.to_linear(),
                shadow.blur_radius,
                nudge_px,
            );
            // Easing while the look changes; still once it stops.
            let phase = if now == before { "still" } else { "easing" };
            before = now;
            let mut cells = vec![frame.to_string(), input.to_owned(), phase.to_owned()];
            cells.extend(look);
            rows.push(Row {
                frame,
                key: phase.to_owned(),
                cells,
                input: input.to_owned(),
            });
        }
    }
    support::table(&COLUMNS, &rows, every)
}

/// At the default easing (24 a second, colours and glow alike): hovered,
/// pressed by a key, let go, left, then disabled and enabled again.
#[test]
fn a_button_eases_through_its_looks() {
    let mut app = support::kit_app();
    let button = button(&mut app);
    let script = [
        (Input::Hover(true), 20),
        (Input::Press(true), 20),
        (Input::Press(false), 20),
        (Input::Hover(false), 20),
        (Input::Disable(true), 20),
        (Input::Disable(false), 20),
    ];
    insta::assert_snapshot!(trace(&mut app, button, &script, 5));
}

/// Easing set as CSS transitions, 0.12 s for the colours and 0.3 s for
/// the glow: the glow lags the fill in and out.
#[test]
fn the_glow_can_lag_the_colours() {
    let mut app = support::kit_app();
    app.insert_resource(SkinEasing::from_seconds(0.12, 0.3));
    let button = button(&mut app);
    let script = [(Input::Hover(true), 40), (Input::Hover(false), 40)];
    insta::assert_snapshot!(trace(&mut app, button, &script, 4));
}

/// The colours of a button's fill, frame (its top and its stripe) and
/// glow: as drawn, or as its paints if `painted`.
fn colours(world: &World, button: Entity, painted: bool) -> [Color; 4] {
    let (fill, frame, glow) = if painted {
        (
            world.get::<Paint<BackgroundColor>>(button).unwrap().0,
            world.get::<Paint<BorderColor>>(button).unwrap().0,
            world.get::<Paint<BoxShadow>>(button).unwrap().0.clone(),
        )
    } else {
        (
            *world.get::<BackgroundColor>(button).unwrap(),
            *world.get::<BorderColor>(button).unwrap(),
            world.get::<BoxShadow>(button).unwrap().clone(),
        )
    };
    // None yet in the frame it spawns, before the kit first draws it.
    let glow = glow.0.first().map_or(Color::NONE, |shadow| shadow.color);
    [fill.0, frame.top, frame.left, glow]
}

/// The button's colours as painted and as drawn, just after the looks are
/// eased in `Update`.
#[derive(Resource, Default)]
struct AfterTheLooks(Option<([Color; 4], [Color; 4])>);

fn after_the_looks(world: &mut World) {
    let button = world
        .query_filtered::<Entity, With<Button>>()
        .single(world)
        .ok();
    let seen = button.map(|b| (colours(world, b, true), colours(world, b, false)));
    world.resource_mut::<AfterTheLooks>().0 = seen;
}

/// A skin paints its fill, its frame and its glow, and the kit alone
/// draws them: as a button eases to its hover, its `BackgroundColor`,
/// `BorderColor` and `BoxShadow` are the frame before's all through
/// `Update`, while its paints move on, and are the paints once the frame
/// is drawn; under a fade, the paints dimmed by the fade's share.
///
/// Wrong answers: a skin that writes the colour components as well as, or
/// instead of, their paints, two writers of one field or a raw colour the
/// fade dims only while it tracks raw colours (ruled out by each as the
/// frame before's after the looks); and a painted colour the fade leaves
/// undimmed (ruled out by each the fade's share of its paint, each frame
/// it eases back under the fade).
#[test]
fn a_skin_paints_its_fill_frame_and_glow_and_the_kit_draws_them() {
    let mut app = support::kit_app();
    app.init_resource::<AfterTheLooks>()
        .add_systems(Update, after_the_looks.after(UiPhase::Looks));
    let button = button(&mut app);
    let drawn = |app: &App| colours(app.world(), button, false);
    let painted = |app: &App| colours(app.world(), button, true);
    assert_eq!(drawn(&app), painted(&app), "drawn in its paints");

    app.world_mut().entity_mut(button).insert(Hovered(true));
    for _ in 0..3 {
        let before = drawn(&app);
        app.update();
        let (paint, used) = app.world().resource::<AfterTheLooks>().0.unwrap();
        for i in 0..4 {
            assert_ne!(paint[i], before[i], "easing, {i}");
        }
        assert_eq!(used, before, "not written in Update");
        assert_eq!(drawn(&app), paint, "drawn in its paints");
    }

    // White, so its alpha is the fade's share.
    let white = app
        .world_mut()
        .spawn((
            Node::default(),
            neon_ui::paint::Paint(BackgroundColor(Color::WHITE)),
            ChildOf(button),
        ))
        .id();
    app.world_mut()
        .entity_mut(button)
        .insert((FadeOut::new(1.0, AfterFade::Stay), Hovered(false)));
    for _ in 0..3 {
        app.update();
        let left = app.world().get::<BackgroundColor>(white).unwrap().0.alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        let faded = painted(&app).map(|paint| paint.with_alpha(paint.alpha() * left));
        assert_eq!(drawn(&app), faded);
    }
}
