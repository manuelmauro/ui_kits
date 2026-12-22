//! What the kits colour on whole screens is a paint: every colour a kit
//! widget is drawn in is the kit's to derive (the ADR *The kit owns the
//! used layer*, slice 4c), so a fade dims it from its paint, and a game
//! colouring its own nodes through the kits' `themed` and `tinted` gets a
//! paint too.

use bevy::{
    input::touch::TouchPhase,
    prelude::*,
    text::{StrikethroughColor, UnderlineColor},
};
use headless_ui::{
    headless::Dropdown,
    overscroll::EdgeGlow,
    paint::{ImageTint, Inked, InkedBorder, InkedTint, Paint},
    scroll::Scroll,
};
use neon_ui::{
    chart::{LegendEntry, NeonLegend},
    containers::{NeonCallout, NeonModal},
    controls::NeonCheckbox,
    display::{NeonBar, NeonDots},
    theme::Tint as NeonTint,
};
use pastel_ui::{containers::PastelModal, controls::PastelCheckbox};
use ui_testkit::{frames, layout_app, load_faces, one, rect, showing, touch};

/// Frames for a screen to be in place: a chart draws its parts a frame after
/// it is laid out.
const IN_PLACE: usize = 5;

/// neon_ui in a phone's window `height` dp tall.
fn neon(height: u32) -> App {
    let mut app = layout_app(412, height, neon_ui::NeonUiPlugins);
    load_faces(&mut app, neon_ui::theme::FACES);
    app
}

/// pastel_ui in a phone's window.
fn pastel() -> App {
    let mut app = layout_app(412, 900, pastel_ui::PastelUiPlugins);
    load_faces(&mut app, pastel_ui::theme::FACES);
    app
}

/// Every entity that has `C` other than as Bevy brings it (its default),
/// and neither a paint of it nor what the kit covers it with, if
/// `covered` says.
fn raw<C: Component + Default + PartialEq>(
    app: &mut App,
    painted: impl Fn(EntityRef) -> bool,
) -> Vec<Entity> {
    let world = app.world_mut();
    let mut nodes = world.query::<(Entity, &C)>();
    let found: Vec<Entity> = nodes
        .iter(world)
        .filter(|(_, c)| **c != C::default())
        .map(|(e, _)| e)
        .collect();
    found
        .into_iter()
        .filter(|&e| !painted(app.world().entity(e)))
        .collect()
}

/// The colour components a kit's node is drawn in that are drawn raw,
/// by name: the kit draws none of them from a paint.
fn drawn_raw(app: &mut App) -> Vec<(&'static str, Entity)> {
    fn has<T: Component>(e: EntityRef) -> bool {
        e.contains::<T>()
    }
    let mut found = Vec::new();
    macro_rules! bare {
        ($($c:ty),+) => {$(
            for e in raw::<$c>(app, has::<Paint<$c>>) {
                found.push((stringify!($c), e));
            }
        )+};
    }
    bare!(
        BackgroundColor,
        OuterColor,
        BackgroundGradient,
        BorderGradient,
        BoxShadow,
        TextShadow,
        TextBackgroundColor,
        StrikethroughColor,
        UnderlineColor
    );
    for e in raw::<BorderColor>(app, |e| {
        has::<Paint<BorderColor>>(e) || has::<InkedBorder>(e)
    }) {
        found.push(("BorderColor", e));
    }
    for e in raw::<TextColor>(app, |e| has::<Paint<TextColor>>(e) || has::<Inked>(e)) {
        found.push(("TextColor", e));
    }
    // An image's tint, which is white as Bevy brings it.
    let world = app.world_mut();
    let mut images = world.query::<(Entity, &ImageNode)>();
    let tinted: Vec<Entity> = images
        .iter(world)
        .filter(|(_, image)| image.color != Color::WHITE)
        .map(|(e, _)| e)
        .collect();
    for e in tinted {
        let e = app.world().entity(e);
        if !has::<Paint<ImageTint>>(e) && !has::<InkedTint>(e) {
            found.push(("ImageNode", e.id()));
        }
    }
    found
}

/// Pulls the gallery past its top and lets go, its edge still lit, and
/// opens its dropdown: in a window too short for it, so it scrolls.
fn light_the_edge_and_open_the_dropdown(app: &mut App) {
    let dropdown = one::<Dropdown>(app);
    let scroll = one::<Scroll>(app);
    let area = rect(app, scroll);
    let mut finger = Vec2::new(area.center().x, area.min.y + 40.0);
    touch(app, TouchPhase::Started, finger);
    app.update();
    for _ in 0..4 {
        finger.y += 30.0;
        touch(app, TouchPhase::Moved, finger);
        app.update();
    }
    touch(app, TouchPhase::Ended, finger);
    app.update();
    app.world_mut().get_mut::<Dropdown>(dropdown).unwrap().open = true;
    frames(app, 2);
    one::<EdgeGlow>(app);
}

/// Checks every checkbox on the screen, and moves its bars and dots on,
/// so what restyles them has drawn.
fn restyle(app: &mut App) {
    let world = app.world_mut();
    let checkboxes: Vec<Entity> = world
        .query_filtered::<Entity, Or<(With<NeonCheckbox>, With<PastelCheckbox>)>>()
        .iter(world)
        .collect();
    for checkbox in checkboxes {
        world.entity_mut(checkbox).insert(bevy::ui::Checked);
    }
    for mut bar in world.query::<&mut NeonBar>().iter_mut(world) {
        bar.value = 0.3;
    }
    for mut dots in world.query::<&mut NeonDots>().iter_mut(world) {
        dots.current = 1;
    }
    frames(app, IN_PLACE);
}

/// Every colour a kit draws on its screens is drawn from a paint, as each
/// widget spawns, as it restyles (a checkbox checked, a bar and dots
/// moved), as a dropdown opens and an edge glows, and on a game's node
/// coloured through the kit's `tinted`: so the fade dims each from its
/// paint, and a raw colour on a screen is the game's own.
///
/// Wrong answer: any one of the kits' writers left writing a raw colour
/// (a skin's frame or glow, a pattern layer's ink, a checkbox's box, a
/// bar's fill, a chart's line, a static node's `themed` colour), each of
/// which is listed by name and node.
#[test]
fn every_colour_a_kit_draws_on_a_screen_is_a_paint() {
    let neon_extras = bsn! {
        Node Children [
            @NeonCallout { @color: {NeonTint::FORWARD} }
            --
            @NeonLegend { @entries: vec![LegendEntry::new("YOU", NeonTint::POINTER)] }
            --
            @NeonModal
        ]
    };
    let pastel_extras = bsn! {
        Node Children [ @PastelModal ]
    };
    let mut screens = [
        (
            "neon tea party",
            showing(neon(900), screens::neon::tea_party(), IN_PLACE),
        ),
        (
            "neon gallery",
            showing(neon(500), screens::neon::gallery(), IN_PLACE),
        ),
        (
            "neon list",
            showing(neon(900), screens::neon::list(3), IN_PLACE),
        ),
        ("neon extras", showing(neon(900), neon_extras, IN_PLACE)),
        (
            "pastel tea party",
            showing(pastel(), screens::pastel::tea_party(), IN_PLACE),
        ),
        (
            "pastel list",
            showing(pastel(), screens::pastel::list(3), IN_PLACE),
        ),
        ("pastel extras", showing(pastel(), pastel_extras, IN_PLACE)),
    ];
    for (name, app) in &mut screens {
        assert_eq!(drawn_raw(app), Vec::new(), "{name}, as it spawns");
        if *name == "neon gallery" {
            light_the_edge_and_open_the_dropdown(app);
            assert_eq!(drawn_raw(app), Vec::new(), "{name}, open and lit");
        }
        restyle(app);
        assert_eq!(drawn_raw(app), Vec::new(), "{name}, restyled");
    }
}
