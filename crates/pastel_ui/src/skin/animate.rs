//! Skins in motion: [`skinned`] draws a widget in its skin's resting look,
//! and every frame each skinned widget eases ([`SkinEasing`]) towards the
//! look of its [`VisualState`], its pattern, lift and tilt included.

use bevy::{ecs::template::template, prelude::*};
use headless_ui::{
    interaction::VisualState,
    paint::{ContentInk, ContentPainter, ImageTint, Ink, Paint},
    redraw::{ImageRedraw, ImageRedrawItem},
    schedule::NextFrame,
};

use super::{EDGE_WIDTH, Look, Shade, Skin};
use crate::{
    pattern::{PatternFill, PatternLayer, pattern_layer},
    theme::{Palette, Tint, themed},
};

/// The look currently on screen, between two [`Skin`] looks while easing.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
#[require(VisualState, ContentInk)]
pub struct SkinState(pub(super) Option<Shade>);

/// The layer a skin prints its pattern on, for as long as there is one:
/// it goes with the layer, however that goes.
#[derive(Component, Debug)]
#[relationship_target(relationship = PatternOf)]
pub(super) struct SkinPattern(Entity);

/// The widget a pattern layer is printed for.
#[derive(Component, Debug)]
#[relationship(relationship_target = SkinPattern)]
pub(super) struct PatternOf(Entity);

/// The sheet every skinned widget is drawn as: a fill in a thin ink frame
/// ([`EDGE_WIDTH`]) with the skin's corners, a shadow under it and room to
/// lift and tilt. Colours come from the [`Skin`], and the corners too,
/// cut whenever it is put on or changed; a skin that prints a pattern
/// gets a layer for it under the widget's content.
pub fn skinned(skin: Skin) -> impl Scene {
    let idle = skin.idle;
    let fill = themed(move |p| BackgroundColor(idle.resolve(p).fill));
    let edge = themed(move |p| BorderColor::all(idle.resolve(p).edge));
    let shadow = themed(move |p| BoxShadow(vec![idle.resolve(p).box_shadow()]));
    // Not a colour, so no paint: the skin writes it.
    let transform = template(move |context| {
        Ok(idle
            .resolve(Palette::of(context.entity.world()))
            .transform())
    });
    bsn! {
        skin
        Node { border: UiRect::all(px(EDGE_WIDTH)) }
        @{fill}
        @{edge}
        @{shadow}
        @{transform}
    }
}

/// How fast skinned widgets ease towards a new look, as rates per second:
/// what is left to go shrinks by `e^-rate` each second. Insert your own to
/// change it; [`SkinEasing::DEFAULT`] unless you do.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Resource, Clone, Default, PartialEq)]
pub struct SkinEasing {
    /// The fill, pattern, frame and text colours.
    pub rate: f32,
    /// The lift, tilt and shadow: slower, as paper settles.
    pub motion_rate: f32,
}

impl SkinEasing {
    /// Colours most of the way (95%) in an eighth of a second, motion in a
    /// fifth.
    pub const DEFAULT: SkinEasing = SkinEasing {
        rate: 24.0,
        motion_rate: 15.0,
    };

    /// Easing that is most of the way (95%) there after `seconds` for the
    /// colours and `motion_seconds` for the motion, as a CSS transition of
    /// that duration would be. No time at all is no easing; endless seconds
    /// never get anywhere, and ask for no frame. endless seconds never
    /// get anywhere, and ask for no frame.
    pub fn from_seconds(seconds: f32, motion_seconds: f32) -> SkinEasing {
        let rate = |seconds: f32| {
            if seconds > 0.0 {
                3.0 / seconds
            } else {
                f32::INFINITY
            }
        };
        SkinEasing {
            rate: rate(seconds),
            motion_rate: rate(motion_seconds),
        }
    }

    /// Whether an ease at these rates comes to its end: whether each
    /// rate moves the look at all. One of endless seconds (a rate of 0)
    /// never gets anywhere, so a widget easing at it is on no way, and
    /// asks for no frame.
    fn ends(&self) -> bool {
        self.rate > 0.0 && self.motion_rate > 0.0
    }

    fn step(rate: f32, delta: f32) -> f32 {
        if rate.is_infinite() {
            1.0
        } else {
            1.0 - (-rate * delta).exp()
        }
    }
}

impl Default for SkinEasing {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A widget [`dress_skins`] cuts and prints, as its skin was put on or
/// changed, or as it has no layer.
type DressQuery<'w> = (
    Entity,
    Ref<'w, Skin>,
    &'w VisualState,
    &'w SkinState,
    &'w mut Node,
    Option<&'w SkinPattern>,
);

/// Widgets whose skin was put on or changed, or that have no layer.
type Undressed = Or<(Changed<Skin>, Without<SkinPattern>)>;

/// The pattern layers skins print on, and their ink: a layer whose paint
/// the game took away is the game's to tint, and printed all the same.
type Layers<'w, 's> = Query<
    'w,
    's,
    (
        ImageRedraw,
        &'static mut PatternLayer,
        Option<&'static mut Paint<ImageTint>>,
    ),
>;

/// Prints `layer` with the pattern of `look`, the one a widget shows or
/// eases to, at its scale. A look without one keeps the pattern printed,
/// for the ink to fade it out.
fn reprint(look: &Look, image: &mut ImageRedrawItem, layer: &mut Mut<PatternLayer>) {
    if let Some(PatternFill { pattern, scale, .. }) = look.pattern {
        image.retexture(pattern.handle());
        if layer.scale != scale {
            layer.scale = scale;
        }
    }
}

/// Cuts every widget whose [`Skin`] was put on or changed with the skin's
/// corners, and prints it with the pattern of the look it shows
/// ([`reprint`]). One whose skin prints a pattern and has no layer for
/// it, yet or any more, gets one, first among its children so it lies
/// under them, in the ink of the look it shows.
///
/// Run before the UI is laid out, after the looks are eased: a layer is
/// printed in the ink just eased to, and a widget is drawn as its skin
/// says in the frame the skin is put on or changed, however late, and
/// however it was: a skin changed in place is no insert, and no observer
/// of one sees it. The fades come later still, so a layer printed under a
/// fading node fades with it from its first frame.
pub(super) fn dress_skins(
    mut widgets: Query<DressQuery, Undressed>,
    mut layers: Layers,
    palette: Res<Palette>,
    mut commands: Commands,
) {
    for (entity, skin, state, shown, mut node, printed) in &mut widgets {
        let corners = skin.border_radius();
        if skin.is_changed() && node.border_radius != corners {
            node.border_radius = corners;
        }
        let look = skin.look(*state);
        if let Some(SkinPattern(layer)) = printed {
            if let Ok((mut image, mut layer, _)) = layers.get_mut(*layer) {
                reprint(&look, &mut image, &mut layer);
            }
            continue;
        }
        // A look with none prints the skin's, in no ink until a look with
        // one fades it in.
        let Some(fill) = look.pattern.or(skin.pattern()) else {
            continue;
        };
        // In the ink it is shown in, or is about to be.
        let ink = shown.0.unwrap_or_else(|| look.resolve(&palette)).pattern;
        let layer = commands
            .spawn_scene(pattern_layer(PatternFill {
                ink: Tint::color(ink),
                ..fill
            }))
            .insert(PatternOf(entity))
            .id();
        commands.entity(entity).insert_children(0, &[layer]);
    }
}

type SkinQuery<'w> = (
    Entity,
    &'w Skin,
    &'w VisualState,
    &'w mut SkinState,
    &'w mut ContentInk,
    &'w mut Paint<BackgroundColor>,
    &'w mut Paint<BorderColor>,
    &'w mut Paint<BoxShadow>,
    &'w mut UiTransform,
    Option<&'w SkinPattern>,
);

/// Eases every skinned widget towards the look of its state and colours
/// what is inside it to match. The fill, frame and shadow are written as
/// the widget's [`Paint`]s, and the pattern's ink as its layer's, which
/// the kit draws, dimmed under a fade. Asks for the next frame while a
/// widget is still easing.
pub(super) fn animate_skins(
    mut widgets: Query<SkinQuery>,
    mut layers: Layers,
    mut painter: ContentPainter,
    (palette, easing, mut next): (Res<Palette>, Res<SkinEasing>, NextFrame),
) {
    let t = SkinEasing::step(easing.rate, next.step());
    let motion_t = SkinEasing::step(easing.motion_rate, next.step());
    let ends = easing.ends();
    let mut moving = false;
    for item in &mut widgets {
        let (
            entity,
            skin,
            state,
            mut shown,
            mut ink,
            mut bg,
            mut border,
            mut shadow,
            mut transform,
            pattern,
        ) = item;
        if ink.0.is_none() && shown.0.is_some() {
            // An ink taken away and given back, or given anew as none:
            // what the widget showed is gone with it, so it is drawn again.
            shown.0 = None;
        }
        let look = skin.look(*state);
        let target = look.resolve(&palette);
        let shade = match shown.0 {
            Some(current) if current == target => continue,
            Some(current) if current.distance(&target) > 0.002 => current.mix(&target, t, motion_t),
            _ => target,
        };
        moving |= ends && shade != target;
        if shown.0 == Some(shade) {
            // An ease that didn't move the look (endless, or in a frame
            // that took no time) has nothing new to draw.
            continue;
        }
        shown.0 = Some(shade);

        bg.0.0 = shade.fill;
        border.0 = BorderColor::all(shade.edge);
        match shadow.0.0.first_mut() {
            Some(style) => *style = shade.box_shadow(),
            None => shadow.0.0.push(shade.box_shadow()),
        }
        *transform = shade.transform();
        if let Some(SkinPattern(layer)) = pattern
            && let Ok((mut image, mut layer, ink)) = layers.get_mut(*layer)
        {
            if let Some(mut ink) = ink {
                ink.0 = ImageTint(shade.pattern);
            }
            reprint(&look, &mut image, &mut layer);
        }
        let content = Ink {
            text: shade.text,
            mark: shade.mark,
        };
        ink.0 = Some(content);
        painter.paint(entity, content);
    }
    next.ask_if(moving);
}
