//! Colouring what is inside a widget as its look says: its text,
//! [`InkIcon`]s and [`InkMark`]s take the widget's [`ContentInk`], down to
//! nested painted widgets and [`OwnTextColor`].
//!
//! A kit puts [`ContentInk`] on its looked widgets (a required component
//! of its skin), and paints through [`ContentPainter`] as its look eases.
//! Text that comes into a widget, or leaves one, is settled as the widget
//! is now, in [`UiPhase::Looks`](crate::schedule::UiPhase::Looks).
//!
//! A text in a widget is drawn in the widget's ink, which the kit gives it
//! as [`Inked`] and takes back as it leaves: the ink covers the text's
//! [`Paint<TextColor>`](Paint), if it has one, and leaves it as it is. A
//! game gives text of its own inside a widget [`OwnTextColor`] and a
//! paint of its own.
//!
//! An icon takes its colour through [`ImageRedraw`], which draws it again
//! without laying the screen out, and a mark its `BorderColor`, both as
//! Bevy's components.
//!
//! A node is given a colour the kit works out how to draw, dimmed under a
//! fade, as a [`Paint`] of the colour component.

use bevy::{
    ecs::{
        component::{
            ComponentCloneBehavior, ComponentId, Mutable, RequiredComponentsRegistrator,
            StorageType,
        },
        system::SystemParam,
    },
    prelude::*,
    reflect::{GetTypeRegistration, Typed},
    text::TextCursorStyle,
};

use crate::redraw::ImageRedraw;

/// The colours a widget paints what is inside it with.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, PartialEq)]
pub struct Ink {
    /// Text ([`Inked`]) and [`InkIcon`]s.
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

/// Keeps the ink of the widget around it off this entity and everything
/// under it: text there is drawn in its own
/// [`Paint<TextColor>`](Paint), the game's to write, or keeps its raw
/// colour, and is given no [`Inked`]; an [`InkIcon`] keeps its tint, and
/// an [`InkMark`] its border.
///
/// Given to an entity whose text is inked, it takes the ink back off in
/// [`UiPhase::Looks`](crate::schedule::UiPhase::Looks), and taken away it
/// gives the ink back, as text leaving a widget or coming into it does.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct OwnTextColor;

/// The text colour a text takes from the widget it is in: the text is
/// drawn in it, dimmed under a fade, over its
/// [`Paint<TextColor>`](Paint), which it leaves as it is.
///
/// The kit gives it, by [`ContentPainter`], to each text and span under a
/// widget, down to nested widgets and [`OwnTextColor`], and takes it back
/// as the text leaves (moved out, or put under `OwnTextColor`). Taken back,
/// it leaves a text with a paint drawn from its paint, and one without
/// the ink, undimmed, as a raw colour of its own, which the game writes
/// from then on. It is the kit's: a game reads it, and doesn't write it.
/// A copy of a text doesn't copy it: the copy is inked where it lands.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[component(clone_behavior = Ignore)]
#[reflect(Component, Clone, PartialEq, Debug)]
pub struct Inked(pub(crate) Color);

impl Inked {
    /// The colour the text takes from its widget.
    pub fn colour(&self) -> Color {
        self.0
    }
}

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

/// What takes a widget's ink: text and spans, and no other node with a
/// `TextColor`.
type TextOrSpan = Or<(With<Text>, With<TextSpan>)>;

/// Paints the content of widgets: gives each text and span its
/// [`Inked`], written only if it changes, and given to a text that has
/// none by a command (which lands before the frame's
/// [`UiPhase::FinalPaint`](crate::schedule::UiPhase::FinalPaint) draws it
/// when the painter runs in `Update` or `PostUpdate`, as the kits' looks
/// do, in [`UiPhase::Looks`](crate::schedule::UiPhase::Looks)); an icon's
/// tint and a mark's border, as Bevy's components.
#[derive(SystemParam)]
pub struct ContentPainter<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    texts: Query<'w, 's, Option<&'static mut Inked>, TextOrSpan>,
    icons: Query<'w, 's, ImageRedraw, With<InkIcon>>,
    marks: Query<'w, 's, &'static mut BorderColor, (With<InkMark>, Without<ContentInk>)>,
    /// Where painting stops: nested widgets paint their own content.
    stops: Query<'w, 's, (), PaintStop>,
    stack: Local<'s, Vec<Entity>>,
    commands: Commands<'w, 's>,
}

impl ContentPainter<'_, '_> {
    /// Colours the text, [`InkIcon`]s and [`InkMark`]s under `widget` with
    /// `ink`, down to nested painted widgets and [`OwnTextColor`].
    pub fn paint(&mut self, widget: Entity, ink: Ink) {
        let mut stack = std::mem::take(&mut *self.stack);
        stack.clear();
        stack.extend(self.children.get(widget).into_iter().flatten());
        self.walk(&mut stack, Some(ink));
        *self.stack = stack;
    }

    /// Settles `part` and what is under it, down to nested widgets and
    /// [`OwnTextColor`]: colours it with `ink`, as
    /// [`ContentPainter::paint`] would, or with none, takes the ink back
    /// off its text. `part` itself is settled whatever it is.
    fn settle(&mut self, part: Entity, ink: Option<Ink>) {
        let mut stack = std::mem::take(&mut *self.stack);
        stack.clear();
        self.colour(part, ink);
        stack.extend(self.children.get(part).into_iter().flatten());
        self.walk(&mut stack, ink);
        *self.stack = stack;
    }

    fn walk(&mut self, stack: &mut Vec<Entity>, ink: Option<Ink>) {
        while let Some(entity) = stack.pop() {
            if self.stops.contains(entity) {
                continue;
            }
            self.colour(entity, ink);
            stack.extend(self.children.get(entity).into_iter().flatten());
        }
    }

    /// Colours one entity with `ink`, or takes the ink back off its text.
    fn colour(&mut self, entity: Entity, ink: Option<Ink>) {
        let Some(ink) = ink else {
            if let Ok(Some(_)) = self.texts.get(entity) {
                self.commands.entity(entity).try_remove::<Inked>();
            }
            return;
        };
        if let Ok(inked) = self.texts.get_mut(entity) {
            give(&mut self.commands, entity, inked, Inked(ink.text));
        }
        if let Ok(mut icon) = self.icons.get_mut(entity) {
            icon.tint(ink.text);
        }
        if let Ok(mut mark) = self.marks.get_mut(entity) {
            *mark = BorderColor::all(ink.mark);
        }
    }
}

/// Gives `entity` a component the kit works out for it, `value`: written
/// over `now` only if it differs, or inserted by a command where it has
/// none.
fn give<T: Component<Mutability = Mutable> + PartialEq>(
    commands: &mut Commands,
    entity: Entity,
    now: Option<Mut<T>>,
    value: T,
) {
    match now {
        Some(mut now) => {
            now.set_if_neq(value);
        }
        None => {
            commands.entity(entity).try_insert(value);
        }
    }
}

type Newcomers = Or<(
    Changed<ChildOf>,
    Added<Text>,
    Added<TextSpan>,
    Added<InkIcon>,
    Added<InkMark>,
    Added<OwnTextColor>,
)>;

/// Settles what has come into a painted widget, moved out of one, or been
/// given or lost [`OwnTextColor`], as the widget around it is now: what is
/// in a widget is coloured with its ink (text, [`InkIcon`]s, [`InkMark`]s),
/// and text in none, or kept, has the ink taken back off. A widget that
/// has settled on its look isn't painted again until its look changes.
pub(crate) fn paint_newcomers(
    newcomers: Query<Entity, Newcomers>,
    mut unkept: RemovedComponents<OwnTextColor>,
    parents: Query<&ChildOf>,
    widgets: Query<&ContentInk>,
    kept: Query<(), With<OwnTextColor>>,
    mut painter: ContentPainter,
) {
    let settle = |entity: Entity, painter: &mut ContentPainter| {
        if widgets.contains(entity) {
            // A widget's content is its own to paint.
            return;
        }
        // The ink of the nearest widget above, unless a stop comes first.
        let mut ink = None;
        if !kept.contains(entity) {
            for above in parents.iter_ancestors(entity) {
                if let Ok(widget) = widgets.get(above) {
                    ink = widget.0;
                    break;
                }
                if kept.contains(above) {
                    break;
                }
            }
        }
        painter.settle(entity, ink);
    };
    for entity in &newcomers {
        // What came or moved with its parent is settled with it, as the
        // parent's walk reaches it: not in a widget, which leaves its
        // content to its own paint, and not if it stops the walk.
        let parent = parents.get(entity).map(ChildOf::parent);
        let reached = |parent| {
            newcomers.contains(parent)
                && !widgets.contains(parent)
                && !painter.stops.contains(entity)
        };
        if parent.is_ok_and(reached) {
            continue;
        }
        settle(entity, &mut painter);
    }
    // Nothing is inked under a root, or what is gone.
    for entity in unkept.read() {
        if parents.contains(entity) {
            settle(entity, &mut painter);
        }
    }
}

/// Leaves a text whose [`Inked`] is taken back, and that has no paint,
/// the ink, undimmed, as a raw colour of its own: under a fade, the fade
/// dims it from there, and puts it back in full. One with a paint is
/// drawn from it again, or, if the paint goes in the same removal, left
/// the paint's colour.
pub(crate) fn uninked(
    remove: On<Remove<Inked>>,
    mut texts: Query<(&Inked, &mut TextColor), Without<Paint<TextColor>>>,
) {
    let Ok((inked, mut colour)) = texts.get_mut(remove.entity) else {
        return;
    };
    colour.set_if_neq(TextColor(inked.0));
}

/// What a node is drawn in, of the colour component `C`, before a fade
/// dims it: the specified value, which the game (or a kit's look) writes.
/// The kit alone writes the node's `C`, the used value, worked out from
/// the paint and the fades around the node in
/// [`UiPhase::FinalPaint`](crate::schedule::UiPhase::FinalPaint): each
/// colour of the paint, with the share of its alpha the fades leave it
/// (all of it with no fade), and everything else of it as the paint has
/// it: a shadow's offset and blur, a gradient's angle and its stops'
/// places, how many shadows or stops there are. `C` is marked as changed
/// only if any of that changes. An outline's width and offset are the
/// exception: they are laid out before layout (below). Nothing is kept of
/// what the node had, so a copy, a move or a despawn leaves the kit
/// nothing to put back.
///
/// Paintable: `BackgroundColor`, `OuterColor`, `BorderColor`, `Outline`,
/// `BackgroundGradient`, `BorderGradient`, `BoxShadow`, `TextColor`,
/// `TextShadow`, `TextBackgroundColor`, `StrikethroughColor` and
/// `UnderlineColor`, each a paint of the component itself; an
/// [`ImageNode`]'s tint, as [`ImageTint`], the rest of the image being
/// the game's; and a [`TextCursorStyle`], as [`TextCursor`], which Bevy
/// doesn't reflect; and an [`InlineImage`]'s tint, as
/// [`InlineImageTint`].
///
/// It requires `C`, so a node given a paint has its colour component, and
/// a clone that denies `C` denies the paint too, as Bevy's `deny` by
/// default denies what requires what it denies (a clone made
/// `without_required_by_components` copies the paint, which draws the
/// copy). A clone that denies the paint but copies `C` copies the colour
/// as it was drawn, dimmed or not, as a colour of the copy's own. A tint
/// brings no image: an image is more than its tint, and an entity isn't
/// made a UI node by its paint.
///
/// - **Write the paint, not `C`.** A write to `C` on a painted node, to
///   a colour of it or to anything else of it the paint draws, is
///   undone: one made in the same frame before `FinalPaint` (by a system
///   ordered before it, in `Last`) is never drawn; one made after it is
///   drawn for that frame and undone in the next. So is taking `C` away:
///   it is given back, drawn. A debug build warns of the first such write
///   on each node while it has its paint. A `C` the node had before its
///   paint came, or given along with it, is the paint's to draw over, and
///   nothing is said of it.
/// - **A tint is the image's colour alone.** The image, its crop, its
///   flip and how it is sized are the game's, written as it likes; only a
///   write to the tint itself is undone and warned of. An image taken
///   away is not given back: there is no image to give.
/// - **Taking the paint away** leaves the node its paint, undimmed, as a
///   `C` of its own from then on: under a fade, the fade dims its colours
///   from there, and puts them back in full.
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
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Component, Clone, Default, PartialEq, Debug)]
pub struct Paint<C: Paintable>(pub C);

/// Written by hand, not derived, for what the paint brings: Bevy's derive
/// can require only a type it names, and a tint brings nothing. A paint
/// of a whole component brings it, as `#[require(C)]` would
/// (`register_required` with its default, as the derive emits).
impl<C: Paintable> Component for Paint<C> {
    const STORAGE_TYPE: StorageType = StorageType::Table;
    type Mutability = Mutable;

    fn register_required_components(_: ComponentId, required: &mut RequiredComponentsRegistrator) {
        C::bring(required);
    }

    fn clone_behavior() -> ComponentCloneBehavior {
        ComponentCloneBehavior::clone::<Self>()
    }
}

/// What a node can be painted in, as a [`Paint`]: a colour component the
/// kit derives the used value of from it, or the part of one the kit
/// draws. Implemented for each the kit derives, and for no other, so that a paint the kit would ignore
/// doesn't compile.
pub trait Paintable:
    Clone
    + Default
    + PartialEq
    + std::fmt::Debug
    + Send
    + Sync
    + 'static
    + FromReflect
    + TypePath
    + GetTypeRegistration
    + Typed
    + sealed::Paints
{
}

/// The tint of an [`ImageNode`], as a node is painted in it:
/// `Paint(ImageTint(colour))`. The kit draws it into the image's
/// `color`, dimmed under a fade, without laying the screen out (as
/// [`ImageRedraw`] does); the image itself, its crop, its flip and how it
/// is sized are the game's. A paint of it brings no image.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, Default, PartialEq, Debug)]
pub struct ImageTint(pub Color);

impl Default for ImageTint {
    /// White, as Bevy tints an image by default: the image as it is.
    fn default() -> Self {
        ImageTint(Color::WHITE)
    }
}

/// The tint of an [`InlineImage`], as a node is painted in it:
/// `Paint(InlineImageTint(colour))`. The kit draws it into the image's
/// `color`, dimmed under a fade; the image, its size and its flip are the
/// game's, which Bevy reads before layout, so a size written there is laid
/// out in its frame. A paint of it brings no image.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, Default, PartialEq, Debug)]
pub struct InlineImageTint(pub Color);

impl Default for InlineImageTint {
    /// White, as Bevy tints an inline image by default.
    fn default() -> Self {
        InlineImageTint(Color::WHITE)
    }
}

/// How an editable text's cursor and selection are drawn, as a node is
/// painted in it: Bevy's [`TextCursorStyle`] field for field, as Bevy
/// 0.20 doesn't reflect it, and a paint must be reflected.
/// The kit draws it whole into the node's `TextCursorStyle`, which a paint
/// of it brings: each colour dimmed under a fade, and the selection's
/// corners as the paint has them.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Clone, Default, PartialEq, Debug)]
pub struct TextCursor {
    /// The cursor's colour.
    pub color: Color,
    /// Behind the selected text.
    pub selection_color: Color,
    /// Behind the selected text while the text has no focus.
    pub unfocused_selection_color: Color,
    /// The selected text's own colour, if it has one.
    pub selected_text_color: Option<Color>,
    /// How round the selection's corners are, as Bevy has it.
    pub selection_radius: f32,
}

impl Default for TextCursor {
    /// Bevy's.
    fn default() -> Self {
        TextCursorStyle::default().into()
    }
}

impl From<TextCursorStyle> for TextCursor {
    fn from(style: TextCursorStyle) -> Self {
        let TextCursorStyle {
            color,
            selection_color,
            unfocused_selection_color,
            selected_text_color,
            selection_radius,
        } = style;
        TextCursor {
            color,
            selection_color,
            unfocused_selection_color,
            selected_text_color,
            selection_radius,
        }
    }
}

impl From<TextCursor> for TextCursorStyle {
    fn from(cursor: TextCursor) -> Self {
        let TextCursor {
            color,
            selection_color,
            unfocused_selection_color,
            selected_text_color,
            selection_radius,
        } = cursor;
        TextCursorStyle {
            color,
            selection_color,
            unfocused_selection_color,
            selected_text_color,
            selection_radius,
        }
    }
}

/// The colours Bevy's UI draws a component in, kept out of reach so that
/// only the components the kit derives are paintable.
pub(crate) mod sealed {
    use bevy::{
        ecs::component::{Mutable, RequiredComponentsRegistrator},
        prelude::*,
        text::{StrikethroughColor, TextCursorStyle, UnderlineColor},
    };

    /// `colour` with `left` of its alpha.
    pub(crate) fn dim(colour: Color, left: f32) -> Color {
        colour.with_alpha(colour.alpha() * left)
    }

    /// What a [`Paint`](super::Paint) of it is drawn into, and what the
    /// paint brings.
    pub trait Paints {
        /// The component of Bevy's the paint is drawn into: itself, for a
        /// paint of a whole component, or the one it is part of (an
        /// image, of its tint).
        type Target: Component<Mutability = Mutable>;

        /// Has a paint of it bring what it does: its component, with its
        /// default, for a paint of a whole component (as `#[require(C)]`
        /// would), and nothing for a part of one.
        fn bring(required: &mut RequiredComponentsRegistrator);
    }

    /// A paint of a whole component, which brings it.
    macro_rules! whole {
        ($($component:ty),+ $(,)?) => {$(
            impl Paints for $component {
                type Target = Self;

                fn bring(required: &mut RequiredComponentsRegistrator) {
                    required.register_required::<Self>(<Self as Default>::default);
                }
            }
        )+};
    }

    /// A tint brings no image: an image is more than its tint, and an
    /// entity is not made a UI node by its paint.
    impl Paints for super::ImageTint {
        type Target = ImageNode;

        fn bring(_: &mut RequiredComponentsRegistrator) {}
    }

    /// Nor does an inline image's.
    impl Paints for super::InlineImageTint {
        type Target = InlineImage;

        fn bring(_: &mut RequiredComponentsRegistrator) {}
    }

    /// A text cursor's paint brings Bevy's own style, which it mirrors.
    impl Paints for super::TextCursor {
        type Target = TextCursorStyle;

        fn bring(required: &mut RequiredComponentsRegistrator) {
            required.register_required::<TextCursorStyle>(TextCursorStyle::default);
        }
    }

    whole!(
        BackgroundColor,
        OuterColor,
        BorderColor,
        Outline,
        BackgroundGradient,
        BorderGradient,
        BoxShadow,
        TextColor,
        TextShadow,
        TextBackgroundColor,
        StrikethroughColor,
        UnderlineColor,
    );

    /// The colours Bevy's UI draws from a component, and nothing else of
    /// it: one description of them, which the fade dims and the kit draws
    /// a paint's into.
    pub trait Colours {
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

    /// Taken apart whole, so that a field Bevy adds doesn't build until
    /// it is said whether it is a colour, as the mirror's conversions are.
    impl Colours for TextCursorStyle {
        fn each(&mut self, paint: Option<&Self>, mut draw: impl FnMut(&mut Color, Option<Color>)) {
            let TextCursorStyle {
                color,
                selection_color,
                unfocused_selection_color,
                selected_text_color,
                selection_radius: _,
            } = self;
            draw(color, paint.map(|p| p.color));
            draw(selection_color, paint.map(|p| p.selection_color));
            draw(
                unfocused_selection_color,
                paint.map(|p| p.unfocused_selection_color),
            );
            if let Some(colour) = selected_text_color {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        anim::{AfterFade, FadeOut},
        schedule::UiPhase,
        used::tests::{BLUE, GREEN, RED, Warnings, faded, glyphs},
    };

    /// The ink the widgets of [`look`] paint with.
    #[derive(Resource)]
    struct Look(Ink);

    /// A kit's look, at its plainest: as the [`Look`] changes, each widget
    /// takes it as its ink and paints its content with it.
    fn look(
        look: Res<Look>,
        mut widgets: Query<(Entity, &mut ContentInk)>,
        mut painter: ContentPainter,
    ) {
        if !look.is_changed() {
            return;
        }
        for (widget, mut ink) in &mut widgets {
            ink.0 = Some(look.0);
            painter.paint(widget, look.0);
        }
    }

    fn ink(text: Color) -> Ink {
        Ink {
            text,
            mark: Color::BLACK,
        }
    }

    const GOLD: Color = Color::srgba(0.9, 0.8, 0.1, 0.7);
    const VIOLET: Color = Color::srgba(0.6, 0.2, 0.9, 0.5);

    fn paint_of(app: &App, text: Entity) -> Option<Color> {
        app.world().get::<Paint<TextColor>>(text).map(|p| p.0.0)
    }

    /// A widget with a raw text, a text with a paint of its own, and a box
    /// with a raw and a painted text in it, under `root`; the look not yet
    /// drawn.
    struct Scene {
        root: Entity,
        widget: Entity,
        raw: Entity,
        painted: Entity,
        boxed: Entity,
        boxed_raw: Entity,
        boxed_painted: Entity,
    }

    fn scene(app: &mut App) -> Scene {
        let world = app.world_mut();
        let root = world
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        let widget = world
            .spawn((Node::default(), ContentInk::default(), ChildOf(root)))
            .id();
        let raw = world
            .spawn((Text::new("raw"), TextColor(Color::WHITE), ChildOf(widget)))
            .id();
        let painted = world
            .spawn((Text::new("painted"), Paint(TextColor(RED)), ChildOf(widget)))
            .id();
        let boxed = world.spawn((Node::default(), ChildOf(widget))).id();
        let boxed_raw = world
            .spawn((Text::new("boxed raw"), TextColor(BLUE), ChildOf(boxed)))
            .id();
        let boxed_painted = world
            .spawn((Text::new("boxed"), Paint(TextColor(GREEN)), ChildOf(boxed)))
            .id();
        Scene {
            root,
            widget,
            raw,
            painted,
            boxed,
            boxed_raw,
            boxed_painted,
        }
    }

    fn look_app() -> (App, Warnings) {
        let mut app = ui_testkit::layout_app(400, 800, crate::HeadlessUiPlugin);
        app.add_systems(Update, look.in_set(UiPhase::Looks));
        let warnings = Warnings::listen(&mut app);
        (app, warnings)
    }

    /// A widget's ink is what the text under it is drawn in, as the ink
    /// changes and under a fade, dimmed once by it: a raw text and a text
    /// with a paint of its own alike. The ink covers the paint and leaves
    /// it as it is, so a paint the game writes there is kept, not drawn,
    /// whenever the ink changes. Text under `OwnTextColor` keeps what it
    /// has, a paint or a raw colour, which is given no paint. The kit's
    /// writes warn of nothing.
    ///
    /// Wrong answers: the painter writing the used `TextColor`, which the
    /// derivation undoes on a painted text and warns of (ruled out by the
    /// ink drawn, and no warning); the painter writing the game's paint
    /// over (ruled out by the paint kept, red, and the game's violet
    /// kept); only painted text inked (ruled out by the raw one);
    /// `OwnTextColor` stopping the colour but not the ink (ruled out by
    /// the raw text under it with no paint, drawn blue); and the fade
    /// dimming the ink twice (ruled out by the share of the white root's
    /// alpha, exactly).
    #[test]
    fn a_widgets_ink_covers_the_text_under_it_unless_it_keeps_its_own() {
        let (mut app, warnings) = look_app();
        let s = scene(&mut app);
        app.world_mut().entity_mut(s.boxed).insert(OwnTextColor);
        app.insert_resource(Look(ink(GOLD)));
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        for text in [s.raw, s.painted] {
            assert_eq!(glyphs(&app, text), GOLD, "drawn in the ink");
        }
        assert_eq!(paint_of(&app, s.painted), Some(RED), "its paint kept");
        assert_eq!(paint_of(&app, s.boxed_painted), Some(GREEN), "its own");
        assert_eq!(glyphs(&app, s.boxed_painted), GREEN);
        assert_eq!(paint_of(&app, s.boxed_raw), None, "no paint");
        assert_eq!(glyphs(&app, s.boxed_raw), BLUE);

        app.world_mut()
            .entity_mut(s.painted)
            .insert(Paint(TextColor(VIOLET)));
        app.insert_resource(Look(ink(BLUE)));
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        for text in [s.raw, s.painted] {
            assert_eq!(glyphs(&app, text), BLUE, "the new ink");
        }
        assert_eq!(paint_of(&app, s.painted), Some(VIOLET), "the game's");

        app.world_mut()
            .entity_mut(s.root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(100),
        ));
        for _ in 0..3 {
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        }
        app.insert_resource(Look(ink(RED)));
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        let left = glyphs_of_root(&app, s.root);
        let faded = |c: Color| faded(c, left);
        for text in [s.raw, s.painted] {
            assert_eq!(glyphs(&app, text), faded(RED), "dimmed once");
        }
        assert_eq!(glyphs(&app, s.boxed_painted), faded(GREEN), "its own");
        assert_eq!(glyphs(&app, s.boxed_raw), faded(BLUE), "raw, dimmed");
    }

    /// The share of its alpha the fades leave the white `root`.
    fn glyphs_of_root(app: &App, root: Entity) -> f32 {
        let left = app.world().get::<BackgroundColor>(root).unwrap().0.alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        left
    }

    /// A text that leaves its widget, under a fade, takes the ink back
    /// off: a raw one is left the ink, undimmed, as a colour of its own,
    /// which the fade dims once and puts back in full, and which the game
    /// writes as it likes from then on; one with a paint of its own is
    /// drawn from that paint again. Neither warns.
    ///
    /// Wrong answers: the ink left on the text, as a paint (ruled out by
    /// none on the raw one, and the game's write to it kept) or as what
    /// it is drawn in (ruled out by the painted one in its red); the raw
    /// one left its colour as last drawn, dimmed, which the fade dims
    /// again and puts back dimmed (ruled out by the ink exactly the
    /// root's share, and in full after).
    #[test]
    fn a_text_leaving_its_widget_takes_the_ink_back_off() {
        let (mut app, warnings) = look_app();
        let s = scene(&mut app);
        let plain = app
            .world_mut()
            .spawn((Node::default(), ChildOf(s.root)))
            .id();
        app.insert_resource(Look(ink(GOLD)));
        app.update();
        app.world_mut()
            .entity_mut(s.root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(100),
        ));
        ui_testkit::frames(&mut app, 3);
        for text in [s.raw, s.painted] {
            app.world_mut().entity_mut(text).insert(ChildOf(plain));
        }
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        let left = glyphs_of_root(&app, s.root);
        let faded = |c: Color| faded(c, left);
        assert_eq!(paint_of(&app, s.raw), None, "no paint left");
        assert_eq!(glyphs(&app, s.raw), faded(GOLD), "the ink, dimmed once");
        assert_eq!(glyphs(&app, s.painted), faded(RED), "its own paint");
        assert_eq!(paint_of(&app, s.painted), Some(RED));
        app.world_mut().entity_mut(s.root).remove::<FadeOut>();
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        assert_eq!(glyphs(&app, s.raw), GOLD, "back in full");
        assert_eq!(glyphs(&app, s.painted), RED);
        app.world_mut().get_mut::<TextColor>(s.raw).unwrap().0 = VIOLET;
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        assert_eq!(glyphs(&app, s.raw), VIOLET, "the game's to write");
    }

    /// `OwnTextColor` given to a box in a widget takes the ink off the
    /// text under it in that frame, and taken away gives it back in that
    /// frame, with no change of look: a raw text is left the ink as its
    /// own colour, and inked again; a painted one is drawn from its paint,
    /// then in the ink again. Nothing warns.
    ///
    /// Wrong answers: text under a box marked late keeping the ink until
    /// the look changes (ruled out by the painted text in its green in
    /// that frame); text under a box unmarked kept as it was until then
    /// (ruled out by both in the ink again in that frame, the raw one
    /// written blue first, the painted one green).
    #[test]
    fn own_text_colour_given_or_taken_away_settles_the_text_under_it() {
        let (mut app, warnings) = look_app();
        let s = scene(&mut app);
        app.insert_resource(Look(ink(GOLD)));
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        for text in [s.boxed_raw, s.boxed_painted] {
            assert_eq!(glyphs(&app, text), GOLD, "inked");
        }
        app.world_mut().entity_mut(s.boxed).insert(OwnTextColor);
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        assert_eq!(paint_of(&app, s.boxed_raw), None, "no paint");
        assert_eq!(glyphs(&app, s.boxed_raw), GOLD, "the ink, its own");
        assert_eq!(glyphs(&app, s.boxed_painted), GREEN, "its own paint");
        assert_eq!(paint_of(&app, s.boxed_painted), Some(GREEN));
        app.world_mut().get_mut::<TextColor>(s.boxed_raw).unwrap().0 = BLUE;
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        assert_eq!(glyphs(&app, s.boxed_raw), BLUE, "the game's to write");

        app.world_mut().entity_mut(s.boxed).remove::<OwnTextColor>();
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        for text in [s.boxed_raw, s.boxed_painted] {
            assert_eq!(glyphs(&app, text), GOLD, "inked again");
        }
        assert_eq!(paint_of(&app, s.boxed_painted), Some(GREEN), "kept");
        let _ = s.widget;
    }

    /// A game's write to the `TextColor` of a text a widget inks is undone
    /// in its frame, and a debug build warns of it once, saying what to
    /// write instead: `OwnTextColor`, and a paint of its own. A paint
    /// alone would be covered by the ink.
    ///
    /// Wrong answer: the advice for any painted node, to write its
    /// `Paint<TextColor>` (ruled out by the warning naming
    /// `OwnTextColor`).
    #[test]
    fn a_write_to_an_inked_texts_colour_says_to_keep_its_own() {
        let (mut app, warnings) = look_app();
        let s = scene(&mut app);
        app.insert_resource(Look(ink(GOLD)));
        app.update();
        app.world_mut().get_mut::<TextColor>(s.raw).unwrap().0 = VIOLET;
        let warned = warnings.in_a_frame(&mut app);
        assert_eq!(glyphs(&app, s.raw), GOLD, "undone");
        #[cfg(debug_assertions)]
        {
            assert_eq!(warned.len(), 1, "{warned:?}");
            assert!(warned[0].contains(&format!("{}", s.raw)), "{warned:?}");
            assert!(warned[0].contains("OwnTextColor"), "{warned:?}");
            assert!(warned[0].contains("Paint<TextColor>"), "{warned:?}");
        }
        #[cfg(not(debug_assertions))]
        assert_eq!(warned, Vec::<String>::new());
    }

    /// A text spawned into a settled widget in the frame the widget moves
    /// is inked in that frame, and so is the text of a box moved with it.
    ///
    /// Wrong answer: what came with a parent that came too left to the
    /// parent's settling, a widget's included, which leaves its content to
    /// its own paint, so the text is left raw until the look changes
    /// (ruled out by the new text inked, beside the moved box's).
    #[test]
    fn a_text_spawned_into_a_widget_as_it_moves_is_inked() {
        let (mut app, warnings) = look_app();
        let s = scene(&mut app);
        let elsewhere = app.world_mut().spawn(Node::default()).id();
        app.insert_resource(Look(ink(GOLD)));
        app.update();
        let world = app.world_mut();
        world.entity_mut(s.widget).insert(ChildOf(elsewhere));
        let new = world
            .spawn((Text::new("new"), TextColor(Color::WHITE), ChildOf(s.widget)))
            .id();
        let boxed = world.spawn((Node::default(), ChildOf(elsewhere))).id();
        let inner = world
            .spawn((Text::new("inner"), TextColor(Color::WHITE), ChildOf(boxed)))
            .id();
        world.entity_mut(boxed).insert(ChildOf(s.widget));
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        for text in [new, inner, s.raw] {
            assert_eq!(glyphs(&app, text), GOLD, "inked");
        }
    }

    /// Only text and spans are inked: a node under a widget that has a
    /// `TextColor` and is neither, such as one Bevy's `Propagate` colours
    /// from, keeps it, the game's (or Bevy's) to write, beside a text that
    /// takes the ink.
    ///
    /// Wrong answer: every node with a `TextColor` inked, so taken over
    /// by the kit, and a write to it undone (ruled out by the plain node
    /// keeping its blue, and then the game's red, with no ink on it).
    #[test]
    fn only_text_and_spans_take_the_ink() {
        let (mut app, warnings) = look_app();
        let s = scene(&mut app);
        let plain = app
            .world_mut()
            .spawn((Node::default(), TextColor(BLUE), ChildOf(s.widget)))
            .id();
        app.insert_resource(Look(ink(GOLD)));
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        assert_eq!(glyphs(&app, s.raw), GOLD, "the text, inked");
        assert!(app.world().get::<Inked>(plain).is_none(), "no ink");
        app.world_mut().get_mut::<TextColor>(plain).unwrap().0 = RED;
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        assert_eq!(glyphs(&app, plain), RED, "the game's");
    }

    /// A box given `OwnTextColor` as it moves, with what it moved into,
    /// takes the ink off the text under it in that frame.
    ///
    /// Wrong answer: what moved with a parent that moved too left to the
    /// parent's settling, which stops at the box, so its text keeps the
    /// ink (ruled out by the painted text in its own green, the raw one
    /// with the ink as its own).
    #[test]
    fn a_box_kept_as_it_moves_takes_the_ink_off_its_text() {
        let (mut app, warnings) = look_app();
        let s = scene(&mut app);
        app.insert_resource(Look(ink(GOLD)));
        app.update();
        let world = app.world_mut();
        let wrapper = world.spawn((Node::default(), ChildOf(s.widget))).id();
        world
            .entity_mut(s.boxed)
            .insert((ChildOf(wrapper), OwnTextColor));
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        assert!(app.world().get::<Inked>(s.boxed_raw).is_none(), "no ink");
        assert_eq!(glyphs(&app, s.boxed_painted), GREEN, "its own paint");
    }
}
