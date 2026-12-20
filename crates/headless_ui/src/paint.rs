//! Colouring what is inside a widget as its look says: its text,
//! [`InkIcon`]s and [`InkMark`]s take the widget's [`ContentInk`], down to
//! nested painted widgets and [`OwnTextColor`].
//!
//! A kit puts [`ContentInk`] on its looked widgets (a required component
//! of its skin), and paints through [`ContentPainter`] as its look eases.
//! Text spawned into a widget later is painted as the widget is now, in
//! [`UiPhase::Looks`](crate::schedule::UiPhase::Looks).
//!
//! An icon takes its colour through [`ImageRedraw`], which draws it again
//! without laying the screen out.
//!
//! A node is given a colour the kit works out how to draw, dimmed under a
//! fade, as a [`Paint`] of the colour component.

use bevy::{
    ecs::{component::Mutable, system::SystemParam},
    prelude::*,
    reflect::{GetTypeRegistration, Typed},
};

use crate::redraw::ImageRedraw;

/// The colours a widget paints what is inside it with.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, PartialEq)]
pub struct Ink {
    /// Text and [`InkIcon`]s.
    pub text: Color,
    /// [`InkMark`]s: marks made of edges, such as a chevron.
    pub mark: Color,
}

/// The [`Ink`] a widget paints its content with, as its look is now: none
/// until the look is first drawn. Painting stops at an entity that has
/// one: nested widgets paint their own content.
///
/// Whoever writes a widget's ink paints the widget's content with it
/// ([`ContentPainter::paint`]) in the same system, whenever it changes.
/// The kit paints content new under a widget in the frame it comes, in
/// [`UiPhase::Looks`](crate::schedule::UiPhase::Looks) beside the skins and
/// in no order against them, from the ink as it finds it: a newcomer comes
/// out in the new ink in a frame the ink changes only because the skin
/// that changed it paints it too.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Clone, Default, PartialEq)]
pub struct ContentInk(pub Option<Ink>);

/// Keeps the text colour of this entity and everything under it, instead of
/// taking the text colour of the widget around it.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct OwnTextColor;

/// Tints an image inside a painted widget in its text colour: a white
/// glyph drawn as an icon takes the colour its label would.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct InkIcon;

/// Draws the border of a node inside a painted widget in its mark colour:
/// a mark made of edges, such as a chevron, lights with its widget.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct InkMark;

type PaintStop = Or<(With<ContentInk>, With<OwnTextColor>)>;

/// Paints the content of widgets.
#[derive(SystemParam)]
pub struct ContentPainter<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    colors: Query<'w, 's, &'static mut TextColor>,
    icons: Query<'w, 's, ImageRedraw, With<InkIcon>>,
    marks: Query<'w, 's, &'static mut BorderColor, (With<InkMark>, Without<ContentInk>)>,
    /// Where painting stops: nested widgets paint their own content.
    stops: Query<'w, 's, (), PaintStop>,
    stack: Local<'s, Vec<Entity>>,
}

impl ContentPainter<'_, '_> {
    /// Colours the text, [`InkIcon`]s and [`InkMark`]s under `widget` with
    /// `ink`, down to nested painted widgets and [`OwnTextColor`].
    pub fn paint(&mut self, widget: Entity, ink: Ink) {
        self.stack.clear();
        self.stack
            .extend(self.children.get(widget).into_iter().flatten());
        self.paint_stack(ink);
    }

    /// Colours `part`, inside a painted widget, and what is under it as
    /// [`ContentPainter::paint`] would.
    fn paint_part(&mut self, part: Entity, ink: Ink) {
        self.stack.clear();
        self.stack.push(part);
        self.paint_stack(ink);
    }

    fn paint_stack(&mut self, ink: Ink) {
        let stack = &mut *self.stack;
        while let Some(entity) = stack.pop() {
            if self.stops.contains(entity) {
                continue;
            }
            if let Ok(mut text) = self.colors.get_mut(entity) {
                text.0 = ink.text;
            }
            if let Ok(mut icon) = self.icons.get_mut(entity) {
                icon.tint(ink.text);
            }
            if let Ok(mut mark) = self.marks.get_mut(entity) {
                *mark = BorderColor::all(ink.mark);
            }
            stack.extend(self.children.get(entity).into_iter().flatten());
        }
    }
}

type Newcomers = Or<(
    Changed<ChildOf>,
    Added<Text>,
    Added<InkIcon>,
    Added<InkMark>,
)>;

/// Colours what has just come or moved into a painted widget (text,
/// [`InkIcon`]s, [`InkMark`]s) as the widget is now: one that has settled
/// on its look isn't painted again until its look changes.
pub(crate) fn paint_newcomers(
    newcomers: Query<Entity, Newcomers>,
    parents: Query<&ChildOf>,
    widgets: Query<&ContentInk>,
    mut painter: ContentPainter,
) {
    for entity in &newcomers {
        if painter.stops.contains(entity) {
            continue;
        }
        // The nearest painted widget above, unless a stop comes first.
        let mut ink = None;
        for above in parents.iter_ancestors(entity) {
            if let Ok(widget) = widgets.get(above) {
                ink = widget.0;
                break;
            }
            if painter.stops.contains(above) {
                break;
            }
        }
        if let Some(ink) = ink {
            painter.paint_part(entity, ink);
        }
    }
}

/// What a node is drawn in, of the colour component `C`, before a fade
/// dims it: the specified value, which the game (or a kit's look) writes.
/// The kit alone writes the node's `C`, the used value, worked out from
/// the paint and the fades around the node in
/// [`UiPhase::FinalPaint`](crate::schedule::UiPhase::FinalPaint): each
/// colour of the paint, with the share of its alpha the fades leave it
/// (all of it with no fade). Only the colours are written, and `C` is
/// marked as changed only if one of them changes. Nothing is kept of what
/// the node had, so a copy, a move or a despawn leaves the kit nothing to
/// put back.
///
/// It requires `C`, so a node given a paint has its colour component, and
/// a clone that denies `C` denies the paint too, as Bevy's `deny` by
/// default denies what requires what it denies (a clone made
/// `without_required_by_components` copies the paint, which draws the
/// copy). A clone that denies the paint but copies `C` copies the colour
/// as it was drawn, dimmed or not, as a colour of the copy's own.
///
/// - **Write the paint, not `C`.** A write to `C` on a painted node is
///   undone: one made in the same frame before `FinalPaint` (by a system
///   ordered before it, in `Last`) is never drawn; one made after it is
///   drawn for that frame and undone in the next. So is taking `C` away:
///   it is given back, drawn. A debug build warns of the first such write
///   on each node while it has its paint. A `C` the node had before its
///   paint came, or given along with it, is the paint's to draw over, and
///   nothing is said of it.
/// - **Taking the paint away** leaves the node its paint's colours,
///   undimmed, as colours of its own from then on: under a fade, the fade
///   dims them from there, and puts them back in full.
/// - **An outline** (`Paint<Outline>`) is laid out from its paint's width
///   and offset in [`UiPhase::BeforeLayout`](crate::schedule::UiPhase::BeforeLayout),
///   so a paint written before layout is laid out in its frame, and its
///   colour is drawn in `FinalPaint`, as every colour is. On a focus
///   indicator the kit draws the outline painted or not: the ring covers
///   the paint while it shows, an indicator with neither has no outline,
///   and taking its paint away leaves it the ring, or none (see
///   [`FocusIndicator`](crate::focus::FocusIndicator)).
///
/// The components a node can be painted in are the implementors of
/// [`Paintable`]; the fade dims every other as it finds it, as it does a
/// paintable component a node has without its paint.
#[derive(Component, Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Component, Clone, Default, PartialEq, Debug)]
#[require(C)]
pub struct Paint<C: Paintable>(pub C);

/// A colour component a node can be given as a [`Paint`], whose used
/// value the kit works out from it. Implemented for each component the
/// kit derives, and for no other, so that a paint the kit would ignore
/// doesn't compile.
pub trait Paintable:
    Component<Mutability = Mutable>
    + Clone
    + Default
    + PartialEq
    + std::fmt::Debug
    + FromReflect
    + TypePath
    + GetTypeRegistration
    + Typed
    + sealed::Colours
{
}

/// The colours Bevy's UI draws a component in, kept out of reach so that
/// only the components the kit derives are paintable.
pub(crate) mod sealed {
    use bevy::{
        ecs::component::Mutable,
        prelude::*,
        text::{StrikethroughColor, TextCursorStyle, UnderlineColor},
    };

    /// `colour` with `left` of its alpha.
    pub(crate) fn dim(colour: Color, left: f32) -> Color {
        colour.with_alpha(colour.alpha() * left)
    }

    /// The colours Bevy's UI draws from a component, and nothing else of
    /// it: one description of them, which the fade dims and the kit draws
    /// a paint's into.
    pub trait Colours: Component<Mutability = Mutable> {
        /// Hands each of them to `draw`, in an order that holds while the
        /// component keeps its shape, with the colour in the same place of
        /// `paint`, if it is given and has one there.
        fn each(&mut self, paint: Option<&Self>, draw: impl FnMut(&mut Color, Option<Color>));
    }

    /// A component that is one colour.
    macro_rules! one_colour {
        ($($component:ty),+) => {$(
            impl Colours for $component {
                fn each(&mut self, paint: Option<&Self>, mut draw: impl FnMut(&mut Color, Option<Color>)) {
                    draw(&mut self.0, paint.map(|p| p.0));
                }
            }
        )+};
    }

    one_colour!(
        BackgroundColor,
        OuterColor,
        TextColor,
        TextBackgroundColor,
        StrikethroughColor,
        UnderlineColor
    );

    impl Colours for BorderColor {
        fn each(&mut self, paint: Option<&Self>, mut draw: impl FnMut(&mut Color, Option<Color>)) {
            draw(&mut self.top, paint.map(|p| p.top));
            draw(&mut self.right, paint.map(|p| p.right));
            draw(&mut self.bottom, paint.map(|p| p.bottom));
            draw(&mut self.left, paint.map(|p| p.left));
        }
    }

    impl Colours for Outline {
        fn each(&mut self, paint: Option<&Self>, mut draw: impl FnMut(&mut Color, Option<Color>)) {
            draw(&mut self.color, paint.map(|p| p.color));
        }
    }

    impl Colours for TextShadow {
        fn each(&mut self, paint: Option<&Self>, mut draw: impl FnMut(&mut Color, Option<Color>)) {
            draw(&mut self.color, paint.map(|p| p.color));
        }
    }

    impl Colours for InlineImage {
        fn each(&mut self, paint: Option<&Self>, mut draw: impl FnMut(&mut Color, Option<Color>)) {
            draw(&mut self.color, paint.map(|p| p.color));
        }
    }

    impl Colours for TextCursorStyle {
        fn each(&mut self, paint: Option<&Self>, mut draw: impl FnMut(&mut Color, Option<Color>)) {
            draw(&mut self.color, paint.map(|p| p.color));
            draw(&mut self.selection_color, paint.map(|p| p.selection_color));
            draw(
                &mut self.unfocused_selection_color,
                paint.map(|p| p.unfocused_selection_color),
            );
            if let Some(colour) = &mut self.selected_text_color {
                draw(colour, paint.and_then(|p| p.selected_text_color));
            }
        }
    }

    impl Colours for BoxShadow {
        fn each(&mut self, paint: Option<&Self>, mut draw: impl FnMut(&mut Color, Option<Color>)) {
            for (i, shadow) in self.0.iter_mut().enumerate() {
                draw(
                    &mut shadow.color,
                    paint.and_then(|p| p.0.get(i)).map(|p| p.color),
                );
            }
        }
    }

    /// Each stop of each gradient, gradient after gradient, with the stop
    /// in the same place of `paint`'s, in a gradient of the same kind.
    fn each_stop(
        gradients: &mut [Gradient],
        paint: Option<&[Gradient]>,
        mut draw: impl FnMut(&mut Color, Option<Color>),
    ) {
        for (i, gradient) in gradients.iter_mut().enumerate() {
            let painted = paint.and_then(|p| p.get(i));
            match gradient {
                Gradient::Linear(g) => {
                    let p = match painted {
                        Some(Gradient::Linear(p)) => Some(&p.stops),
                        _ => None,
                    };
                    for (j, stop) in g.stops.iter_mut().enumerate() {
                        draw(&mut stop.color, p.and_then(|p| p.get(j)).map(|p| p.color));
                    }
                }
                Gradient::Radial(g) => {
                    let p = match painted {
                        Some(Gradient::Radial(p)) => Some(&p.stops),
                        _ => None,
                    };
                    for (j, stop) in g.stops.iter_mut().enumerate() {
                        draw(&mut stop.color, p.and_then(|p| p.get(j)).map(|p| p.color));
                    }
                }
                Gradient::Conic(g) => {
                    let p = match painted {
                        Some(Gradient::Conic(p)) => Some(&p.stops),
                        _ => None,
                    };
                    for (j, stop) in g.stops.iter_mut().enumerate() {
                        draw(&mut stop.color, p.and_then(|p| p.get(j)).map(|p| p.color));
                    }
                }
            }
        }
    }

    impl Colours for BackgroundGradient {
        fn each(&mut self, paint: Option<&Self>, draw: impl FnMut(&mut Color, Option<Color>)) {
            each_stop(&mut self.0, paint.map(|p| &p.0[..]), draw);
        }
    }

    impl Colours for BorderGradient {
        fn each(&mut self, paint: Option<&Self>, draw: impl FnMut(&mut Color, Option<Color>)) {
            each_stop(&mut self.0, paint.map(|p| &p.0[..]), draw);
        }
    }
}
