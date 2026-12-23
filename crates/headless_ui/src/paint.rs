//! Colouring what is inside a widget as its look says: its text,
//! [`InkIcon`]s and [`InkMark`]s take the widget's [`ContentInk`], down to
//! nested painted widgets and [`OwnTextColor`].
//!
//! A kit puts [`ContentInk`] on its looked widgets (a required component
//! of its skin), and paints through [`ContentPainter`] as its look eases.
//! Text that comes into a widget, or leaves one, is settled as the widget
//! is now, in [`UiPhase::Looks`](crate::schedule::UiPhase::Looks), and so
//! is what a widget inked as it stops being one; a part made a widget
//! itself takes the ink of the widget around it back off as it is.
//!
//! A text in a widget is drawn in the widget's ink, which the kit gives it
//! as [`Inked`] and takes back as it leaves: the ink covers the text's
//! [`Paint<TextColor>`](Paint), if it has one, and leaves it as it is,
//! and is taken back, too, as a node stops being a text or a span. A
//! game gives text of its own inside a widget [`OwnTextColor`] and a
//! paint of its own.
//!
//! So are icons and marks: an icon is tinted in the widget's text ink,
//! given as an [`Inked<ImageTint>`](Inked), and a mark's border drawn in
//! its mark ink, given as an [`Inked<BorderColor>`](Inked), each a cover
//! over the part's own [`Paint<ImageTint>`](Paint) or
//! [`Paint<BorderColor>`](Paint), taken
//! back as the part leaves the widget, is put under [`OwnTextColor`] or
//! stops being an icon or a mark. The kit draws the tint without laying
//! the screen out, as [`ImageRedraw`](crate::redraw::ImageRedraw) does.
//!
//! A node is given a colour the kit works out how to draw, dimmed under a
//! fade, as a [`Paint`] of the colour component.

use std::marker::PhantomData;

use bevy::{
    ecs::{
        component::{
            ComponentCloneBehavior, ComponentId, Mutable, RequiredComponentsRegistrator,
            StorageType,
        },
        query::QueryFilter,
        system::SystemParam,
    },
    prelude::*,
    reflect::{GetTypeRegistration, Typed},
    text::TextCursorStyle,
};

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
/// until the look is first drawn, and a look that finds it none draws the
/// widget whole, as one never drawn (so an ink a game takes away and
/// gives back is drawn again). Painting stops at an entity that has one:
/// nested widgets paint their own content.
///
/// Given to any node inside another widget, a part of it or a box (a
/// kit's widget put on the node brings it), it takes that widget's ink
/// back off the node as it comes, and what is under it, down to nested
/// widgets and [`OwnTextColor`], takes the new widget's ink (none until
/// its look is first drawn). Taken away, what it inked, itself included,
/// takes the ink of the widget around it, or none, in
/// [`UiPhase::Looks`](crate::schedule::UiPhase::Looks).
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

/// The ink a part takes from the widget it is in, as the part's `C` is
/// drawn: a text's or span's [`TextColor`] in the widget's text ink, an
/// [`InkIcon`]'s [`ImageTint`] in it too, and an [`InkMark`]'s
/// [`BorderColor`] in its mark ink, each side alike. The part is drawn in
/// it, dimmed under a fade, over its [`Paint<C>`](Paint), which it leaves
/// as it is.
///
/// The kit gives it, by [`ContentPainter`], to each text, span, icon and
/// mark under a widget, down to nested widgets and [`OwnTextColor`], and
/// takes it back as the part leaves (moved out, or put under
/// `OwnTextColor`), is made a widget itself (given [`ContentInk`]), or
/// stops being a text or a span, an icon or a mark (losing its `Text` or
/// `TextSpan`, its `InkIcon` or its `InkMark`).
/// Taken back, it leaves a part with a paint drawn from its paint, and
/// one without the ink, undimmed, as a raw colour of its own, which the
/// game writes from then on. It is the kit's: a game reads it, and
/// doesn't write it. A copy of a part doesn't copy it: the copy is inked
/// where it lands.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[component(clone_behavior = Ignore)]
#[reflect(Component, Clone, PartialEq, Debug)]
pub struct Inked<C: Paintable>(Color, #[reflect(ignore)] PhantomData<fn() -> C>);

impl<C: Paintable> Inked<C> {
    /// The ink `colour`, as it covers a part's `C`.
    pub(crate) fn new(colour: Color) -> Self {
        Inked(colour, PhantomData)
    }

    /// The colour the part takes from its widget.
    pub fn colour(&self) -> Color {
        self.0
    }
}

/// Tints an image inside a painted widget in its text colour: a white
/// glyph drawn as an icon takes the colour its label would, as its
/// [`Inked<ImageTint>`](Inked). Taken away, the icon is drawn from its
/// paint again, or, with none, keeps the ink, undimmed, as its own.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct InkIcon;

/// Draws the border of a node inside a painted widget in its mark colour:
/// a mark made of edges, such as a chevron, lights with its widget, as
/// its [`Inked<BorderColor>`](Inked). Taken away, the mark is drawn from
/// its paint again, or, with none, keeps the ink, undimmed, as its own.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct InkMark;

/// Where the walk down from a widget stops, as [`ink_above`] stops the
/// walk up from a part.
type PaintStop = Or<(With<ContentInk>, With<OwnTextColor>)>;

/// The ink a node takes from what is above it, `ancestors` nearest first:
/// that of the nearest widget, which `widget` gives the [`ContentInk`] of,
/// unless one `kept` (given [`OwnTextColor`]) comes first; none in no
/// widget. The one rule the painter's settling and its commands both
/// find a part's widget by, as [`PaintStop`] stops the walk down.
fn ink_above(
    ancestors: impl IntoIterator<Item = Entity>,
    widget: impl Fn(Entity) -> Option<Option<Ink>>,
    kept: impl Fn(Entity) -> bool,
) -> Option<Ink> {
    for above in ancestors {
        if let Some(ink) = widget(above) {
            return ink;
        }
        if kept(above) {
            return None;
        }
    }
    None
}

/// Paints the content of widgets: gives each text and span, each
/// [`InkIcon`] and each [`InkMark`] its [`Inked`] cover, written only if
/// it changes, and given to one that has
/// none by a command (which lands before the frame's
/// [`UiPhase::FinalPaint`](crate::schedule::UiPhase::FinalPaint) draws it
/// when the painter runs in `Update` or `PostUpdate`, as the kits' looks
/// do, in [`UiPhase::Looks`](crate::schedule::UiPhase::Looks)). A cover
/// is given and taken back by command as the part is when the command
/// lands: given only to a part still in a widget that has an ink, with
/// nothing between that keeps its own, and left on one that is, in that
/// widget's ink as it is then.
#[derive(SystemParam)]
pub struct ContentPainter<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    texts: Parts<'w, 's, TextColor>,
    icons: Parts<'w, 's, ImageTint>,
    marks: Parts<'w, 's, BorderColor>,
    /// Where painting stops: nested widgets paint their own content.
    stops: Query<'w, 's, (), PaintStop>,
    stack: Local<'s, Vec<Entity>>,
    commands: Commands<'w, 's>,
}

impl ContentPainter<'_, '_> {
    /// Colours the text, [`InkIcon`]s and [`InkMark`]s under `widget` with
    /// `ink`, down to nested painted widgets and [`OwnTextColor`].
    ///
    /// `widget` is a widget, and `ink` its [`ContentInk`], written in the
    /// world before the painter's commands land (as a look does, writing
    /// it in the same system): a part given its first cover is given it
    /// by a command, in the ink of the widget it is in as the command
    /// lands, and none if that widget has none. A cover a part has is
    /// written at once.
    pub fn paint(&mut self, widget: Entity, ink: Ink) {
        self.fill(widget, Some(ink));
    }

    /// Colours what is under `widget` with `ink`, as
    /// [`ContentPainter::paint`] does, or with none, takes the ink back
    /// off it.
    fn fill(&mut self, widget: Entity, ink: Option<Ink>) {
        let mut stack = std::mem::take(&mut *self.stack);
        stack.clear();
        stack.extend(self.children.get(widget).into_iter().flatten());
        self.walk(&mut stack, ink);
        *self.stack = stack;
    }

    /// Settles `part` and what is under it, down to nested widgets and
    /// [`OwnTextColor`]: colours it with `ink`, as
    /// [`ContentPainter::paint`] would, or with none, takes the ink back
    /// off. `part` itself is settled whatever it is.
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

    /// Colours one entity with `ink`, or takes the ink back off it.
    fn colour(&mut self, entity: Entity, ink: Option<Ink>) {
        let mut commands = self.commands.entity(entity);
        let Some(ink) = ink else {
            take_back(&mut commands, &self.texts);
            take_back(&mut commands, &self.icons);
            take_back(&mut commands, &self.marks);
            return;
        };
        give(&mut commands, &mut self.texts, ink);
        give(&mut commands, &mut self.icons, ink);
        give(&mut commands, &mut self.marks, ink);
    }
}

/// The parts of a widget whose `C` its ink covers, and their ink.
type Parts<'w, 's, C> = Query<'w, 's, Option<&'static mut Inked<C>>, <C as Part>::Filter>;

/// What a widget inks the `C` of: a part of it.
trait Part: Paintable {
    /// Which nodes are such parts, as the painter queries them.
    type Filter: QueryFilter + 'static;

    /// Whether `node` is such a part, as [`Part::Filter`] says.
    fn is(node: &EntityWorldMut) -> bool;

    /// The colour of a widget's `ink` the part's `C` is drawn in.
    fn of(ink: Ink) -> Color;
}

impl Part for TextColor {
    /// Text and spans, and no other node with a `TextColor`.
    type Filter = Or<(With<Text>, With<TextSpan>)>;

    fn is(node: &EntityWorldMut) -> bool {
        node.contains::<Text>() || node.contains::<TextSpan>()
    }

    fn of(ink: Ink) -> Color {
        ink.text
    }
}

impl Part for ImageTint {
    type Filter = With<InkIcon>;

    fn is(node: &EntityWorldMut) -> bool {
        node.contains::<InkIcon>()
    }

    fn of(ink: Ink) -> Color {
        ink.text
    }
}

impl Part for BorderColor {
    type Filter = With<InkMark>;

    fn is(node: &EntityWorldMut) -> bool {
        node.contains::<InkMark>()
    }

    fn of(ink: Ink) -> Color {
        ink.mark
    }
}

/// The colour `node`, as the world is now, takes for its `C` from the
/// widget it is in: that widget's ink, if `node` is one of the parts it
/// inks, not itself a widget or kept, and under a widget that has an ink,
/// with no [`OwnTextColor`] between; otherwise none.
fn reached<C: Part>(node: &EntityWorldMut) -> Option<Color> {
    if !C::is(node) || node.contains::<ContentInk>() || node.contains::<OwnTextColor>() {
        return None;
    }
    let world = node.world();
    let parent = |entity| world.get::<ChildOf>(entity).map(ChildOf::parent);
    let ancestors = std::iter::successors(parent(node.id()), |&above| parent(above));
    ink_above(
        ancestors,
        |above| world.get::<ContentInk>(above).map(|widget| widget.0),
        |above| world.get::<OwnTextColor>(above).is_some(),
    )
    .map(C::of)
}

/// Covers `node`'s `C` as the part is when the command lands, whatever the
/// painter found: in the ink of the widget it is in then, written only if
/// it differs, or, in none, with no cover. So a command of the game's that
/// landed first, taking the part out or moving it into another widget,
/// leaves no cover, or the other widget's ink; and a look that gave the
/// part's widget its first ink after the painter took the cover back
/// leaves it, in that ink.
fn cover<C: Part>(mut node: EntityWorldMut) {
    match reached::<C>(&node) {
        Some(colour) => match node.get_mut::<Inked<C>>() {
            Some(mut inked) => {
                inked.set_if_neq(Inked::new(colour));
            }
            None => {
                node.insert(Inked::<C>::new(colour));
            }
        },
        None => {
            node.remove::<Inked<C>>();
        }
    }
}

/// Takes the ink back off the part `commands` names, if it is one of
/// `parts` and inked, by a command ([`cover`]) that lands as the part is
/// then.
fn take_back<C: Part>(commands: &mut EntityCommands, parts: &Parts<C>) {
    if let Ok(Some(_)) = parts.get(commands.id()) {
        commands.queue_silenced(cover::<C>);
    }
}

/// Gives the part `commands` names, if it is one of `parts`, its colour of
/// `ink`: written over the ink it has only if it differs, or, where it has
/// none, by a command ([`cover`]) that lands as the part is then, in the
/// ink its widget has by then.
fn give<C: Part>(commands: &mut EntityCommands, parts: &mut Parts<C>, ink: Ink) {
    match parts.get_mut(commands.id()) {
        Ok(Some(mut inked)) => {
            inked.set_if_neq(Inked::new(C::of(ink)));
        }
        Ok(None) => {
            commands.queue_silenced(cover::<C>);
        }
        Err(_) => {}
    }
}

/// Takes the ink back off a part that is no longer what the widget inks
/// its `C` as, `M` (a [`Text`] or a [`TextSpan`], an [`InkIcon`] or an
/// [`InkMark`]): the painter no longer reaches it. A node that is both a
/// text and a span, which Bevy warns of, isn't provided for.
pub(crate) fn no_longer<M: Component, C: Paintable>(remove: On<Remove<M>>, mut commands: Commands) {
    commands.entity(remove.entity).try_remove::<Inked<C>>();
}

/// Takes the ink of the widget around it back off a node made a widget,
/// given [`ContentInk`]: a widget's content is its own to paint, and so
/// what is under it, down to nested widgets and [`OwnTextColor`], takes
/// its ink as it comes (none until its look is first drawn), as text that
/// comes into it would.
pub(crate) fn made_a_widget(
    add: On<Add<ContentInk>>,
    widgets: Query<&ContentInk>,
    mut painter: ContentPainter,
) {
    let widget = add.entity;
    painter.colour(widget, None);
    painter.fill(widget, widgets.get(widget).ok().and_then(|ink| ink.0));
}

type Newcomers = Or<(
    Changed<ChildOf>,
    Added<Text>,
    Added<TextSpan>,
    Added<InkIcon>,
    Added<InkMark>,
    Added<OwnTextColor>,
)>;

/// Settles what has come into a painted widget, moved out of one, been
/// given or lost [`OwnTextColor`], or stopped being a widget itself, as
/// the widget around it is now: what is in a widget is coloured with its
/// ink (text, [`InkIcon`]s, [`InkMark`]s), and text in none, or kept, has
/// the ink taken back off. A widget that has settled on its look isn't
/// painted again until its look changes.
pub(crate) fn paint_newcomers(
    newcomers: Query<Entity, Newcomers>,
    (mut unkept, mut unmade): (
        RemovedComponents<OwnTextColor>,
        RemovedComponents<ContentInk>,
    ),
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
        let ink = if kept.contains(entity) {
            None
        } else {
            ink_above(
                parents.iter_ancestors(entity),
                |above| widgets.get(above).ok().map(|widget| widget.0),
                |above| kept.contains(above),
            )
        };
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
    // What a widget, a root too, inked is settled as it stops being one;
    // one despawned has nothing left to settle, and settles nothing.
    for entity in unmade.read() {
        settle(entity, &mut painter);
    }
}

/// What a node is drawn in, of the colour component `C`, before a fade
/// dims it: the specified value, which the game (or a kit's look) writes.
/// The kit alone writes what the paint is drawn into (its target, below),
/// the used value, worked out from the paint and the fades around the
/// node in [`UiPhase::FinalPaint`](crate::schedule::UiPhase::FinalPaint):
/// each colour of the paint, with the share of its alpha the fades leave
/// it (all of it with no fade), and everything else of it as the paint
/// has it: a shadow's offset and blur, a gradient's angle and its stops'
/// places, how many shadows or stops there are. The target is marked as
/// changed only if any of that changes. An outline's width and offset are
/// the exception: they are laid out before layout (below). Nothing is
/// kept of what the node had, so a copy, a move or a despawn leaves the
/// kit nothing to put back.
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
/// What a paint is drawn into is its target: `C` itself, but for a
/// [`TextCursor`], drawn into Bevy's `TextCursorStyle`, and a tint, drawn
/// into its image ([`ImageNode`], [`InlineImage`]). A paint requires its
/// target, so a node given a paint has it, and a clone that denies the
/// target denies the paint too, as Bevy's `deny` by default denies what
/// requires what it denies (a clone made
/// `without_required_by_components` copies the paint, which draws the
/// copy). A clone that denies the paint but copies the target copies it
/// as it was drawn, dimmed or not, as a colour of the copy's own. A tint
/// brings no image: an image is more than its tint, and an entity isn't
/// made a UI node by its paint.
///
/// - **Write the paint, not its target.** A write to the target of a
///   painted node, to a colour of it or to anything else of it the paint
///   draws, is undone: one made in the same frame before `FinalPaint` (by
///   a system ordered before it, in `Last`) is never drawn; one made
///   after it is drawn for that frame and undone in the next. So is
///   taking the target away: it is given back, drawn. A debug build warns
///   of the first such write on each node while it has its paint. A
///   target the node had before its paint came, or given along with it,
///   is the paint's to draw over, and nothing is said of it.
/// - **A tint is the image's colour alone.** The image, its crop, its
///   flip and how it is sized are the game's, written field by field as
///   it likes (or through [`ImageRedraw`](crate::redraw::ImageRedraw), which leaves layout alone);
///   only a write to the tint itself is undone and warned of. A whole
///   image inserted over a painted one writes its tint too, so is warned
///   of as such, though drawn in the paint all the same; an image taken
///   away and another put in its place, in that frame or a later one, is
///   the kit's to draw over. An image taken away is not given back: there
///   is no image to give. A tint's paint on a node with no image draws
///   nothing, and waits: an image that comes is drawn in it.
/// - **Taking the paint away** leaves the node its paint, undimmed, drawn
///   into its target as a colour of its own from then on, which no fade
///   dims: under a fade too, it is in full.
/// - **An outline** (`Paint<Outline>`) is laid out from its paint's width
///   and offset in
///   [`UiPhase::BeforeLayout`](crate::schedule::UiPhase::BeforeLayout), so
///   a paint written before layout is laid out in its frame, and its
///   colour is drawn in `FinalPaint`, as every colour is. On a focus
///   indicator the kit draws the outline painted or not: the ring covers
///   the paint while it shows, an indicator with neither has no outline,
///   and taking its paint away leaves it the ring, or none (see
///   [`FocusIndicator`](crate::focus::FocusIndicator)).
///
/// The components a node can be painted in are the implementors of
/// [`Paintable`]. A fade dims only what the kit draws: every other
/// colour, and a paintable component a node has without its paint, is
/// the game's, drawn as it is under a fade (a debug build warns of one
/// that shows, see [`FadeOut`](crate::anim::FadeOut)).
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
/// draws. Implemented for each the kit derives, and for no other, so
/// that a paint the kit would ignore doesn't compile.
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
/// [`ImageRedraw`](crate::redraw::ImageRedraw) does); the image itself, its crop, its flip and how it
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

/// What a paint is drawn into and brings, and the colours Bevy's UI draws
/// a component in, kept out of reach so that only the components the kit
/// derives are paintable: each paint's [`Paints`](sealed::Paints) is
/// written beside how the kit draws it, in `used`.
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

    /// The colours Bevy's UI draws from a component, and nothing else of
    /// it: one description of them, which the kit draws a paint's into,
    /// dimmed by the fades' share.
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
        used::tests::{BLUE, GREEN, RED, faded, glyphs},
    };
    use ui_testkit::{Alone, Warnings, alone};

    /// The ink the widgets of [`look`] paint with.
    #[derive(Resource)]
    struct Look(Ink);

    /// A widget [`look`] leaves alone: its ink is the test's to give.
    #[derive(Component)]
    struct Unlooked;

    /// A kit's look, at its plainest: as the [`Look`] changes, each widget
    /// but those [`Unlooked`] takes it as its ink and paints its content
    /// with it.
    fn look(
        look: Res<Look>,
        mut widgets: Query<(Entity, &mut ContentInk), Without<Unlooked>>,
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
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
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

    fn look_app(alone: Alone) -> (App, Warnings) {
        let mut app = ui_testkit::layout_app(400, 800, crate::HeadlessUiPlugin);
        app.add_systems(Update, look.in_set(UiPhase::Looks));
        let warnings = Warnings::listen(alone);
        (app, warnings)
    }

    /// A widget's ink is what the text under it is drawn in, as the ink
    /// changes and under a fade, dimmed once by it: a raw text and a text
    /// with a paint of its own alike. The ink covers the paint and leaves
    /// it as it is, so a paint the game writes there is kept, not drawn,
    /// whenever the ink changes. Text under `OwnTextColor` keeps what it
    /// has, a paint, dimmed, or a raw colour, which is given no paint and
    /// is the game's, which no fade dims. The kit's writes warn of
    /// nothing; the raw text under `OwnTextColor` is warned of once, as a
    /// colour no fade dims.
    ///
    /// Wrong answers: the painter writing the used `TextColor`, which the
    /// derivation undoes on a painted text and warns of (ruled out by the
    /// ink drawn, and no warning); the painter writing the game's paint
    /// over (ruled out by the paint kept, red, and the game's violet
    /// kept); only painted text inked (ruled out by the raw one);
    /// `OwnTextColor` stopping the colour but not the ink (ruled out by
    /// the raw text under it with no paint, drawn blue); the fade dimming
    /// the ink twice (ruled out by the share of the white root's alpha,
    /// exactly); and an inked raw text taken for a raw colour under the
    /// fade (ruled out by the one warning, of the text under
    /// `OwnTextColor`).
    #[test]
    fn a_widgets_ink_covers_the_text_under_it_unless_it_keeps_its_own() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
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
            let mut heard = Vec::new();
            for _ in 0..3 {
                heard.extend(warnings.in_a_frame(&mut app));
            }
            app.insert_resource(Look(ink(RED)));
            heard.extend(warnings.in_a_frame(&mut app));
            assert_raw_warned(heard, &[s.boxed_raw]);
            let left = glyphs_of_root(&app, s.root);
            let faded = |c: Color| faded(c, left);
            for text in [s.raw, s.painted] {
                assert_eq!(glyphs(&app, text), faded(RED), "dimmed once");
            }
            assert_eq!(glyphs(&app, s.boxed_painted), faded(GREEN), "its own");
            assert_eq!(glyphs(&app, s.boxed_raw), BLUE, "raw, not dimmed");
        });
    }

    /// That what was `heard` is a warning of each of `raw`, once, as a node
    /// under a fade with a colour of its own, in a debug build; nothing in
    /// a release build.
    fn assert_raw_warned(heard: Vec<String>, raw: &[Entity]) {
        #[cfg(debug_assertions)]
        {
            assert_eq!(heard.len(), raw.len(), "{heard:?}");
            for node in raw {
                let warning = format!("{node}: it is under a fade");
                let found = heard.iter().filter(|w| w.starts_with(&warning));
                assert_eq!(found.count(), 1, "{node}: {heard:?}");
            }
        }
        #[cfg(not(debug_assertions))]
        {
            let _ = raw;
            assert_eq!(heard, Vec::<String>::new());
        }
    }

    /// The share of its alpha the fades leave the white `root`.
    fn glyphs_of_root(app: &App, root: Entity) -> f32 {
        let left = app.world().get::<BackgroundColor>(root).unwrap().0.alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        left
    }

    /// A text that leaves its widget, under a fade, takes the ink back
    /// off: a raw one is left the ink, undimmed, as a colour of its own,
    /// which no fade dims, and which the game writes as it likes from then
    /// on; one with a paint of its own is drawn from that paint again. No
    /// write is warned of; the raw one is warned of once, as a colour no
    /// fade dims.
    ///
    /// Wrong answers: the ink left on the text, as a paint (ruled out by
    /// none on the raw one, and the game's write to it kept) or as what
    /// it is drawn in (ruled out by the painted one in its red); the raw
    /// one left its colour as last drawn, dimmed, for good (ruled out by
    /// the ink in full, under the fade and after).
    #[test]
    fn a_text_leaving_its_widget_takes_the_ink_back_off() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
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
            assert_raw_warned(warnings.in_a_frame(&mut app), &[s.raw]);
            let left = glyphs_of_root(&app, s.root);
            assert_eq!(paint_of(&app, s.raw), None, "no paint left");
            assert_eq!(glyphs(&app, s.raw), GOLD, "the ink, in full");
            assert_eq!(glyphs(&app, s.painted), faded(RED, left), "its own paint");
            assert_eq!(paint_of(&app, s.painted), Some(RED));
            app.world_mut().entity_mut(s.root).remove::<FadeOut>();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(glyphs(&app, s.raw), GOLD, "after");
            assert_eq!(glyphs(&app, s.painted), RED);
            app.world_mut().get_mut::<TextColor>(s.raw).unwrap().0 = VIOLET;
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(glyphs(&app, s.raw), VIOLET, "the game's to write");
        });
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
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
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
        });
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
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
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
        });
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
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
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
        });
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
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            let s = scene(&mut app);
            let plain = app
                .world_mut()
                .spawn((Node::default(), TextColor(BLUE), ChildOf(s.widget)))
                .id();
            app.insert_resource(Look(ink(GOLD)));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(glyphs(&app, s.raw), GOLD, "the text, inked");
            assert!(
                app.world().get::<Inked<TextColor>>(plain).is_none(),
                "no ink"
            );
            app.world_mut().get_mut::<TextColor>(plain).unwrap().0 = RED;
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(glyphs(&app, plain), RED, "the game's");
        });
    }

    /// A text or a span that stops being one, its `Text` or `TextSpan`
    /// taken away, takes the ink back off in that frame, as an icon or a
    /// mark that stops being one does: one with a paint is drawn from its
    /// paint, and a raw one is left the ink, undimmed, as its own
    /// `TextColor` (which Bevy leaves on it), a node that merely carries a
    /// `TextColor`, the game's to write from then on. Nothing warns.
    ///
    /// Wrong answers: the cover left on a node the painter no longer
    /// reaches, so it keeps the ink for good and a write to its colour is
    /// undone and warned of (ruled out by no `Inked` on any of the four,
    /// the painted ones in their paints, and the game's violet kept);
    /// the node left reached by the painter, following the look (ruled
    /// out by the raw ones still gold under the blue look, beside the two
    /// texts that stayed ones, their covers blue, the painted one drawn
    /// blue over its green); and the ink taken back by putting back a
    /// colour the node had before it was inked (ruled out by the raw
    /// text, white before, left gold).
    #[test]
    fn a_text_or_span_that_stops_being_one_takes_the_ink_back_off() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            let s = scene(&mut app);
            let world = app.world_mut();
            let label = world.spawn((Text::new("label"), ChildOf(s.widget))).id();
            let raw_span = world
                .spawn((TextSpan::new("raw"), TextColor(BLUE), ChildOf(label)))
                .id();
            let painted_span = world
                .spawn((
                    TextSpan::new("painted"),
                    Paint(TextColor(GREEN)),
                    ChildOf(label),
                ))
                .id();
            app.insert_resource(Look(ink(GOLD)));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            for text in [s.raw, s.painted, raw_span, painted_span, s.boxed_raw] {
                assert_eq!(glyphs(&app, text), GOLD, "inked");
            }

            let world = app.world_mut();
            for text in [s.raw, s.painted] {
                world.entity_mut(text).remove::<Text>();
            }
            for span in [raw_span, painted_span] {
                world.entity_mut(span).remove::<TextSpan>();
            }
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            for part in [s.raw, s.painted, raw_span, painted_span] {
                assert!(
                    app.world().get::<Inked<TextColor>>(part).is_none(),
                    "no ink on {part}"
                );
            }
            assert_eq!(paint_of(&app, s.raw), None, "no paint");
            assert_eq!(glyphs(&app, s.raw), GOLD, "the ink, its own");
            assert_eq!(glyphs(&app, raw_span), GOLD, "the ink, its own");
            assert_eq!(glyphs(&app, s.painted), RED, "its own paint");
            assert_eq!(glyphs(&app, painted_span), GREEN, "its own paint");

            app.insert_resource(Look(ink(BLUE)));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            for text in [s.boxed_raw, s.boxed_painted] {
                let inked = app.world().get::<Inked<TextColor>>(text);
                assert_eq!(inked.map(Inked::colour), Some(BLUE), "a text still");
            }
            assert_eq!(glyphs(&app, s.boxed_painted), BLUE, "inked, over green");
            for part in [s.raw, raw_span] {
                assert_eq!(glyphs(&app, part), GOLD, "not reached");
            }
            assert_eq!(glyphs(&app, s.painted), RED, "not reached");

            app.world_mut().get_mut::<TextColor>(s.raw).unwrap().0 = VIOLET;
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(glyphs(&app, s.raw), VIOLET, "the game's to write");
        });
    }

    /// A node in a widget that becomes a text or a span again, its `Text`
    /// or `TextSpan` given back, is inked again in that frame: in a later
    /// frame than the one it lost it in, or in the same one.
    ///
    /// Wrong answer: newcomers found only by moving, so a node given its
    /// `Text` or `TextSpan` where it already is (no `Added<Text>` or
    /// `Added<TextSpan>` among them) is left uninked for good (ruled out
    /// by each drawn in the gold ink, over the game's violet, and over
    /// the painted one's red and the span's green paints).
    #[test]
    fn a_node_that_becomes_text_again_is_inked_again() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            let s = scene(&mut app);
            let span = app
                .world_mut()
                .spawn((
                    TextSpan::new("span"),
                    Paint(TextColor(GREEN)),
                    ChildOf(s.painted),
                ))
                .id();
            app.insert_resource(Look(ink(GOLD)));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());

            // In a later frame.
            app.world_mut().entity_mut(s.raw).remove::<Text>();
            app.world_mut().entity_mut(span).remove::<TextSpan>();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            app.world_mut().get_mut::<TextColor>(s.raw).unwrap().0 = VIOLET;
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(glyphs(&app, s.raw), VIOLET, "not text, the game's");
            assert_eq!(glyphs(&app, span), GREEN, "not a span, its paint");
            app.world_mut().entity_mut(s.raw).insert(Text::new("again"));
            app.world_mut()
                .entity_mut(span)
                .insert(TextSpan::new("again"));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(glyphs(&app, s.raw), GOLD, "inked again");
            assert_eq!(glyphs(&app, span), GOLD, "inked again");

            // In the same frame.
            let world = app.world_mut();
            world.entity_mut(s.painted).remove::<Text>();
            world.entity_mut(s.painted).insert(Text::new("back"));
            world.entity_mut(span).remove::<TextSpan>();
            world.entity_mut(span).insert(TextSpan::new("back"));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(glyphs(&app, s.painted), GOLD, "inked again, not red");
            assert_eq!(glyphs(&app, span), GOLD, "inked again, not green");
        });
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
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            let s = scene(&mut app);
            app.insert_resource(Look(ink(GOLD)));
            app.update();
            let world = app.world_mut();
            let wrapper = world.spawn((Node::default(), ChildOf(s.widget))).id();
            world
                .entity_mut(s.boxed)
                .insert((ChildOf(wrapper), OwnTextColor));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert!(
                app.world().get::<Inked<TextColor>>(s.boxed_raw).is_none(),
                "no ink"
            );
            assert_eq!(glyphs(&app, s.boxed_painted), GREEN, "its own paint");
        });
    }

    /// A widget with an icon and a mark painted the game's own, and a raw
    /// icon and mark, under `root`; the look not yet drawn.
    struct Parts {
        root: Entity,
        widget: Entity,
        icon: Entity,
        raw_icon: Entity,
        mark: Entity,
        raw_mark: Entity,
    }

    fn parts(app: &mut App) -> Parts {
        let world = app.world_mut();
        let root = world
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        let widget = world
            .spawn((Node::default(), ContentInk::default(), ChildOf(root)))
            .id();
        let icon = world
            .spawn((
                ImageNode::default(),
                InkIcon,
                Paint(ImageTint(GREEN)),
                ChildOf(widget),
            ))
            .id();
        let raw_icon = world
            .spawn((ImageNode::default(), InkIcon, ChildOf(widget)))
            .id();
        let mark = world
            .spawn((
                Node::default(),
                InkMark,
                Paint(BorderColor::all(RED)),
                ChildOf(widget),
            ))
            .id();
        let raw_mark = world
            .spawn((
                Node::default(),
                InkMark,
                BorderColor::all(BLUE),
                ChildOf(widget),
            ))
            .id();
        Parts {
            root,
            widget,
            icon,
            raw_icon,
            mark,
            raw_mark,
        }
    }

    /// What `icon` is tinted.
    fn tint(app: &App, icon: Entity) -> Color {
        app.world().get::<ImageNode>(icon).unwrap().color
    }

    /// What `mark`'s border is drawn in, each side alike.
    fn border(app: &App, mark: Entity) -> Color {
        let border = *app.world().get::<BorderColor>(mark).unwrap();
        assert_eq!(border, BorderColor::all(border.top), "each side alike");
        border.top
    }

    fn part_ink() -> Ink {
        Ink {
            text: GOLD,
            mark: VIOLET,
        }
    }

    /// A widget's ink is what its icons are tinted and its marks' borders
    /// drawn in, as the ink comes and under a fade, dimmed once: raw parts
    /// and parts with a paint of their own alike. The ink covers the paint
    /// and leaves it as it is; moved out of the widget, a painted part is
    /// drawn from its paint again, and a raw one is left the ink, undimmed,
    /// as its own, which no fade dims. The kit's writes warn of nothing;
    /// each raw part moved out is warned of once, as a colour no fade
    /// dims.
    ///
    /// Wrong answers: the painter writing the used tint and border, which
    /// the derivation undoes on a painted part and warns of (ruled out by
    /// the ink drawn on the painted icon and mark, with no warning); the
    /// painter writing the game's paint over (ruled out by the paints kept,
    /// and drawn as the parts leave); a part that leaves keeping the ink
    /// (ruled out by the painted ones in their paints); and a raw part left
    /// its colour as last drawn, dimmed, for good (ruled out by the ink in
    /// full, under the fade and after).
    #[test]
    fn a_widgets_ink_covers_its_icons_and_marks_over_their_own_paints() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            let p = parts(&mut app);
            app.insert_resource(Look(part_ink()));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            for icon in [p.icon, p.raw_icon] {
                assert_eq!(tint(&app, icon), GOLD, "tinted in the ink");
            }
            for mark in [p.mark, p.raw_mark] {
                assert_eq!(border(&app, mark), VIOLET, "drawn in the ink");
            }
            let world = app.world();
            let inked = |part| world.get::<Inked<ImageTint>>(part).map(Inked::colour);
            assert_eq!(inked(p.icon), Some(GOLD), "its ink, read");
            let inked = |part| world.get::<Inked<BorderColor>>(part).map(Inked::colour);
            assert_eq!(inked(p.mark), Some(VIOLET), "its ink, read");
            assert_eq!(world.get::<Paint<ImageTint>>(p.icon).unwrap().0.0, GREEN);
            assert_eq!(
                world.get::<Paint<BorderColor>>(p.mark).unwrap().0,
                BorderColor::all(RED),
                "its paint kept"
            );

            app.world_mut()
                .entity_mut(p.root)
                .insert(FadeOut::new(1.0, AfterFade::Stay));
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(100),
            ));
            for _ in 0..3 {
                assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            }
            let left = glyphs_of_root(&app, p.root);
            for icon in [p.icon, p.raw_icon] {
                assert_eq!(tint(&app, icon), faded(GOLD, left), "dimmed once");
            }
            for mark in [p.mark, p.raw_mark] {
                assert_eq!(border(&app, mark), faded(VIOLET, left), "dimmed once");
            }

            let plain = app
                .world_mut()
                .spawn((Node::default(), ChildOf(p.root)))
                .id();
            for part in [p.icon, p.raw_icon, p.mark, p.raw_mark] {
                app.world_mut().entity_mut(part).insert(ChildOf(plain));
            }
            let heard = warnings.in_a_frame(&mut app);
            assert_raw_warned(heard, &[p.raw_icon, p.raw_mark]);
            let left = glyphs_of_root(&app, p.root);
            assert_eq!(tint(&app, p.icon), faded(GREEN, left), "its own paint");
            assert_eq!(border(&app, p.mark), faded(RED, left), "its own paint");
            assert_eq!(tint(&app, p.raw_icon), GOLD, "the ink, its own");
            assert_eq!(border(&app, p.raw_mark), VIOLET, "the ink, its own");
            app.world_mut().entity_mut(p.root).remove::<FadeOut>();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(tint(&app, p.icon), GREEN);
            assert_eq!(border(&app, p.mark), RED);
            assert_eq!(tint(&app, p.raw_icon), GOLD, "after");
            assert_eq!(border(&app, p.raw_mark), VIOLET, "after");
            let _ = p.widget;
        });
    }

    /// An icon or a mark that stops being one, its `InkIcon` or `InkMark`
    /// taken away, takes the ink back off in that frame, as one that leaves
    /// its widget does: drawn from its paint, and nothing warned of. One
    /// under `OwnTextColor` is never inked.
    ///
    /// Wrong answers: the cover left on a part the painter no longer
    /// reaches, so it keeps the ink for good (ruled out by the paints drawn
    /// in that frame); and `OwnTextColor` stopping the text but not the
    /// parts (ruled out by the kept ones in their paints from the first
    /// frame).
    #[test]
    fn a_part_that_stops_being_an_icon_or_a_mark_takes_the_ink_back_off() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            let p = parts(&mut app);
            let kept = app
                .world_mut()
                .spawn((Node::default(), OwnTextColor, ChildOf(p.widget)))
                .id();
            let kept_icon = app
                .world_mut()
                .spawn((
                    ImageNode::default(),
                    InkIcon,
                    Paint(ImageTint(BLUE)),
                    ChildOf(kept),
                ))
                .id();
            let kept_mark = app
                .world_mut()
                .spawn((
                    Node::default(),
                    InkMark,
                    Paint(BorderColor::all(GREEN)),
                    ChildOf(kept),
                ))
                .id();
            app.insert_resource(Look(part_ink()));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(tint(&app, kept_icon), BLUE, "kept");
            assert_eq!(border(&app, kept_mark), GREEN, "kept");
            assert_eq!(tint(&app, p.icon), GOLD);
            app.world_mut().entity_mut(p.icon).remove::<InkIcon>();
            app.world_mut().entity_mut(p.mark).remove::<InkMark>();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(tint(&app, p.icon), GREEN, "its own paint");
            assert_eq!(border(&app, p.mark), RED, "its own paint");
            assert!(
                app.world().get::<Inked<ImageTint>>(p.icon).is_none(),
                "no ink"
            );
            assert!(
                app.world().get::<Inked<BorderColor>>(p.mark).is_none(),
                "no ink"
            );
        });
    }

    /// A game's write to an inked icon's tint or an inked mark's border is
    /// undone in its frame, and a debug build warns of each once, saying
    /// what to write instead: `OwnTextColor`, and a paint of its own. A
    /// paint alone would be covered by the ink.
    ///
    /// Wrong answer: the advice for any painted node, to write its paint
    /// (ruled out by the warnings naming `OwnTextColor`).
    #[test]
    fn a_write_to_an_inked_parts_colour_says_to_keep_its_own() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            let p = parts(&mut app);
            app.insert_resource(Look(part_ink()));
            app.update();
            app.world_mut()
                .get_mut::<ImageNode>(p.raw_icon)
                .unwrap()
                .color = RED;
            *app.world_mut().get_mut::<BorderColor>(p.raw_mark).unwrap() = BorderColor::all(RED);
            let warned = warnings.in_a_frame(&mut app);
            assert_eq!(tint(&app, p.raw_icon), GOLD, "undone");
            assert_eq!(border(&app, p.raw_mark), VIOLET, "undone");
            #[cfg(debug_assertions)]
            {
                assert_eq!(warned.len(), 2, "{warned:?}");
                for (part, paint) in [
                    (p.raw_icon, "Paint<ImageTint>"),
                    (p.raw_mark, "Paint<BorderColor>"),
                ] {
                    let said = warned
                        .iter()
                        .find(|w| w.contains(&format!("{part}:")))
                        .unwrap_or_else(|| panic!("{part} warned of: {warned:?}"));
                    assert!(said.contains("OwnTextColor"), "{said}");
                    assert!(said.contains(paint), "{said}");
                }
            }
            #[cfg(not(debug_assertions))]
            assert_eq!(warned, Vec::<String>::new());
        });
    }

    /// A raw text, icon and mark moved out of their widget, written by the
    /// game there, and moved back in: the ink is drawn over each again, and
    /// the write out of the widget was the game's to make, so nothing is
    /// warned of.
    ///
    /// Wrong answer: the derivation keeping the tint it last drew on the
    /// icon as it leaves, so the game's tint, written where it was the
    /// game's, is taken for a write over the ink as it comes back (ruled
    /// out by no warning).
    #[test]
    fn a_raw_part_written_out_of_its_widget_and_moved_back_is_warned_of_nothing() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            let p = parts(&mut app);
            let text = app
                .world_mut()
                .spawn((Text::new("raw"), TextColor(BLUE), ChildOf(p.widget)))
                .id();
            app.insert_resource(Look(part_ink()));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            let plain = app
                .world_mut()
                .spawn((Node::default(), ChildOf(p.root)))
                .id();
            let raw = [text, p.raw_icon, p.raw_mark];
            for part in raw {
                app.world_mut().entity_mut(part).insert(ChildOf(plain));
            }
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            write_raw(&mut app, raw, RED);
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(tint(&app, p.raw_icon), RED, "the game's");
            for part in raw {
                app.world_mut().entity_mut(part).insert(ChildOf(p.widget));
            }
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(glyphs(&app, text), GOLD, "inked again");
            assert_eq!(tint(&app, p.raw_icon), GOLD, "inked again");
            assert_eq!(border(&app, p.raw_mark), VIOLET, "inked again");
        });
    }

    /// Writes `colour` raw on a text, an icon and a mark, as the game
    /// would.
    fn write_raw(app: &mut App, [text, icon, mark]: [Entity; 3], colour: Color) {
        let world = app.world_mut();
        world.get_mut::<TextColor>(text).unwrap().0 = colour;
        world.get_mut::<ImageNode>(icon).unwrap().color = colour;
        *world.get_mut::<BorderColor>(mark).unwrap() = BorderColor::all(colour);
    }

    /// A raw text, icon and mark whose write the kit warned of once while
    /// inked are warned of again once they have left the widget and come
    /// back: what the warning says to do differs as the part comes and
    /// goes, and each stay in a widget is warned of once.
    ///
    /// Wrong answer: the nodes warned of kept as the ink is taken back, so
    /// a part warned of once is never warned of again however often it
    /// comes back (ruled out by a warning for each, the second time in).
    #[test]
    fn a_raw_part_warned_of_is_warned_of_again_once_back_in_its_widget() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            let p = parts(&mut app);
            let text = app
                .world_mut()
                .spawn((Text::new("raw"), TextColor(BLUE), ChildOf(p.widget)))
                .id();
            let raw = [text, p.raw_icon, p.raw_mark];
            app.insert_resource(Look(part_ink()));
            app.update();
            let plain = app
                .world_mut()
                .spawn((Node::default(), ChildOf(p.root)))
                .id();
            let mut warned = Vec::new();
            for _ in 0..2 {
                write_raw(&mut app, raw, RED);
                warned.push(warnings.in_a_frame(&mut app));
                for part in raw {
                    app.world_mut().entity_mut(part).insert(ChildOf(plain));
                }
                app.update();
                for part in raw {
                    app.world_mut().entity_mut(part).insert(ChildOf(p.widget));
                }
                app.update();
            }
            #[cfg(debug_assertions)]
            for (stay, warned) in warned.iter().enumerate() {
                assert_eq!(warned.len(), 3, "stay {stay}: {warned:?}");
                for part in raw {
                    let named = format!("{part}:");
                    assert!(warned.iter().any(|w| w.contains(&named)), "{warned:?}");
                }
            }
            #[cfg(not(debug_assertions))]
            assert!(warned.iter().all(Vec::is_empty), "{warned:?}");
        });
    }

    /// A text, an icon and a mark in a widget that are made widgets
    /// themselves, given `ContentInk` (as a game does by putting a kit's
    /// widget on them), take the ink of the widget around them back off in
    /// that frame: each is drawn from its own paint, which the game writes
    /// as it likes, and a raw one is left the ink as its own. What is under
    /// a part made a widget is the new widget's to paint: it takes the new
    /// widget's ink as it comes, none until its look is first drawn. The
    /// widget around them inks the rest as before. Nothing warns.
    ///
    /// Wrong answers: the cover of the widget around left on a part that
    /// is a widget now, so its own look is covered and the game's writes
    /// to it are undone, with a warning to give it `OwnTextColor` (ruled
    /// out by no `Inked` on the three, their paints drawn, the mark's
    /// paint written and drawn, the raw text written and kept, and no
    /// warning); the part's own cover taken back and what is under it left
    /// in the old widget's ink (ruled out by the span under the painted
    /// text in its own violet, and the one under the raw text in the new
    /// widget's blue, over its green); and the widget around losing what
    /// it still inks (ruled out by its raw icon, mark and boxed text).
    #[test]
    fn a_part_made_a_widget_takes_the_ink_of_the_widget_around_it_back_off() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            let p = parts(&mut app);
            let s = scene(&mut app);
            let world = app.world_mut();
            let violet_span = world
                .spawn((
                    TextSpan::new("violet"),
                    Paint(TextColor(VIOLET)),
                    ChildOf(s.painted),
                ))
                .id();
            let green_span = world
                .spawn((
                    TextSpan::new("green"),
                    Paint(TextColor(GREEN)),
                    ChildOf(s.raw),
                ))
                .id();
            app.insert_resource(Look(part_ink()));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            for text in [s.painted, s.raw, violet_span, green_span] {
                assert_eq!(glyphs(&app, text), GOLD, "inked by the widget around");
            }
            assert_eq!(border(&app, p.mark), VIOLET, "inked by the widget around");

            let world = app.world_mut();
            for part in [p.mark, p.icon, s.painted] {
                world
                    .entity_mut(part)
                    .insert((ContentInk::default(), Unlooked));
            }
            let new = ContentInk(Some(ink(BLUE)));
            world.entity_mut(s.raw).insert((new, Unlooked));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            let world = app.world();
            assert!(world.get::<Inked<BorderColor>>(p.mark).is_none(), "mark");
            assert!(world.get::<Inked<ImageTint>>(p.icon).is_none(), "icon");
            for text in [s.painted, s.raw, violet_span] {
                assert!(world.get::<Inked<TextColor>>(text).is_none(), "{text}");
            }
            assert_eq!(border(&app, p.mark), RED, "its own paint");
            assert_eq!(tint(&app, p.icon), GREEN, "its own paint");
            assert_eq!(glyphs(&app, s.painted), RED, "its own paint");
            assert_eq!(glyphs(&app, s.raw), GOLD, "the ink, its own");
            assert_eq!(glyphs(&app, violet_span), VIOLET, "the new widget's: none");
            assert_eq!(glyphs(&app, green_span), BLUE, "the new widget's ink");
            assert_eq!(tint(&app, p.raw_icon), GOLD, "still the widget's");
            assert_eq!(border(&app, p.raw_mark), VIOLET, "still the widget's");
            assert_eq!(glyphs(&app, s.boxed_raw), GOLD, "still the widget's");

            let world = app.world_mut();
            world
                .entity_mut(p.mark)
                .insert(Paint(BorderColor::all(BLUE)));
            world.get_mut::<TextColor>(s.raw).unwrap().0 = VIOLET;
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(border(&app, p.mark), BLUE, "the game's paint, drawn");
            assert_eq!(glyphs(&app, s.raw), VIOLET, "the game's to write");
        });
    }

    /// A text in a widget that stops being a widget itself, its
    /// `ContentInk` taken away, takes the ink of the widget around it in
    /// that frame, and so does what is under it, down to the widgets nested
    /// in it; and from then on, as the ink changes. A widget at the root
    /// that stops being one takes the ink back off what it inked.
    ///
    /// Wrong answers: what a widget leaves never settled, so the text and
    /// its span stay as their own widget left them (ruled out by both
    /// drawn gold in that frame, the span over its green); the node alone
    /// settled, not what is under it (ruled out by the span); settled past
    /// a widget nested in it (ruled out by that widget's text in its own
    /// violet); and a root that stops being a widget left out, as a root's
    /// `OwnTextColor` is (ruled out by its text in its own red).
    #[test]
    fn a_widget_that_stops_being_one_takes_the_ink_of_the_widget_around_it() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            let s = scene(&mut app);
            let world = app.world_mut();
            let inner = world
                .spawn((
                    Text::new("inner"),
                    TextColor(Color::WHITE),
                    ContentInk::default(),
                    Unlooked,
                    ChildOf(s.widget),
                ))
                .id();
            let span = world
                .spawn((
                    TextSpan::new("span"),
                    Paint(TextColor(GREEN)),
                    ChildOf(inner),
                ))
                .id();
            let nested = world
                .spawn((
                    Node::default(),
                    ContentInk::default(),
                    Unlooked,
                    ChildOf(inner),
                ))
                .id();
            let nested_text = world
                .spawn((
                    Text::new("nested"),
                    Paint(TextColor(VIOLET)),
                    ChildOf(nested),
                ))
                .id();
            let root = world.spawn((Node::default(), ContentInk::default())).id();
            let root_text = world
                .spawn((Text::new("root"), Paint(TextColor(RED)), ChildOf(root)))
                .id();
            app.insert_resource(Look(ink(GOLD)));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(glyphs(&app, inner), Color::WHITE, "a widget, uninked");
            assert_eq!(glyphs(&app, span), GREEN, "its widget's: none yet");
            assert_eq!(glyphs(&app, root_text), GOLD, "the root's ink");

            app.world_mut().entity_mut(inner).remove::<ContentInk>();
            app.world_mut().entity_mut(root).remove::<ContentInk>();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            for text in [inner, span] {
                let inked = app.world().get::<Inked<TextColor>>(text);
                assert_eq!(inked.map(Inked::colour), Some(GOLD), "{text}");
            }
            assert_eq!(glyphs(&app, inner), GOLD, "the widget around's ink");
            assert_eq!(glyphs(&app, span), GOLD, "over its green");
            assert_eq!(glyphs(&app, nested_text), VIOLET, "its own widget's");
            assert!(app.world().get::<Inked<TextColor>>(root_text).is_none());
            assert_eq!(glyphs(&app, root_text), RED, "its own paint");

            app.insert_resource(Look(ink(BLUE)));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            for text in [inner, span, s.raw] {
                assert_eq!(glyphs(&app, text), BLUE, "the new ink");
            }
            assert_eq!(glyphs(&app, nested_text), VIOLET, "its own widget's");
            assert_eq!(glyphs(&app, root_text), RED, "its own paint");
        });
    }

    /// What [`strip`] does to the newcomers it names, as a game's system
    /// would in the frame they come.
    #[derive(Resource)]
    struct Strip {
        text: Entity,
        span: Entity,
        icon: Entity,
        mark: Entity,
        made: Entity,
        kept: Entity,
        boxed: Entity,
    }

    /// A game's system that takes the parts [`Strip`] names out of what
    /// a widget inks, by commands that land before the painter's in the
    /// frame the parts come: run before the painter, with no sync point
    /// between.
    fn strip(strip: Option<Res<Strip>>, mut commands: Commands) {
        let Some(s) = strip else { return };
        commands.entity(s.text).remove::<Text>();
        commands.entity(s.span).remove::<TextSpan>();
        commands.entity(s.icon).remove::<InkIcon>();
        commands.entity(s.mark).remove::<InkMark>();
        commands.entity(s.made).insert(ContentInk::default());
        commands.entity(s.kept).insert(OwnTextColor);
        commands.entity(s.boxed).insert(ContentInk::default());
        commands.remove_resource::<Strip>();
    }

    /// A part new in a widget that a game's command takes out of what the
    /// widget inks, landing in the frame the part comes and before the
    /// painter's command that inks it, is left uninked: a text or a span
    /// that stops being one, an icon or a mark that stops being one, a part
    /// made a widget or kept, and a text in a box made a widget. Each is
    /// drawn from its own paint. A newcomer left as it is is inked.
    ///
    /// Wrong answers: the ink inserted as the painter found the part, so
    /// its cover lands after the observers that would have taken it off
    /// and stays for good (ruled out by no `Inked` on each, each in its
    /// own paint); and the part checked, but not where it is (ruled out by
    /// the text in the box made a widget, uninked).
    #[test]
    fn a_part_taken_out_as_it_comes_into_a_widget_is_left_uninked() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            app.add_systems(Update, strip.before_ignore_deferred(paint_newcomers));
            // Every command of `Update` lands at its end, in the order of the
            // systems: `strip`'s before the painter's.
            app.edit_schedule(Update, |schedule| {
                schedule.set_build_settings(bevy::ecs::schedule::ScheduleBuildSettings {
                    auto_insert_apply_deferred: false,
                    ..default()
                });
            });
            let p = parts(&mut app);
            app.insert_resource(Look(part_ink()));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());

            let world = app.world_mut();
            let text = |world: &mut World, parent| {
                world
                    .spawn((Text::new("new"), Paint(TextColor(RED)), ChildOf(parent)))
                    .id()
            };
            let (plain, made, kept) = (
                text(world, p.widget),
                text(world, p.widget),
                text(world, p.widget),
            );
            let label = text(world, p.widget);
            let span = world
                .spawn((
                    TextSpan::new("new"),
                    Paint(TextColor(GREEN)),
                    ChildOf(label),
                ))
                .id();
            let boxed = world.spawn((Node::default(), ChildOf(p.widget))).id();
            let boxed_text = text(world, boxed);
            let icon = world
                .spawn((
                    ImageNode::default(),
                    InkIcon,
                    Paint(ImageTint(GREEN)),
                    ChildOf(p.widget),
                ))
                .id();
            let mark = world
                .spawn((
                    Node::default(),
                    InkMark,
                    Paint(BorderColor::all(BLUE)),
                    ChildOf(p.widget),
                ))
                .id();
            let control = text(world, p.widget);
            app.insert_resource(Strip {
                text: plain,
                span,
                icon,
                mark,
                made,
                kept,
                boxed,
            });
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            let world = app.world();
            for text in [plain, span, made, kept, boxed_text] {
                assert!(world.get::<Inked<TextColor>>(text).is_none(), "{text}");
            }
            assert!(world.get::<Inked<ImageTint>>(icon).is_none(), "the icon");
            assert!(world.get::<Inked<BorderColor>>(mark).is_none(), "the mark");
            for text in [plain, made, kept, boxed_text] {
                assert_eq!(glyphs(&app, text), RED, "its own paint");
            }
            assert_eq!(glyphs(&app, span), GREEN, "its own paint");
            assert_eq!(tint(&app, icon), GREEN, "its own paint");
            assert_eq!(border(&app, mark), BLUE, "its own paint");
            assert_eq!(glyphs(&app, label), GOLD, "a text still, inked");
            assert_eq!(glyphs(&app, control), GOLD, "inked");
        });
    }

    /// The first look [`first_look`] gives a widget the [`look`] leaves
    /// alone.
    #[derive(Resource)]
    struct FirstLook(Entity, Ink);

    /// A look that gives a widget its first ink after the kit has settled
    /// the newcomers, in the same frame, with no sync point between.
    fn first_look(
        look: Option<Res<FirstLook>>,
        mut widgets: Query<&mut ContentInk>,
        mut painter: ContentPainter,
        mut commands: Commands,
    ) {
        let Some(look) = look else { return };
        widgets.get_mut(look.0).unwrap().0 = Some(look.1);
        painter.paint(look.0, look.1);
        commands.remove_resource::<FirstLook>();
    }

    /// A text moved from one widget into another that has no ink yet keeps
    /// a cover, in the new widget's ink, if the new widget's look is first
    /// drawn in that frame after the kit settled the text, as a kit's look
    /// may be: the cover the kit took back as it found the widget is left,
    /// written in the new ink. A text moved out of every widget in that
    /// frame takes the ink back off.
    ///
    /// Wrong answer: the ink taken back as the kit found the widget, by a
    /// command that lands after the look wrote the new ink, so the text is
    /// left uninked in a widget that inks it (ruled out by both texts
    /// covered blue, the painted one drawn blue over its red; and the
    /// taking back not made a no-op, by the boxed text, moved out, in its
    /// own green).
    #[test]
    fn a_text_moved_into_a_widget_as_its_look_is_first_drawn_is_inked() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            app.add_systems(Update, first_look.after_ignore_deferred(paint_newcomers));
            let s = scene(&mut app);
            let world = app.world_mut();
            let new = world
                .spawn((
                    Node::default(),
                    ContentInk::default(),
                    Unlooked,
                    ChildOf(s.root),
                ))
                .id();
            let plain = world.spawn((Node::default(), ChildOf(s.root))).id();
            app.insert_resource(Look(ink(GOLD)));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());

            let world = app.world_mut();
            for text in [s.raw, s.painted] {
                world.entity_mut(text).insert(ChildOf(new));
            }
            world.entity_mut(s.boxed).insert(ChildOf(plain));
            app.insert_resource(FirstLook(new, ink(BLUE)));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            for text in [s.raw, s.painted] {
                let inked = app.world().get::<Inked<TextColor>>(text);
                assert_eq!(inked.map(Inked::colour), Some(BLUE), "{text}");
            }
            assert_eq!(glyphs(&app, s.painted), BLUE, "over its red");
            assert_eq!(glyphs(&app, s.boxed_painted), GREEN, "its own paint");
        });
    }

    /// Where [`move_into`] moves the parts it names: into `to`.
    #[derive(Resource)]
    struct MoveInto {
        parts: Vec<Entity>,
        to: Entity,
    }

    /// A game's system that moves the parts [`MoveInto`] names into another
    /// widget, by commands that land before the painter's in that frame:
    /// run before the painter, with no sync point between.
    fn move_into(moves: Option<Res<MoveInto>>, mut commands: Commands) {
        let Some(moves) = moves else { return };
        for &part in &moves.parts {
            commands.entity(part).insert(ChildOf(moves.to));
        }
        commands.remove_resource::<MoveInto>();
    }

    /// A part a game's command moves into another widget that has an ink,
    /// landing before the painter's command that gives or takes back its
    /// cover, is drawn in that widget's ink in that frame: a text new in
    /// the first widget, a mark new in it, and a text the kit found moved
    /// out of every widget, each in the ink of the widget it is in when the
    /// cover lands, text and mark each its own.
    ///
    /// Wrong answers: the cover inserted in the ink of the widget the
    /// painter found the part in, or left in the ink it had, until the
    /// next frame settles it (ruled out by each drawn in the second
    /// widget's ink in that frame); and the text's ink given to the mark
    /// (ruled out by the mark in the mark ink).
    #[test]
    fn a_part_moved_into_another_widget_as_its_cover_lands_takes_that_widgets_ink() {
        alone(|alone| {
            let (mut app, warnings) = look_app(alone);
            app.add_systems(Update, move_into.before_ignore_deferred(paint_newcomers));
            // Every command of `Update` lands at its end, in the order of the
            // systems: `move_into`'s before the painter's.
            app.edit_schedule(Update, |schedule| {
                schedule.set_build_settings(bevy::ecs::schedule::ScheduleBuildSettings {
                    auto_insert_apply_deferred: false,
                    ..default()
                });
            });
            let s = scene(&mut app);
            let world = app.world_mut();
            let other_ink = Ink {
                text: VIOLET,
                mark: BLUE,
            };
            let other = world
                .spawn((
                    Node::default(),
                    ContentInk(Some(other_ink)),
                    Unlooked,
                    ChildOf(s.root),
                ))
                .id();
            let plain = world.spawn((Node::default(), ChildOf(s.root))).id();
            app.insert_resource(Look(part_ink()));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(glyphs(&app, s.painted), GOLD, "inked by its widget");

            let world = app.world_mut();
            let text = world
                .spawn((Text::new("new"), Paint(TextColor(RED)), ChildOf(s.widget)))
                .id();
            let mark = world
                .spawn((
                    Node::default(),
                    InkMark,
                    Paint(BorderColor::all(RED)),
                    ChildOf(s.widget),
                ))
                .id();
            world.entity_mut(s.painted).insert(ChildOf(plain));
            app.insert_resource(MoveInto {
                parts: vec![text, mark, s.painted],
                to: other,
            });
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            for text in [text, s.painted] {
                let inked = app.world().get::<Inked<TextColor>>(text);
                assert_eq!(inked.map(Inked::colour), Some(VIOLET), "{text}");
                assert_eq!(glyphs(&app, text), VIOLET, "the second widget's ink");
            }
            let inked = app.world().get::<Inked<BorderColor>>(mark);
            assert_eq!(inked.map(Inked::colour), Some(BLUE), "the mark ink");
            assert_eq!(border(&app, mark), BLUE, "the second widget's mark ink");
        });
    }
}
