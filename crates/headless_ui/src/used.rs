//! The used layer: the colour components Bevy draws a node in, and its
//! outline, worked out from its [`Paint`], the focus ring and the fades
//! around it, by the kit and no one else (the ADR *The kit owns the used
//! layer*).
//!
//! The kit owns a node's `C` where the node has a [`Paint`] of it, and
//! the [`Outline`] of a focus indicator ([`FocusIndicator`],
//! [`FocusWithinIndicator`]), painted or not: [`Owner`] says which. Each
//! colour of the used `C` is the paint's, or the ring's on an indicator
//! whose ring shows, with the share of its alpha the fades around the
//! node leave it (all of it with no fade), worked out once a frame for
//! every derivation to read ([`Faded::left`]); every other field is the
//! paint's, or the ring's. An indicator with neither has no outline. Nothing the node had is read,
//! so there is nothing to put back. A paint of a tint ([`ImageTint`],
//! [`InlineImageTint`]) is drawn into its image's tint and nothing else
//! of it: the rest of the image is the game's. A colour component a node
//! has without its paint is the game's, drawn as it is, under a fade too:
//! a debug build warns of each node under a fade with one that shows
//! ([`warn_of_raw_colours`]).
//!
//! One owner per field:
//!
//! - [`derive_outlines`], in [`UiPhase::BeforeLayout`], owns an
//!   outline's presence, width and offset, which layout reads: after
//!   every system ordered before layout, so a paint or a ring given then
//!   is laid out in its frame.
//! - [`derive_colours`], one system per paintable component, in
//!   [`UiPhase::FinalPaint`], owns every colour, the outline's included:
//!   after everything that spawns, moves or colours nodes in `Update` and
//!   `PostUpdate`, since Bevy reads colours only to draw them. It goes
//!   over the nodes it draws that are under a fade, every frame; those whose paint, `C` or cover changed or came (a
//!   widget's ink, which covers each text, icon and mark in it apart,
//!   each with an [`Inked`] of its own); those no
//!   longer covered; and every covered node as what covers them all
//!   changes (the focus ring). A node no fade covers any more is still marked
//!   as faded as it goes, before the fade lets go of it, so it is drawn
//!   undimmed in that frame. The colour systems write no component in
//!   common, so they run side by side ([`Derive`]).

use std::marker::PhantomData;

use bevy::{
    ecs::{
        bundle::Bundle,
        change_detection::Tick,
        component::{Components, RequiredComponentsRegistrator},
        entity::{EntityHashMap, EntityHashSet},
        query::{IterQueryData, QueryData, QueryFilter, QueryItem, ReadOnlyQueryData},
        system::SystemChangeTick,
    },
    prelude::*,
    text::{StrikethroughColor, TextCursorStyle, TextLayoutInfo, UnderlineColor},
    ui::widget::ImageNodeSize,
};

use crate::anim::Faded;
use crate::focus::{FocusIndicator, FocusRing, FocusWithinIndicator, Ringed};
use crate::paint::{
    ImageTint, Inked, InlineImageTint, Paint, Paintable, TextCursor,
    sealed::{Colours, Paints, dim},
};
use crate::redraw::{ImageRedraw, ImageRedrawItem};
use crate::schedule::UiPhase;

/// The components the kit derives, each paintable and drawn from its
/// paint: a component is made paintable here, by naming it, which
/// registers its derivation with it. Each is named on two counts.
///
/// - How it is drawn: as `itself`, into a component that is the paint's
///   own type (`drawn_as_itself!`); or its `own` way, marking what else
///   Bevy draws it by, or into another component or a part of one, which
///   it says in its own [`Paints`] and [`UsedValue`].
/// - What covers its paint: nothing, for a `bare` one, drawn from its
///   paint alone; or something the kit shows, for a `covered` one, which
///   says what in its own [`Derived`]. An outline is covered, by the
///   ring, and `laid_out` as well, so has tests of its own: every other
///   component runs the tests that hold for each ([`tests::Fixture`]).
macro_rules! derived {
    (
        itself: {
            bare: $($bare:ty),+;
            covered: $($covered:ty),+;
            laid_out: $laid_out:ty;
        }
        own: {
            bare: $($own_bare:ty),+;
            covered: $($own_covered:ty),+;
        }
    ) => {
        $(
            impl Paintable for $bare {}
            uncovered!($bare);
            drawn_as_itself!($bare);
        )+
        $(
            impl Paintable for $covered {}
            drawn_as_itself!($covered);
        )+
        impl Paintable for $laid_out {}
        drawn_as_itself!($laid_out);
        $(
            impl Paintable for $own_bare {}
            uncovered!($own_bare);
        )+
        $(
            impl Paintable for $own_covered {}
        )+

        /// Hands each component but the outline to `visit`, for the tests
        /// that hold for every paintable component: one named here
        /// without a [`tests::Fixture`] doesn't compile.
        #[cfg(test)]
        fn each_drawn(visit: &mut impl tests::VisitFixture) {
            $(visit.visit::<$bare>();)+
            $(visit.visit::<$covered>();)+
            $(visit.visit::<$own_bare>();)+
            $(visit.visit::<$own_covered>();)+
        }

        fn derive_each(app: &mut App) {
            $(paintable::<$bare>(app);)+
            $(paintable::<$covered>(app);)+
            paintable::<$laid_out>(app);
            $(paintable::<$own_bare>(app);)+
            $(paintable::<$own_covered>(app);)+
        }
    };
}

/// A paintable component nothing covers, and that no marks make the kit
/// draw: drawn from its paint alone.
macro_rules! uncovered {
    ($paint:ty) => {
        impl Derived for $paint {
            type Covered = Uncovered;
            type Cover = Bare;
            type Marks = ();
            type Marked = ();

            const COVERED: Option<&'static str> = None;
            const REST: Rest = Rest::Drawn;
            const LEAVES_ITS_COVER: bool = false;

            fn cover(_: &Bare, covered: &Uncovered) -> Self {
                match *covered {}
            }

            fn marked(_: &QueryItem<'_, '_, ()>) -> impl Iterator<Item = Tick> {
                std::iter::empty()
            }
        }
    };
}

/// A paint drawn into a component of its own type, which it brings, as
/// `#[require(C)]` would: whole, or its colours alone where
/// [`Derived::REST`] says the rest is laid out; marked as changed if
/// anything of it changes, and given back, drawn, if taken away: Bevy
/// draws it again by that mark alone.
macro_rules! drawn_as_itself {
    ($paint:ty) => {
        impl Paints for $paint {
            type Target = Self;

            fn bring(required: &mut RequiredComponentsRegistrator) {
                required.register_required::<Self>(<Self as Default>::default);
            }
        }

        impl UsedValue for $paint {
            type Used = &'static mut Self;
            type Written = Changed<Self>;

            fn found(used: &Mut<'_, Self>) -> Found {
                Found::Changed(used.last_changed())
            }

            fn draw(used: &mut Mut<'_, Self>, source: &Self, left: f32) -> bool {
                let whole = <Self as Derived>::REST == Rest::Drawn;
                let changed = draw_into(used.bypass_change_detection(), source, left, whole);
                if changed {
                    used.set_changed();
                }
                changed
            }

            fn given(source: &Self, left: f32) -> Option<Self> {
                let mut used = source.clone();
                used.each(None, |colour, _| *colour = dim(*colour, left));
                Some(used)
            }

            fn shows(target: &Self) -> bool {
                any_shows(target)
            }
        }
    };
}

derived!(
    itself: {
        bare: BackgroundColor, OuterColor, BackgroundGradient, BorderGradient, BoxShadow,
            TextShadow, StrikethroughColor, UnderlineColor;
        covered: TextColor, BorderColor;
        laid_out: Outline;
    }
    own: {
        bare: TextBackgroundColor, TextCursor, InlineImageTint;
        covered: ImageTint;
    }
);

/// How a paint is drawn into its node: the used value, as the derivation
/// reads it, writes it and marks it for Bevy to draw again, which differs
/// where Bevy draws a component again by a mark on another (a text's
/// background, by its layout), or where the paint is part of a component
/// whose other parts are the game's (an image's tint, written past the
/// image's change detection).
pub(crate) trait UsedValue: Paintable {
    /// What the derivation writes a node's used value through.
    type Used: IterQueryData + 'static;
    /// The nodes whose used value someone else may have written since the
    /// derivation last ran: those whose component it is drawn into, or
    /// what Bevy draws it again by, changed.
    type Written: QueryFilter + 'static;

    /// What a write by someone else to the used value would show: when it
    /// was last marked as changed, or, of a part whose component the game
    /// writes too, the part as it is ([`Found`]).
    fn found(used: &QueryItem<'_, '_, Self::Used>) -> Found;

    /// Draws `source` into `used`, each colour with `left` of its alpha,
    /// and marks it for Bevy to draw again, if anything changed: whether
    /// it did.
    fn draw(used: &mut QueryItem<'_, '_, Self::Used>, source: &Self, left: f32) -> bool;

    /// What to give back a node the kit draws on that lost its
    /// [`Target`](crate::paint::sealed::Paints::Target), drawn from
    /// `source` with `left` of its alpha: none for a part of one, whose
    /// other parts were the game's.
    fn given(source: &Self, left: f32) -> Option<Self::Target>;

    /// Whether `target`, a node's own, shows a colour the paint would be
    /// drawn in: one that isn't clear, which a fade would dim. For the
    /// warning of a raw colour under a fade ([`warn_of_raw_colours`]).
    fn shows(target: &Self::Target) -> bool;
}

/// Whether any colour of `target` shows: is not clear
/// ([`UsedValue::shows`]).
fn any_shows<T: Colours + Clone>(target: &T) -> bool {
    let mut shows = false;
    target
        .clone()
        .each(None, |colour, _| shows |= colour.alpha() > 0.0);
    shows
}

/// A text's background is drawn whole, as a component of one colour, and
/// marked on the text's laid-out glyphs as well as on itself: Bevy 0.20
/// draws a text again for a change to its `TextLayoutInfo` or its
/// `TextColor`, but for one to its `TextBackgroundColor` only on a span
/// (`extract_uinode_changes` in bevy_ui_render), so a text whose glyphs
/// don't change would keep its background as it was. Not the
/// `TextColor`, the game's or the kit's to draw: no UI system of Bevy 0.20
/// reads the layout's change but the extraction (a game's
/// `Changed<TextLayoutInfo>` sees the mark), and no write check judges it.
/// Look at this again when Bevy is upgraded.
impl Paints for TextBackgroundColor {
    type Target = Self;

    fn bring(required: &mut RequiredComponentsRegistrator) {
        required.register_required::<Self>(<Self as Default>::default);
    }
}

impl UsedValue for TextBackgroundColor {
    type Used = (
        &'static mut TextBackgroundColor,
        Option<&'static mut TextLayoutInfo>,
    );
    // Bevy writes the layout as it lays the text out.
    type Written = Changed<TextBackgroundColor>;

    fn found((background, _): &QueryItem<'_, '_, Self::Used>) -> Found {
        Found::Changed(background.last_changed())
    }

    fn draw(
        (background, layout): &mut QueryItem<'_, '_, Self::Used>,
        source: &Self,
        left: f32,
    ) -> bool {
        let changed = draw_into(background.bypass_change_detection(), source, left, true);
        if changed {
            background.set_changed();
            if let Some(layout) = layout {
                layout.set_changed();
            }
        }
        changed
    }

    fn given(source: &Self, left: f32) -> Option<Self> {
        Some(TextBackgroundColor(dim(source.0, left)))
    }

    fn shows(target: &Self) -> bool {
        target.0.alpha() > 0.0
    }
}

/// A text cursor's paint is drawn whole into Bevy's `TextCursorStyle`,
/// which it mirrors and brings, and marked there, which Bevy draws it
/// again by.
impl Paints for TextCursor {
    type Target = TextCursorStyle;

    fn bring(required: &mut RequiredComponentsRegistrator) {
        required.register_required::<TextCursorStyle>(TextCursorStyle::default);
    }
}

impl UsedValue for TextCursor {
    type Used = &'static mut TextCursorStyle;
    type Written = Changed<TextCursorStyle>;

    fn found(style: &Mut<'_, TextCursorStyle>) -> Found {
        Found::Changed(style.last_changed())
    }

    fn draw(style: &mut Mut<'_, TextCursorStyle>, source: &Self, left: f32) -> bool {
        let source = TextCursorStyle::from(*source);
        let changed = draw_into(style.bypass_change_detection(), &source, left, true);
        if changed {
            style.set_changed();
        }
        changed
    }

    fn given(source: &Self, left: f32) -> Option<TextCursorStyle> {
        let mut style = TextCursorStyle::from(*source);
        style.each(None, |colour, _| *colour = dim(*colour, left));
        Some(style)
    }

    fn shows(style: &TextCursorStyle) -> bool {
        any_shows(style)
    }
}

/// An image's tint is drawn through [`ImageRedraw`], past the image's
/// change detection, which would have Bevy measure and lay it out again,
/// and marked on its `ImageNodeSize`, which Bevy draws it again by. The
/// rest of the image is the game's, so a write to it is told from one to
/// the tint by the tint ([`Found::Tint`]), and an image taken away is not
/// given back.
///
/// It brings no image: an image is more than its tint, and an entity is
/// not made a UI node by its paint.
impl Paints for ImageTint {
    type Target = ImageNode;

    fn bring(_: &mut RequiredComponentsRegistrator) {}
}

impl UsedValue for ImageTint {
    type Used = ImageRedraw;
    // A tint written through `ImageRedraw` marks the size alone.
    type Written = Or<(Changed<ImageNode>, Changed<ImageNodeSize>)>;

    fn found(image: &ImageRedrawItem) -> Found {
        Found::Tint(image.color)
    }

    fn draw(image: &mut ImageRedrawItem, source: &Self, left: f32) -> bool {
        let to = dim(source.0, left);
        if image.color == to {
            return false;
        }
        image.tint(to);
        true
    }

    fn given(_: &Self, _: f32) -> Option<ImageNode> {
        None
    }

    fn shows(image: &ImageNode) -> bool {
        image.color.alpha() > 0.0
    }
}

/// An inline image's tint is drawn into its colour, and marked on it,
/// which Bevy draws an inline image again by: the mark has Bevy measure it
/// again before the next layout, which finds the size it had. Its image,
/// size and flip are the game's, which Bevy reads before layout
/// (`update_inline_image_boxes`, in `UiSystems::Content`), so the paint is
/// the tint alone: drawn in `FinalPaint`, a size of the paint's would be
/// laid out a frame late. A write to it is told by the tint, as an
/// image's is ([`Found::Tint`]), and one taken away is not given back.
/// Nor does it bring one.
impl Paints for InlineImageTint {
    type Target = InlineImage;

    fn bring(_: &mut RequiredComponentsRegistrator) {}
}

impl UsedValue for InlineImageTint {
    type Used = &'static mut InlineImage;
    type Written = Changed<InlineImage>;

    fn found(image: &Mut<'_, InlineImage>) -> Found {
        Found::Tint(image.color)
    }

    fn draw(image: &mut Mut<'_, InlineImage>, source: &Self, left: f32) -> bool {
        let to = dim(source.0, left);
        if image.color == to {
            return false;
        }
        image.color = to;
        true
    }

    fn given(_: &Self, _: f32) -> Option<InlineImage> {
        None
    }

    fn shows(image: &InlineImage) -> bool {
        image.color.alpha() > 0.0
    }
}

/// What a write by someone else to a node's used value would show, for
/// [`Drawn::written`].
#[derive(Clone, Copy, Debug)]
pub(crate) enum Found {
    /// The tick the component was last marked as changed at, which is a
    /// write to the paint's if it is someone else's: the paint is all of
    /// it.
    Changed(Tick),
    /// The colour of a part of a component that the game writes the rest
    /// of (an image's tint), which is someone else's if it is not what the
    /// kit last drew: the component's tick says only that some of it was
    /// written, by the game or by Bevy as its texture loads.
    Tint(Color),
}

/// How the kit draws a paintable component, and on which nodes: from the
/// node's paint, unless something the kit shows covers it (the focus
/// ring, of an outline), on a node that has the paint, is covered, or has
/// one of the component's marks (an outline's indicator markers).
pub(crate) trait Derived: UsedValue {
    /// On a node drawn in what covers its paint ([`Derived::cover`]),
    /// painted or not.
    type Covered: Component;
    /// What covers the paint: every covered node is drawn again as it
    /// changes.
    type Cover: Resource + Default;
    /// What else makes the kit draw `Self` on a node, painted or not.
    type Marks: Bundle;
    /// Those of [`Derived::Marks`] a node has, read for when each came.
    type Marked: ReadOnlyQueryData + 'static;

    /// What a game writes instead of `Self` on a covered node, if not its
    /// paint: what a debug build says of a write to it there.
    const COVERED: Option<&'static str>;
    /// Who draws what of `Self` is not a colour.
    const REST: Rest;
    /// Whether a node no longer covered, with no paint, is left what
    /// covered it, undimmed, as a colour of its own (a widget's ink, which
    /// the game writes from then on), or left to the derivation (the
    /// ring, on an indicator the kit still draws).
    const LEAVES_ITS_COVER: bool;

    /// What covers the paint of a node, `covered`.
    fn cover(cover: &Self::Cover, covered: &Self::Covered) -> Self;

    /// When each of its marks a node has came.
    fn marked(marked: &QueryItem<'_, '_, Self::Marked>) -> impl Iterator<Item = Tick>;
}

/// Who draws what of a paintable component is not a colour: its shape
/// (a shadow's offset, a stop's place, how many there are), or what
/// layout reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Rest {
    /// [`derive_colours`], with the colours, as the paint has it: the
    /// component is drawn whole. Every component's but the outline's, as
    /// one that is colours alone is drawn whole all the same.
    Drawn,
    /// [`derive_outlines`], before layout, which reads it (an outline's
    /// width and offset): the colours are drawn into the component in
    /// place, the rest left as it is.
    LaidOut,
}

/// On no node: it can't be made, so nothing covers a paint of a bare
/// component.
#[derive(Component)]
pub(crate) enum Uncovered {}

/// What covers a bare component's paint, which covers no node.
#[derive(Resource, Default)]
pub(crate) struct Bare;

/// An outline is the ring while it shows, over its paint or none, and
/// the kit draws it on every indicator, painted or not.
impl Derived for Outline {
    type Covered = Ringed;
    type Cover = FocusRing;
    type Marks = (FocusIndicator, FocusWithinIndicator);
    type Marked = (
        Option<Ref<'static, FocusIndicator>>,
        Option<Ref<'static, FocusWithinIndicator>>,
    );

    // The paint shows again as the ring goes.
    const COVERED: Option<&'static str> = None;
    // Its width and offset are laid out before layout.
    const REST: Rest = Rest::LaidOut;
    const LEAVES_ITS_COVER: bool = false;

    fn cover(ring: &FocusRing, _: &Ringed) -> Self {
        ring.outline()
    }

    fn marked((indicator, within): &QueryItem<'_, '_, Self::Marked>) -> impl Iterator<Item = Tick> {
        let indicator = indicator.as_ref().map(|i| i.added());
        let within = within.as_ref().map(|w| w.added());
        [indicator, within].into_iter().flatten()
    }
}

/// A text is the ink of the widget it is in while it has one
/// ([`Inked<TextColor>`](Inked)), over its paint or none: the ink is the widget's for as long
/// as the text is in it, so a paint the game writes there would not show.
impl Derived for TextColor {
    type Covered = Inked<TextColor>;
    type Cover = Bare;
    type Marks = ();
    type Marked = ();

    const COVERED: Option<&'static str> = Some(
        "it takes the ink of the widget it is in: give it OwnTextColor, \
         and a Paint<TextColor> of its own",
    );
    const REST: Rest = Rest::Drawn;
    const LEAVES_ITS_COVER: bool = true;

    fn cover(_: &Bare, inked: &Inked<TextColor>) -> Self {
        TextColor(inked.colour())
    }

    fn marked(_: &QueryItem<'_, '_, ()>) -> impl Iterator<Item = Tick> {
        std::iter::empty()
    }
}

/// A mark ([`InkMark`](crate::paint::InkMark)) is drawn in the mark ink
/// of the widget it is in while it has one ([`Inked<BorderColor>`](Inked)), each side
/// alike, over its paint or none, as a text is in its text ink.
impl Derived for BorderColor {
    type Covered = Inked<BorderColor>;
    type Cover = Bare;
    type Marks = ();
    type Marked = ();

    const COVERED: Option<&'static str> = Some(
        "it is an InkMark, which takes the ink of the widget it is in: give it \
         OwnTextColor, or take its InkMark away, and a Paint<BorderColor> of its own",
    );
    const REST: Rest = Rest::Drawn;
    const LEAVES_ITS_COVER: bool = true;

    fn cover(_: &Bare, inked: &Inked<BorderColor>) -> Self {
        BorderColor::all(inked.colour())
    }

    fn marked(_: &QueryItem<'_, '_, ()>) -> impl Iterator<Item = Tick> {
        std::iter::empty()
    }
}

/// An icon ([`InkIcon`](crate::paint::InkIcon)) is tinted in the text ink
/// of the widget it is in while it has one ([`Inked<ImageTint>`](Inked)), over its paint
/// or none, as a text is drawn in it.
impl Derived for ImageTint {
    type Covered = Inked<ImageTint>;
    type Cover = Bare;
    type Marks = ();
    type Marked = ();

    const COVERED: Option<&'static str> = Some(
        "it is an InkIcon, which takes the ink of the widget it is in: give it \
         OwnTextColor, or take its InkIcon away, and a Paint<ImageTint> of its own",
    );
    const REST: Rest = Rest::Drawn;
    const LEAVES_ITS_COVER: bool = true;

    fn cover(_: &Bare, inked: &Inked<ImageTint>) -> Self {
        ImageTint(inked.colour())
    }

    fn marked(_: &QueryItem<'_, '_, ()>) -> impl Iterator<Item = Tick> {
        std::iter::empty()
    }
}

/// What makes the kit draw a node's `C`: its paint, what covers it, and
/// its marks. The one statement of which nodes the kit draws `C` on, for
/// the derivation, and for the warning of a raw colour under a fade,
/// which leaves them out.
#[derive(QueryData)]
pub(crate) struct Owner<C: Derived> {
    paint: Option<Ref<'static, Paint<C>>>,
    covered: Option<Ref<'static, C::Covered>>,
    marked: C::Marked,
}

impl<C: Derived> OwnerItem<'_, '_, C> {
    /// Whether the kit draws the node's `C`.
    pub(crate) fn owned(&self) -> bool {
        self.paint.is_some() || self.covered.is_some() || C::marked(&self.marked).next().is_some()
    }

    /// When the kit came to draw the node's `C`: as the first of what
    /// makes it so came, at `now`.
    fn came(&self, now: Tick) -> Option<Tick> {
        let paint = self.paint.as_ref().map(|p| p.added());
        let covered = self.covered.as_ref().map(|c| c.added());
        let marked = C::marked(&self.marked).map(Some);
        [paint, covered]
            .into_iter()
            .chain(marked)
            .flatten()
            .reduce(|a, b| if a.is_newer_than(b, now) { b } else { a })
    }

    /// Whether a `C` last changed at `at` came with what makes the kit
    /// draw it: required by its paint or its cover, or spawned with it.
    fn brought(&self, at: Tick) -> bool {
        self.paint.as_ref().is_some_and(|p| p.added() == at)
            || self.covered.as_ref().is_some_and(|c| c.added() == at)
    }

    /// What the node's `C` is drawn from: what covers it, put in
    /// `covering`, or its paint.
    fn source<'a>(&'a self, cover: &C::Cover, covering: &'a mut Option<C>) -> Option<&'a C> {
        match (&self.covered, &self.paint) {
            (Some(covered), _) => Some(covering.insert(C::cover(cover, covered))),
            (None, Some(paint)) => Some(&paint.0),
            (None, None) => None,
        }
    }
}

/// The derivation of every used colour and outline: the outlines in each
/// frame's [`UiPhase::BeforeLayout`], the colours in its
/// [`UiPhase::FinalPaint`]. Part of
/// [`HeadlessUiPlugin`](crate::HeadlessUiPlugin), of
/// [`AnimPlugin`](crate::anim::AnimPlugin), whose fades it dims the
/// colours by, and of [`FocusPlugin`](crate::focus::FocusPlugin),
/// whose rings it draws: added more than once, it sets up once.
pub(crate) struct UsedPlugin;

impl Plugin for UsedPlugin {
    fn build(&self, app: &mut App) {
        // While a plugin builds it isn't counted as added yet, so this
        // finds only an earlier one.
        if app.is_plugin_added::<UsedPlugin>() {
            return;
        }
        crate::schedule::add_phases(app);
        app.configure_sets(Last, Derive.in_set(UiPhase::FinalPaint))
            .add_systems(PostUpdate, derive_outlines.in_set(UiPhase::BeforeLayout));
        if WARNS {
            app.init_resource::<RawColours>()
                .configure_sets(
                    Last,
                    FindRawColours.after(Derive).in_set(UiPhase::FinalPaint),
                )
                .add_systems(
                    Last,
                    (
                        forget_the_unfaded.before(FindRawColours),
                        warn_of_raw_colours.after(FindRawColours),
                    )
                        .in_set(UiPhase::FinalPaint),
                );
        }
        derive_each(app);
    }

    fn is_unique(&self) -> bool {
        false
    }
}

/// The systems that write the used colours, in [`UiPhase::FinalPaint`],
/// after the fades' shares are worked out. The fade lets go of a node no
/// fade covers any more after them, so it is still marked as faded as they
/// go over it, and drawn in full.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Derive;

/// Makes `C` drawn from its paint: its paint reflected, what covers it
/// set up, its derivation in [`Derive`], and its colours left to a node
/// as its paint is taken away.
fn paintable<C: Derived>(app: &mut App) {
    app.register_type::<Paint<C>>()
        .init_resource::<C::Cover>()
        .init_resource::<Drawn<C>>()
        .add_observer(unpaint::<C>)
        .add_systems(Last, derive_colours::<C>.in_set(Derive));
    if WARNS {
        app.add_systems(Last, find_raw_colours::<C>.in_set(FindRawColours));
    }
    if C::LEAVES_ITS_COVER {
        app.add_observer(uncover::<C>);
    }
}

/// The kit's systems that write a `C` it owns, each of which stamps the
/// tick it drew at in [`Drawn`].
#[derive(Clone, Copy)]
enum Writer {
    /// [`derive_colours`], in [`Derive`], dimmed by the fades' share.
    Colours,
    /// [`derive_outlines`], before layout: for the outline.
    Layout,
}

/// When each of the kit's writers last drew `C`, on any node, and the
/// nodes a debug build has warned of. So a `C` changed since one of them
/// last drew, not by another, and not as the node came to be drawn by
/// the kit, was written by someone else ([`Drawn::written`]): that is what
/// the derivation warns of. Of a part of a component the game writes the
/// rest of, a debug build keeps what it last drew on each node instead.
///
/// Only the warnings need the nodes noted, so a release build notes none
/// ([`WARNS`]): its sets stay empty, and allocate nothing.
#[derive(Resource)]
struct Drawn<C> {
    /// The tick each [`Writer`] last drew at.
    stamps: [Option<Tick>; 2],
    /// The nodes warned of, each until its paint or its cover goes.
    warned: EntityHashSet,
    /// The tint last drawn on each node, of a paint that is a tint
    /// ([`Found::Tint`]), until its paint, its cover or its image goes.
    tints: EntityHashMap<Color>,
    of: PhantomData<fn() -> C>,
}

/// Whether a write by someone else to what the kit draws is warned of:
/// in a debug build. What is noted only for the warnings is noted only
/// then, so a release build undoes such a write without looking for it.
const WARNS: bool = cfg!(debug_assertions);

impl<C> Default for Drawn<C> {
    fn default() -> Self {
        Drawn {
            stamps: [None; 2],
            warned: EntityHashSet::default(),
            tints: EntityHashMap::default(),
            of: PhantomData,
        }
    }
}

impl<C: Derived> Drawn<C> {
    /// The tick `by` last drew at.
    fn stamp(&self, by: Writer) -> Option<Tick> {
        self.stamps[by as usize]
    }

    /// Notes that `by` drew at `now`.
    fn drew(&mut self, by: Writer, now: Tick) {
        self.stamps[by as usize] = Some(now);
    }

    /// Whether `entity`'s `C`, as `found`, on a node `owner` says the kit
    /// draws, was written by someone else since `by` last drew.
    ///
    /// Last changed at a tick: after that, and after the kit came to draw
    /// the node, which it has since the first of what makes it so came;
    /// not by another of the kit's writers, at its stamp; and not brought
    /// by what makes the kit draw it. What the node had before is the
    /// kit's to draw over.
    ///
    /// A tint: other than the kit last drew it there. The image's tick
    /// can't say, as the game writes the rest of the image; one the kit
    /// has drawn nothing on yet is the kit's to draw over.
    fn written(
        &self,
        by: Writer,
        found: Found,
        (entity, owner): (Entity, &OwnerItem<C>),
        now: Tick,
    ) -> bool {
        match found {
            Found::Changed(at) => {
                let since = latest(now, [self.stamp(by), owner.came(now)]);
                at.is_newer_than(since, now)
                    && !self.stamps.contains(&Some(at))
                    && !owner.brought(at)
            }
            Found::Tint(tint) => self.tints.get(&entity).is_some_and(|&last| last != tint),
        }
    }

    /// Notes what the kit drew on `entity`, as `found`, if it is a tint,
    /// in a debug build.
    fn saw(&mut self, entity: Entity, found: Found) {
        if let (true, Found::Tint(tint)) = (WARNS, found) {
            self.tints.insert(entity, tint);
        }
    }

    /// Forgets the tint last drawn on `entity`, whose image went, or which
    /// is forgotten whole ([`Drawn::forget`]): the kit draws over the tint
    /// of an image that comes, or of the node when it draws it again.
    fn unsee(&mut self, entity: Entity) {
        self.tints.remove(&entity);
    }

    /// Warns of a write by someone else to `entity`'s `C`, which the kit
    /// undoes, in a debug build: once, until its paint or its cover goes
    /// ([`Drawn::forget`]). What to
    /// write instead is its paint, unless `owner` says it is covered and
    /// the cover says otherwise ([`Derived::COVERED`]).
    fn warn(&mut self, entity: Entity, owner: &OwnerItem<C>) {
        if WARNS && self.warned.insert(entity) {
            let (name, paint) = (ShortName::of::<C::Target>(), ShortName::of::<C>());
            match C::COVERED.filter(|_| owner.covered.is_some()) {
                Some(instead) => warn!("{entity}: its {name} was written, but {instead}"),
                None => warn!(
                    "{entity}: its {name} was written, but the kit draws it \
                     from its Paint<{paint}>: write that instead"
                ),
            }
        }
    }

    /// Forgets `entity`, which may be warned of again, and what was drawn
    /// on it.
    fn forget(&mut self, entity: Entity) {
        self.warned.remove(&entity);
        self.unsee(entity);
    }
}

/// The latest of `ticks`, at `now`.
fn latest(now: Tick, ticks: impl IntoIterator<Item = Option<Tick>>) -> Tick {
    ticks
        .into_iter()
        .flatten()
        .reduce(|a, b| if b.is_newer_than(a, now) { b } else { a })
        .unwrap_or(Tick::new(0))
}

/// The nodes the kit draws `C` on that it has a colour for: painted or
/// covered.
type Drawable<C> = Or<(With<Paint<C>>, With<<C as Derived>::Covered>)>;

/// What the colour derivation reads and writes of a node: what makes the
/// kit draw it, its used value, and the fades' share of it, if it is
/// under a fade.
type Drawing<C> = (
    Entity,
    Owner<C>,
    <C as UsedValue>::Used,
    Option<&'static Faded>,
);

/// The nodes the colour derivation goes over in each frame, unasked:
/// under a fade, with their paint, `C` or cover changed or come. And
/// every node it draws, to look up those whose cover went or changed.
type Repainted<'w, 's, C> = ParamSet<
    'w,
    's,
    (
        Query<
            'static,
            'static,
            Drawing<C>,
            (
                Drawable<C>,
                Or<(
                    With<Faded>,
                    Changed<Paint<C>>,
                    <C as UsedValue>::Written,
                    Changed<<C as Derived>::Covered>,
                )>,
            ),
        >,
        Query<'static, 'static, Drawing<C>, Drawable<C>>,
    ),
>;

/// The covered nodes, to draw again as what covers them changes, and
/// those the kit draws `C` on that have none, to give it back to.
type Lookups<'w, 's, C> = (
    Query<'w, 's, Entity, With<<C as Derived>::Covered>>,
    Query<
        'w,
        's,
        (Owner<C>, Option<&'static Faded>),
        (Drawable<C>, Without<<C as Paints>::Target>),
    >,
);

/// What has gone since the colours were last drawn: paints, covers, and
/// the component drawn into.
type Undrawn<'w, 's, C> = (
    RemovedComponents<'w, 's, Paint<C>>,
    RemovedComponents<'w, 's, <C as Derived>::Covered>,
    RemovedComponents<'w, 's, <C as Paints>::Target>,
);

/// Draws every node the kit draws `C` on that is under a fade, every one
/// whose paint or `C` changed, every one covered or uncovered since, and
/// every covered one as what covers them changes: in its paint or what
/// covers it, dimmed by the fades' share of it ([`Faded::left`]): its
/// colours and the shape they are in, but not what layout reads, which [`derive_outlines`]
/// lays out; marked as changed only if any of that changes. A `C`
/// someone else wrote is written over, and one they took away is given
/// back, drawn; a debug build warns of the first such write on each node
/// while the kit draws it.
fn derive_colours<C: Derived>(
    mut nodes: Repainted<C>,
    (covered, taken_from): Lookups<C>,
    cover: Res<C::Cover>,
    (mut drawn, ticks): (ResMut<Drawn<C>>, SystemChangeTick),
    (mut unpainted, mut uncovered, mut taken): Undrawn<C>,
    (mut again, mut commands): (Local<Vec<Entity>>, Commands),
) {
    // A node is warned of again once painted again, and nothing is kept
    // of one gone.
    for entity in unpainted.read() {
        drawn.forget(entity);
    }
    // Taken away by someone else: given back as it is drawn, before it
    // is drawn. A part of another isn't: the rest of it was the game's,
    // and one that comes, in this frame or a later one, is drawn over, so
    // what was drawn on the one that went is forgotten before any draw
    // is judged.
    for entity in taken.read() {
        drawn.unsee(entity);
        let Ok((owner, faded)) = taken_from.get(entity) else {
            continue;
        };
        let mut covering = None;
        let Some(source) = owner.source(&cover, &mut covering) else {
            continue;
        };
        let left = faded.and_then(Faded::left).unwrap_or(1.0);
        let Some(used) = C::given(source, left) else {
            continue;
        };
        drawn.warn(entity, &owner);
        commands.entity(entity).try_insert(used);
    }
    let now = ticks.this_run();
    for node in &mut nodes.p0() {
        draw(node, &cover, now, &mut drawn);
    }
    // Those whose cover went or changed, which changed nothing of theirs.
    again.clear();
    // A node uncovered is forgotten, as one unpainted is: it was left the
    // cover as its own, or is drawn from its paint now, and is warned of
    // again, and drawn over, if it is covered again.
    for entity in uncovered.read() {
        drawn.forget(entity);
        again.push(entity);
    }
    if cover.is_changed() {
        again.extend(&covered);
    }
    let mut all = nodes.p1();
    for &entity in again.iter() {
        if let Ok(node) = all.get_mut(entity) {
            draw(node, &cover, now, &mut drawn);
        }
    }
    drawn.drew(Writer::Colours, now);
}

/// Draws one node's `C` for [`derive_colours`].
fn draw<C: Derived>(
    (entity, owner, mut used, faded): QueryItem<'_, '_, Drawing<C>>,
    cover: &C::Cover,
    now: Tick,
    drawn: &mut Drawn<C>,
) {
    let mut covering = None;
    let Some(source) = owner.source(cover, &mut covering) else {
        return;
    };
    let left = faded.and_then(Faded::left).unwrap_or(1.0);
    // What someone else's write would show is read before the draw,
    // which moves it, and only to warn of it.
    let found = WARNS.then(|| C::found(&used));
    let changed = C::draw(&mut used, source, left);
    if let Some(found) = found {
        if changed && drawn.written(Writer::Colours, found, (entity, &owner), now) {
            drawn.warn(entity, &owner);
        }
        drawn.saw(entity, C::found(&used));
    }
}

/// Leaves a node whose paint is taken away its paint, undimmed, as its
/// own, the game's from then on, which no fade dims: not the colours as
/// last drawn, dimmed under a fade, which the game would be left with for
/// good. A node the kit still draws `C` on once the paint has
/// gone, covered or marked (an indicator's outline), is left to the
/// derivation; one whose marks go in the same removal is not. Under a
/// fade, what is left is a raw colour there, and a debug build warns of
/// it as of one the game wrote ([`find_raw_colours`]): it no longer fades.
fn unpaint<C: Derived>(
    remove: On<Remove<Paint<C>>>,
    mut nodes: Query<(&Paint<C>, C::Used)>,
    components: &Components,
) {
    if let Some(after) = remove.trigger().new_archetype {
        let mut kit = components
            .component_id::<C::Covered>()
            .into_iter()
            .chain(C::Marks::get_component_ids(components).flatten());
        if kit.any(|id| after.contains(id)) {
            return;
        }
    }
    let Ok((paint, mut used)) = nodes.get_mut(remove.entity) else {
        return;
    };
    C::draw(&mut used, &paint.0, 1.0);
}

/// The nodes with no paint of `C`, with what covers them and their used
/// value.
type Unpainted<'w, 's, C> =
    Query<'w, 's, (&'static <C as Derived>::Covered, <C as UsedValue>::Used), Without<Paint<C>>>;

/// Leaves a node whose cover is taken back, and that has no paint, what
/// covered it, undimmed, as a colour of its own, where the cover says so
/// ([`Derived::LEAVES_ITS_COVER`]): the game's from then on, which no fade
/// dims, and a debug build warns of under a fade, as [`unpaint`]'s. One
/// with a paint is drawn from it again, or, if the paint goes in the same
/// removal, left the paint's colour.
fn uncover<C: Derived>(
    remove: On<Remove<C::Covered>>,
    mut nodes: Unpainted<C>,
    cover: Res<C::Cover>,
) {
    let Ok((covered, mut used)) = nodes.get_mut(remove.entity) else {
        return;
    };
    C::draw(&mut used, &C::cover(&cover, covered), 1.0);
}

/// The systems that find the raw colours under a fade, one for each
/// paintable component, after the colours are drawn: in a debug build.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct FindRawColours;

/// The raw colours found under a fade in a frame, each node's by name of
/// its paint, and the nodes warned of, each until it is no longer under a
/// fade: in a debug build.
#[derive(Resource, Default)]
struct RawColours {
    found: EntityHashMap<Vec<ShortName<'static>>>,
    warned: EntityHashSet,
}

/// The nodes under a fade with a `C` and no paint of it that came under
/// the fade, or whose `C` was written, since [`find_raw_colours`] last
/// ran.
type RawUnderAFade<'w, 's, C> = Query<
    'w,
    's,
    (
        Entity,
        &'static <C as Paints>::Target,
        Owner<C>,
        &'static Faded,
    ),
    (
        Without<Paint<C>>,
        Or<(Added<Faded>, <C as UsedValue>::Written)>,
    ),
>;

/// Notes each node under a fade that has a `C` of its own, raw, which the
/// kit doesn't draw and no fade dims, in a colour that shows
/// ([`UsedValue::shows`]): as the node comes under the fade, or as its
/// `C` is written there. A node warned of in this stay is passed over,
/// so a raw colour eased under a fade that stays costs nothing.
fn find_raw_colours<C: Derived>(nodes: RawUnderAFade<C>, mut raw: ResMut<RawColours>) {
    for (entity, target, owner, faded) in &nodes {
        if raw.warned.contains(&entity) {
            continue;
        }
        if faded.left().is_some() && !owner.owned() && C::shows(target) {
            raw.found
                .entry(entity)
                .or_default()
                .push(ShortName::of::<C>());
        }
    }
}

/// Forgets the warning of each node that has come out from under its
/// fades, before the raw colours are looked for, so it is warned of again
/// once it goes under one again.
fn forget_the_unfaded(mut raw: ResMut<RawColours>, mut unfaded: RemovedComponents<Faded>) {
    for entity in unfaded.read() {
        raw.warned.remove(&entity);
    }
}

/// Warns once of each node under a fade found with a raw colour that
/// shows ([`find_raw_colours`]), naming the paints to give it: the fade
/// dims only what the kit draws from a paint. A node is warned of again
/// once it has come out from under its fades and gone under one again
/// ([`forget_the_unfaded`]).
fn warn_of_raw_colours(mut raw: ResMut<RawColours>) {
    let RawColours { found, warned } = &mut *raw;
    for (entity, mut paints) in found.drain() {
        if warned.insert(entity) {
            paints.sort_by_key(|paint| paint.to_string());
            let paints = paints
                .iter()
                .map(|paint| format!("Paint<{paint}>"))
                .collect::<Vec<_>>()
                .join(", ");
            warn!(
                "{entity}: it is under a fade, but has colours of its own, \
                 which no fade dims: give it {paints} instead"
            );
        }
    }
}

/// Draws `source` into `used`, each colour with `left` of its alpha,
/// and the rest as `source` has it if `whole` ([`Rest::Drawn`]), or left
/// as it is ([`Rest::LaidOut`]). Whether anything of `used` changed.
///
/// Drawn whole, the colours are compared dimmed and in place first, and
/// left undimmed, so that `used` is then `source` unless its shape is
/// not: only then is `source` cloned into it. A clone and a comparison
/// with a dimmed copy in each frame would be simpler, but would build
/// that copy, a list of shadows or stops, for each such node under a
/// fade in every frame.
fn draw_into<C: Colours + Clone + PartialEq>(
    used: &mut C,
    source: &C,
    left: f32,
    whole: bool,
) -> bool {
    let mut changed = false;
    used.each(Some(source), |colour, painted| {
        if let Some(painted) = painted {
            let to = dim(painted, left);
            changed |= *colour != to;
            *colour = if whole { painted } else { to };
        }
    });
    if whole {
        // Each colour in its place is the source's now: any other
        // difference is of the shape, or a colour with no place in it.
        if used != source {
            used.clone_from(source);
            changed = true;
        }
        used.each(None, |colour, _| *colour = dim(*colour, left));
    }
    changed
}

/// What [`derive_outlines`] reads of a node: what makes the kit draw its
/// outline, and its outline.
#[derive(QueryData)]
#[query_data(mutable)]
struct Outlined {
    entity: Entity,
    owner: Owner<Outline>,
    outline: Option<Mut<'static, Outline>>,
}

/// The nodes whose outline, paint, ring or indicator marker came or
/// changed.
type Relaid = Or<(
    Changed<Paint<Outline>>,
    Changed<Outline>,
    Added<Ringed>,
    Added<FocusIndicator>,
    Added<FocusWithinIndicator>,
)>;

/// The nodes whose outline, paint, ring or marker came or changed, and
/// every node, to look up.
type Outlines<'w, 's> = ParamSet<
    'w,
    's,
    (
        Query<'static, 'static, Outlined, Relaid>,
        Query<'static, 'static, Outlined>,
    ),
>;

/// What has gone since the outlines were last laid out: rings, paints,
/// outlines, and, for what a debug build has warned of, indicators.
type Gone<'w, 's> = (
    RemovedComponents<'w, 's, Ringed>,
    RemovedComponents<'w, 's, Paint<Outline>>,
    RemovedComponents<'w, 's, Outline>,
    RemovedComponents<'w, 's, FocusIndicator>,
    RemovedComponents<'w, 's, FocusWithinIndicator>,
);

/// Lays out the outline of each node the kit draws one on: on an
/// indicator whose ring shows, the ring's width and offset; on any other
/// node with a [`Paint<Outline>`], the paint's; on an indicator with
/// neither, none. A new outline comes clear, for [`derive_colours`] to
/// colour. Goes over the nodes whose outline, paint, ring or indicator
/// came, changed or went, and every ring as [`FocusRing`] changes. Marks
/// an outline changed only as it lays it out anew: the colours follow
/// the ring's coming, going and restyle themselves, and judge a write
/// that changed no width or offset.
///
/// A write by someone else to an outline the kit draws is undone, and a
/// debug build warns of the first on each node, as [`derive_colours`]
/// does: a width or offset written before layout is laid out as the
/// kit's in that frame.
fn derive_outlines(
    mut nodes: Outlines,
    (ring, rings): (Res<FocusRing>, Query<Entity, With<Ringed>>),
    mut drawn: ResMut<Drawn<Outline>>,
    ticks: SystemChangeTick,
    mut gone: Gone,
    mut again: Local<Vec<(Entity, bool)>>,
    mut commands: Commands,
) {
    let lay = Lay {
        ring: &ring,
        now: ticks.this_run(),
    };
    let (unringed, unpainted, taken, unmarked, unmarked_within) = &mut gone;
    for entity in unmarked.read().chain(unmarked_within.read()) {
        drawn.forget(entity);
    }
    for node in &mut nodes.p0() {
        lay.out(node, false, &mut drawn, &mut commands);
    }
    again.clear();
    again.extend(unringed.read().map(|e| (e, true)));
    again.extend(unpainted.read().map(|e| (e, false)));
    again.extend(taken.read().map(|e| (e, false)));
    if ring.is_changed() {
        again.extend(rings.iter().map(|e| (e, false)));
    }
    let mut all = nodes.p1();
    for &(entity, unringed) in again.iter() {
        if let Ok(node) = all.get_mut(entity) {
            lay.out(node, unringed, &mut drawn, &mut commands);
        }
    }
    drawn.drew(Writer::Layout, lay.now);
}

/// What [`derive_outlines`] lays outlines out by in a frame.
struct Lay<'a> {
    /// The ring.
    ring: &'a FocusRing,
    now: Tick,
}

impl Lay<'_> {
    /// Lays out `node`'s outline: one whose ring just went, if `unringed`.
    fn out(
        &self,
        node: OutlinedItem,
        unringed: bool,
        drawn: &mut Drawn<Outline>,
        commands: &mut Commands,
    ) {
        let OutlinedItem {
            entity,
            owner,
            outline,
        } = node;
        if !owner.owned() {
            // No longer the kit's: what is left of a ring that went with
            // the indicator goes too, and any other outline is the game's.
            if unringed && outline.is_some() {
                commands.entity(entity).try_remove::<Outline>();
            }
            return;
        }
        let mut covering = None;
        let geometry = owner
            .source(self.ring, &mut covering)
            .map(|source| (source.width, source.offset));
        let written = WARNS
            && outline
                .as_ref()
                .map(|o| Found::Changed(o.last_changed()))
                .is_some_and(|found| {
                    drawn.written(Writer::Layout, found, (entity, &owner), self.now)
                });
        match (geometry, outline) {
            (Some((width, offset)), Some(mut outline)) => {
                if (outline.width, outline.offset) == (width, offset) {
                    // Its colour is the colours' to draw, and to judge.
                    return;
                }
                if written {
                    drawn.warn(entity, &owner);
                }
                // Marked at the kit's stamp, which the colours take for
                // the kit's: a write of someone else's it lays over was
                // warned of here.
                let laid = &mut *outline;
                laid.width = width;
                laid.offset = offset;
            }
            (Some((width, offset)), None) => {
                // Taken away by someone else: a paint or a ring brings one.
                drawn.warn(entity, &owner);
                let outline = Outline::new(width, offset, Color::NONE);
                commands.entity(entity).try_insert(outline);
            }
            (None, Some(_)) => {
                if written {
                    drawn.warn(entity, &owner);
                }
                commands.entity(entity).try_remove::<Outline>();
            }
            (None, None) => {}
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use bevy::{
        text::{StrikethroughColor, UnderlineColor},
        time::TimeUpdateStrategy,
        ui::{
            AngularColorStop, ColorStop, ConicGradient, Gradient, LinearGradient, RadialGradient,
            RadialGradientShape, ShadowStyle, UiPosition,
        },
    };
    use std::time::Duration;
    use ui_testkit::{Alone, Warnings, alone};

    use super::*;
    use crate::{
        anim::{AfterFade, AnimPlugin, FadeOut},
        schedule::UiPhase,
    };

    /// Colours unalike in hue and alpha, so that one dimmed by another's
    /// share, or dimmed twice, shows.
    pub(crate) const RED: Color = Color::srgba(0.9, 0.1, 0.2, 0.8);
    pub(crate) const GREEN: Color = Color::srgba(0.1, 0.7, 0.3, 0.6);
    pub(crate) const BLUE: Color = Color::srgba(0.2, 0.3, 0.9, 0.9);

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AnimPlugin)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                100,
            )));
        app
    }

    fn paint(colour: Color) -> Paint<BackgroundColor> {
        Paint(BackgroundColor(colour))
    }

    /// The colour `entity` is drawn in.
    fn drawn(app: &App, entity: Entity) -> Color {
        app.world().get::<BackgroundColor>(entity).unwrap().0
    }

    /// `colour` with `left` of its alpha.
    pub(crate) fn faded(colour: Color, left: f32) -> Color {
        colour.with_alpha(colour.alpha() * left)
    }

    /// A root painted white, whose alpha tells how far its fade has gone,
    /// and a node under it painted `colour`, drawn once.
    fn painted_under_a_root(app: &mut App, colour: Color) -> (Entity, Entity) {
        let root = app
            .world_mut()
            .spawn((Node::default(), paint(Color::WHITE)))
            .id();
        let node = app
            .world_mut()
            .spawn((Node::default(), paint(colour), ChildOf(root)))
            .id();
        app.update();
        (root, node)
    }

    /// What the game writes over every `C` (a `BackgroundColor` unless
    /// named), in `Update` and in `Last`, if any: the component in that
    /// colour, as its [`Fixture`] has it, shaped otherwise if `reshaped`.
    #[derive(Resource, Clone, Copy, Default)]
    struct Overwrite {
        update: Option<Color>,
        last: Option<Color>,
        reshaped: bool,
    }

    fn overwrite<const LAST: bool>(over: Res<Overwrite>, colours: Query<&mut BackgroundColor>) {
        overwrite_each::<BackgroundColor, LAST>(over, colours);
    }

    fn overwrite_each<C: Fixture, const LAST: bool>(
        over: Res<Overwrite>,
        mut colours: Query<&mut C::Target>,
    ) {
        if let Some(colour) = if LAST { over.last } else { over.update } {
            for mut written in &mut colours {
                let value = if over.reshaped {
                    C::reshaped(colour, 1.0).expect("a shape to write")
                } else {
                    C::of(colour, 1.0)
                };
                C::write(&mut written, value);
            }
        }
    }

    /// What is done with each component the kit draws from a paint.
    pub(crate) trait VisitFixture {
        fn visit<C: Fixture>(&mut self);
    }

    /// Runs the generic test `$test` for every component the kit draws
    /// from a paint, each a [`Fixture`]: every one `derived!` names, so
    /// none can be left out, but the outline, laid out as well as drawn,
    /// which has tests of its own.
    /// `$test` given `$alone` takes it as its argument.
    macro_rules! each_fixture {
        ($test:ident) => {{
            struct Each;
            impl VisitFixture for Each {
                fn visit<C: Fixture>(&mut self) {
                    $test::<C>();
                }
            }
            each_drawn(&mut Each);
        }};
        ($test:ident, $alone:expr) => {{
            struct Each(Alone);
            impl VisitFixture for Each {
                fn visit<C: Fixture>(&mut self) {
                    $test::<C>(self.0);
                }
            }
            each_drawn(&mut Each($alone));
        }};
    }

    /// A component the kit draws from a paint, as the tests that hold for
    /// each such component paint and read it: each of them runs for every
    /// implementor ([`each_fixture!`]).
    pub(crate) trait Fixture: Derived {
        /// What a node of it is: `Node`, or `Text`.
        type Node: Component + Default;
        /// Whether [`Fixture::Node`] requires the component the paint is
        /// drawn into, as `Node` requires a `BackgroundColor` and a
        /// `BorderColor`, and `Text` a `TextColor`.
        const REQUIRED: bool;
        /// Whether the paint is all of the component it is drawn into, so
        /// brings it and gives it back, or a part of it (a tint), so
        /// neither: each fixture says.
        const WHOLE: bool;

        /// What a node painted in it has but its paint.
        fn node() -> impl Bundle;

        /// A node with `value` as what it is drawn in, raw, and no paint.
        fn raw(value: Self) -> impl Bundle;

        /// What `entity` is drawn in, as a paint of it holds it.
        fn shown(entity: EntityRef) -> Self;

        /// Writes `value` over what a node is drawn in, `target`, as a game
        /// would.
        fn write(target: &mut Self::Target, value: Self);

        /// When `entity` was last marked for Bevy to draw it again.
        fn redrawn_at(entity: EntityRef) -> Tick;

        /// The component in colours made from `colour`, each with `left`
        /// of its alpha: unlike each other in hue and alpha, so that one
        /// drawn in another's place, or by another's alpha, shows; and
        /// what of it is not a colour unlike its default.
        fn of(colour: Color, left: f32) -> Self;

        /// As [`Fixture::of`], but shaped otherwise in what of it is not
        /// a colour (a shadow or a stop more or fewer, an offset, a place,
        /// a kind of gradient), or `None` for a component of colours
        /// alone: each fixture says, so one with a shape can't leave the
        /// tests of it out by forgetting.
        fn reshaped(colour: Color, left: f32) -> Option<Self>;
    }

    /// The `n`th colour of a component made from `colour`, with `left` of
    /// its alpha: its channels turned `n` places, and less of its alpha
    /// the further along.
    fn nth(colour: Color, n: usize, left: f32) -> Color {
        let c = colour.to_srgba();
        let [r, g, b] = match n % 3 {
            0 => [c.red, c.green, c.blue],
            1 => [c.green, c.blue, c.red],
            _ => [c.blue, c.red, c.green],
        };
        let alpha = c.alpha * (1.0 - 0.1 * n as f32);
        faded(Color::srgba(r, g, b, alpha), left)
    }

    /// How a fixture whose paint is the component it is drawn into, whole,
    /// spawns, reads, writes and marks it.
    macro_rules! shown_as_itself {
        () => {
            const WHOLE: bool = true;

            fn node() -> impl Bundle {
                <Self as Fixture>::Node::default()
            }

            fn raw(value: Self) -> impl Bundle {
                (<Self as Fixture>::Node::default(), value)
            }

            fn shown(entity: EntityRef) -> Self {
                entity.get::<Self>().unwrap().clone()
            }

            fn write(target: &mut Self, value: Self) {
                *target = value;
            }

            fn redrawn_at(entity: EntityRef) -> Tick {
                entity.get_ref::<Self>().unwrap().last_changed()
            }
        };
    }

    /// A component of one colour, on `$node`.
    macro_rules! one_colour_fixture {
        ($($component:ident on $node:ty, required: $required:expr;)+) => {$(
            impl Fixture for $component {
                type Node = $node;
                const REQUIRED: bool = $required;
                shown_as_itself!();

                fn of(colour: Color, left: f32) -> Self {
                    $component(faded(colour, left))
                }

                fn reshaped(_: Color, _: f32) -> Option<Self> {
                    None
                }
            }
        )+};
    }

    one_colour_fixture! {
        BackgroundColor on Node, required: true;
        TextColor on Text, required: true;
        OuterColor on Node, required: false;
        StrikethroughColor on Text, required: false;
        UnderlineColor on Text, required: false;
    }

    /// Marked for Bevy to draw it again on its text's layout, as Bevy
    /// draws a text's background again only for a mark on that, or on its
    /// glyphs' colour, but on a span for one on the background.
    impl Fixture for TextBackgroundColor {
        type Node = Text;
        const REQUIRED: bool = false;
        const WHOLE: bool = true;

        fn node() -> impl Bundle {
            Text::new("x")
        }

        fn raw(value: Self) -> impl Bundle {
            (Text::new("x"), value)
        }

        fn shown(entity: EntityRef) -> Self {
            *entity.get::<Self>().unwrap()
        }

        fn write(target: &mut Self, value: Self) {
            *target = value;
        }

        fn redrawn_at(entity: EntityRef) -> Tick {
            entity
                .get_ref::<bevy::text::TextLayoutInfo>()
                .unwrap()
                .last_changed()
        }

        fn of(colour: Color, left: f32) -> Self {
            TextBackgroundColor(faded(colour, left))
        }

        fn reshaped(_: Color, _: f32) -> Option<Self> {
            None
        }
    }

    /// An image of the game's, cropped and flipped, which a paint of its
    /// tint must leave so.
    fn image(tint: Color) -> ImageNode {
        ImageNode {
            color: tint,
            rect: Some(Rect::new(1.0, 2.0, 30.0, 20.0)),
            flip_x: true,
            ..default()
        }
    }

    /// A tint, drawn into an image's colour, marked on its size, and
    /// neither bringing nor giving back an image.
    impl Fixture for ImageTint {
        type Node = Node;
        const REQUIRED: bool = false;
        const WHOLE: bool = false;

        fn node() -> impl Bundle {
            image(Color::WHITE)
        }

        fn raw(value: Self) -> impl Bundle {
            image(value.0)
        }

        fn shown(entity: EntityRef) -> Self {
            let image = entity.get::<ImageNode>().unwrap();
            assert_eq!(
                image.rect,
                Some(Rect::new(1.0, 2.0, 30.0, 20.0)),
                "its crop"
            );
            assert!(image.flip_x, "its flip");
            ImageTint(image.color)
        }

        fn write(target: &mut ImageNode, value: Self) {
            target.color = value.0;
        }

        fn redrawn_at(entity: EntityRef) -> Tick {
            entity.get_ref::<ImageNodeSize>().unwrap().last_changed()
        }

        fn of(colour: Color, left: f32) -> Self {
            ImageTint(faded(colour, left))
        }

        fn reshaped(_: Color, _: f32) -> Option<Self> {
            None
        }
    }

    /// An inline image of the game's, sized and flipped, which a paint of
    /// its tint must leave so.
    fn inline(tint: Color) -> InlineImage {
        InlineImage {
            color: tint,
            width: Some(12.0),
            height: Some(7.0),
            flip_y: true,
            ..default()
        }
    }

    /// An inline image's tint, drawn into its colour, and neither bringing
    /// nor giving back an image.
    impl Fixture for InlineImageTint {
        type Node = bevy::text::InlineBox;
        const REQUIRED: bool = false;
        const WHOLE: bool = false;

        fn node() -> impl Bundle {
            inline(Color::WHITE)
        }

        fn raw(value: Self) -> impl Bundle {
            inline(value.0)
        }

        fn shown(entity: EntityRef) -> Self {
            let image = entity.get::<InlineImage>().unwrap();
            assert_eq!((image.width, image.height), (Some(12.0), Some(7.0)));
            assert!(image.flip_y, "its flip");
            InlineImageTint(image.color)
        }

        fn write(target: &mut InlineImage, value: Self) {
            target.color = value.0;
        }

        fn redrawn_at(entity: EntityRef) -> Tick {
            entity.get_ref::<InlineImage>().unwrap().last_changed()
        }

        fn of(colour: Color, left: f32) -> Self {
            InlineImageTint(faded(colour, left))
        }

        fn reshaped(_: Color, _: f32) -> Option<Self> {
            None
        }
    }

    /// Drawn into Bevy's `TextCursorStyle`, which it mirrors.
    impl Fixture for TextCursor {
        type Node = Node;
        const REQUIRED: bool = false;
        const WHOLE: bool = true;

        fn node() -> impl Bundle {
            Node::default()
        }

        fn raw(value: Self) -> impl Bundle {
            (Node::default(), TextCursorStyle::from(value))
        }

        fn shown(entity: EntityRef) -> Self {
            (*entity.get::<TextCursorStyle>().unwrap()).into()
        }

        fn write(target: &mut TextCursorStyle, value: Self) {
            *target = value.into();
        }

        fn redrawn_at(entity: EntityRef) -> Tick {
            entity.get_ref::<TextCursorStyle>().unwrap().last_changed()
        }

        fn of(colour: Color, left: f32) -> Self {
            TextCursor {
                color: nth(colour, 0, left),
                selection_color: nth(colour, 1, left),
                unfocused_selection_color: nth(colour, 2, left),
                selected_text_color: Some(nth(colour, 3, left)),
                selection_radius: 0.3,
            }
        }

        fn reshaped(colour: Color, left: f32) -> Option<Self> {
            Some(TextCursor {
                selected_text_color: None,
                selection_radius: 0.1,
                ..Self::of(colour, left)
            })
        }
    }

    impl Fixture for BorderColor {
        type Node = Node;
        const REQUIRED: bool = true;
        shown_as_itself!();

        fn of(colour: Color, left: f32) -> Self {
            BorderColor {
                top: nth(colour, 0, left),
                right: nth(colour, 1, left),
                bottom: nth(colour, 2, left),
                left: nth(colour, 3, left),
            }
        }

        fn reshaped(_: Color, _: f32) -> Option<Self> {
            None
        }
    }

    impl Fixture for TextShadow {
        type Node = Text;
        const REQUIRED: bool = false;
        shown_as_itself!();

        fn of(colour: Color, left: f32) -> Self {
            TextShadow {
                offset: Vec2::new(3.0, -2.0),
                color: faded(colour, left),
            }
        }

        fn reshaped(colour: Color, left: f32) -> Option<Self> {
            Some(TextShadow {
                offset: Vec2::new(-1.0, 5.0),
                ..Self::of(colour, left)
            })
        }
    }

    /// A shadow in `colour`, `at` a distance.
    fn shadow(colour: Color, at: f32) -> ShadowStyle {
        ShadowStyle {
            color: colour,
            x_offset: Val::Px(at),
            y_offset: Val::Px(-2.0 * at),
            spread_radius: Val::Px(at / 2.0),
            blur_radius: Val::Percent(at),
        }
    }

    impl Fixture for BoxShadow {
        type Node = Node;
        const REQUIRED: bool = false;
        shown_as_itself!();

        fn of(colour: Color, left: f32) -> Self {
            BoxShadow(vec![
                shadow(nth(colour, 0, left), 2.0),
                shadow(nth(colour, 1, left), 6.0),
            ])
        }

        fn reshaped(colour: Color, left: f32) -> Option<Self> {
            Some(BoxShadow(vec![
                shadow(nth(colour, 0, left), 3.0),
                shadow(nth(colour, 1, left), 6.0),
                shadow(nth(colour, 2, left), 9.0),
            ]))
        }
    }

    impl Fixture for BackgroundGradient {
        type Node = Node;
        const REQUIRED: bool = false;
        shown_as_itself!();

        fn of(colour: Color, left: f32) -> Self {
            let stop = |n, at| ColorStop::percent(nth(colour, n, left), at);
            BackgroundGradient(vec![
                Gradient::Linear(LinearGradient::new(
                    0.7,
                    vec![stop(0, 0.0), stop(1, 40.0), stop(2, 100.0)],
                )),
                Gradient::Radial(RadialGradient::new(
                    UiPosition::TOP_LEFT,
                    RadialGradientShape::Circle(Val::Px(30.0)),
                    vec![stop(3, 10.0), stop(4, 90.0)],
                )),
            ])
        }

        fn reshaped(colour: Color, left: f32) -> Option<Self> {
            let stop = |n, at| ColorStop::percent(nth(colour, n, left), at);
            Some(BackgroundGradient(vec![Gradient::Linear(
                LinearGradient::new(1.2, vec![stop(0, 20.0), stop(1, 60.0)]),
            )]))
        }
    }

    impl Fixture for BorderGradient {
        type Node = Node;
        const REQUIRED: bool = false;
        shown_as_itself!();

        fn of(colour: Color, left: f32) -> Self {
            let stop = |n, at| AngularColorStop::new(nth(colour, n, left), at);
            BorderGradient(vec![Gradient::Conic(
                ConicGradient::new(
                    UiPosition::CENTER,
                    vec![stop(0, 0.0), stop(1, 2.0), stop(2, 4.0)],
                )
                .with_start(0.3),
            )])
        }

        fn reshaped(colour: Color, left: f32) -> Option<Self> {
            let stop = |n, at| ColorStop::percent(nth(colour, n, left), at);
            Some(BorderGradient(vec![Gradient::Linear(LinearGradient::new(
                0.2,
                vec![stop(0, 0.0), stop(1, 50.0), stop(2, 100.0)],
            ))]))
        }
    }

    /// What `entity` is drawn in, as a `C`.
    fn shown<C: Fixture>(app: &App, entity: Entity) -> C {
        C::shown(app.world().entity(entity))
    }

    /// A node of `C` painted in colours made from `colour`, under `parent`
    /// if given.
    fn painted<C: Fixture>(app: &mut App, colour: Color, parent: Option<Entity>) -> Entity {
        let mut node = app
            .world_mut()
            .spawn((C::node(), Paint(C::of(colour, 1.0))));
        if let Some(parent) = parent {
            node.insert(ChildOf(parent));
        }
        node.id()
    }

    /// A node of `C` in raw colours made from `colour`, under `parent` if
    /// given.
    fn raw<C: Fixture>(app: &mut App, colour: Color, parent: Option<Entity>) -> Entity {
        let mut node = app.world_mut().spawn(C::raw(C::of(colour, 1.0)));
        if let Some(parent) = parent {
            node.insert(ChildOf(parent));
        }
        node.id()
    }

    /// A paint brings its colour component, through Bevy's requirement on
    /// the paint's type parameter, and is drawn into it whole: on an entity
    /// that has no other that requires it, as a UI node does. A paint of a
    /// part of a component (a tint) brings nothing: an image is more than
    /// its tint.
    ///
    /// Wrong answers: the requirement left out of a generic component's
    /// registration, so the paint is never drawn (ruled out by an entity
    /// with the paint alone); the paint's colours drawn into the
    /// component as its default is shaped, so a paint of shadows or stops
    /// is drawn into none, and a shadow's offset is the default's (ruled
    /// out by the component exactly the paint); and a tint that brings an
    /// image, which makes a UI node of what it is put on (ruled out by
    /// none on the entity).
    #[test]
    fn a_paint_brings_its_colour() {
        each_fixture!(brings_its_colour);
    }

    fn brings_its_colour<C: Fixture>() {
        let name = ShortName::of::<C>();
        let mut app = app();
        let alone = app.world_mut().spawn(Paint(C::of(RED, 1.0))).id();
        app.update();
        if C::WHOLE {
            assert_eq!(shown::<C>(&app, alone), C::of(RED, 1.0), "{name}");
        } else {
            let alone = app.world().entity(alone);
            assert!(!alone.contains::<C::Target>(), "{name}: brings nothing");
            assert!(!alone.contains::<Node>(), "{name}: no node");
        }
    }

    /// A painted node is drawn in its paint, fades from it, each colour
    /// by the fade's share of its alpha, and is drawn in its paint again
    /// once the fade is taken away.
    ///
    /// Wrong answers: a derivation that runs only when the paint changes,
    /// which leaves the node undimmed under the fade and dimmed once it is
    /// taken away (ruled out by both: the frame the fade is taken away
    /// has no paint change); the fade dimming the painted component too,
    /// from what the derivation drew, so dimmed twice (ruled out by each
    /// colour exactly the root's share of the paint's); and one colour of
    /// the component dimmed by another's alpha, or drawn in another's
    /// place (ruled out by colours unlike in hue and alpha).
    #[test]
    fn a_painted_node_fades_from_its_paint_and_comes_back() {
        each_fixture!(fades_and_comes_back);
    }

    fn fades_and_comes_back<C: Fixture>() {
        let name = ShortName::of::<C>();
        let mut app = app();
        let root = root(&mut app);
        let node = painted::<C>(&mut app, RED, Some(root));
        app.update();
        assert_eq!(shown::<C>(&app, node), C::of(RED, 1.0), "{name}: drawn");
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        ui_testkit::frames(&mut app, 5);
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        assert_eq!(
            shown::<C>(&app, node),
            C::of(RED, left),
            "{name}: as the root"
        );
        ui_testkit::frames(&mut app, 10);
        assert_eq!(shown::<C>(&app, node), C::of(RED, 0.0), "{name}: faded out");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(shown::<C>(&app, node), C::of(RED, 1.0), "{name}: back");
    }

    /// A paint written under a fade fades from the new paint, shaped as
    /// the new paint is.
    ///
    /// Wrong answers: the paint the node had as the fade began dimmed on
    /// (ruled out by the new paint's hue and alpha); and the new paint's
    /// colours drawn into the shape the node had, so a shadow more is
    /// left out and an offset is the old one (ruled out by the new
    /// paint's shadows, stops and offsets).
    #[test]
    fn a_paint_written_under_a_fade_fades_from_the_new_value() {
        each_fixture!(written_under_a_fade);
    }

    fn written_under_a_fade<C: Fixture>() {
        let name = ShortName::of::<C>();
        let mut app = app();
        let root = root(&mut app);
        let node = painted::<C>(&mut app, RED, Some(root));
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        ui_testkit::frames(&mut app, 3);
        let new = |left| C::reshaped(GREEN, left).unwrap_or_else(|| C::of(GREEN, left));
        app.world_mut().entity_mut(node).insert(Paint(new(1.0)));
        app.update();
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        assert_eq!(shown::<C>(&app, node), new(left), "{name}");
    }

    /// A node under a fade coloured only with a raw `C`, no paint, is the
    /// game's, and is drawn as it is: not dimmed, and still so once the
    /// fade is taken away. A debug build warns of it once, naming the node
    /// and the paint to give it. Beside it, a painted node fades as its
    /// root does, and nothing of it, nor of the root, is warned of: their
    /// raw colours are clear, as Bevy's `Node` brings its background and
    /// border.
    ///
    /// Wrong answers: the fade dimming a raw colour still, as before
    /// paints (ruled out by the raw node in its own colours under the
    /// fade); the fade leaving out a painted node beside a raw one (ruled
    /// out by the painted node dimmed once); a warning in every frame of
    /// the fade, or one for each raw component of a node (ruled out by
    /// one, over five frames, for a text that has a raw `TextColor` as
    /// well); and a warning of every raw component, a clear one too (ruled
    /// out by none for the painted node and the root).
    #[test]
    fn a_raw_coloured_node_under_a_fade_is_not_faded_and_is_warned_of_once() {
        alone(|alone| each_fixture!(raw_under_a_fade, alone));
    }

    fn raw_under_a_fade<C: Fixture>(alone: Alone) {
        let name = ShortName::of::<C>();
        let mut app = app();
        let warnings = Warnings::listen(alone);
        let root = root(&mut app);
        let painted = painted::<C>(&mut app, RED, Some(root));
        // A text's own colour painted too, on the painted node alone.
        if app.world().entity(painted).contains::<TextColor>()
            && !app.world().entity(painted).contains::<Paint<TextColor>>()
        {
            let text = Paint(TextColor(Color::WHITE));
            app.world_mut().entity_mut(painted).insert(text);
        }
        let raw = raw::<C>(&mut app, BLUE, Some(root));
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        let mut heard = Vec::new();
        for _ in 0..5 {
            heard.extend(warnings.in_a_frame(&mut app));
        }
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        assert_eq!(shown::<C>(&app, raw), C::of(BLUE, 1.0), "{name}: raw");
        assert_eq!(
            shown::<C>(&app, painted),
            C::of(RED, left),
            "{name}: painted"
        );
        #[cfg(debug_assertions)]
        {
            assert_eq!(heard.len(), 1, "{name}: {heard:?}");
            assert!(heard[0].contains(&format!("{raw}:")), "{name}: {heard:?}");
            assert!(
                heard[0].contains(&format!("Paint<{name}>")),
                "{name}: {heard:?}"
            );
        }
        #[cfg(not(debug_assertions))]
        assert_eq!(heard, Vec::<String>::new());
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(
            shown::<C>(&app, raw),
            C::of(BLUE, 1.0),
            "{name}: raw, after"
        );
        assert_eq!(
            shown::<C>(&app, painted),
            C::of(RED, 1.0),
            "{name}: painted, back"
        );
    }

    /// A raw colour under a fade is warned of again once its node has come
    /// out from under the fade and gone under one again, and a raw colour
    /// written on a node under a fade, clear as it came there, is warned of
    /// as it is written.
    ///
    /// Wrong answers: a node noted for good (ruled out by the warning as
    /// it comes under the second fade); and only what a node has as it
    /// comes under a fade looked at (ruled out by the write).
    #[test]
    fn a_raw_colour_is_warned_of_once_for_each_stay_under_a_fade() {
        alone(|alone| {
            let mut app = app();
            let warnings = Warnings::listen(alone);
            let root = root(&mut app);
            let raw = app
                .world_mut()
                .spawn((Node::default(), BackgroundColor(BLUE), ChildOf(root)))
                .id();
            let later = app.world_mut().spawn((Node::default(), ChildOf(root))).id();
            app.update();
            let expected = |entity: Entity| {
                if cfg!(debug_assertions) {
                    vec![format!(
                        "{entity}: it is under a fade, but has colours of its own, \
                         which no fade dims: give it Paint<BackgroundColor> instead"
                    )]
                } else {
                    Vec::new()
                }
            };
            let fade = FadeOut::new(1.0, AfterFade::Stay);
            app.world_mut().entity_mut(root).insert(fade);
            assert_eq!(warnings.in_a_frame(&mut app), expected(raw), "first");
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            app.world_mut().get_mut::<BackgroundColor>(later).unwrap().0 = GREEN;
            assert_eq!(warnings.in_a_frame(&mut app), expected(later), "written");
            app.world_mut().entity_mut(root).remove::<FadeOut>();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            app.world_mut().entity_mut(root).insert(fade);
            let mut again = warnings.in_a_frame(&mut app);
            again.sort();
            let mut both = [expected(raw), expected(later)].concat();
            both.sort();
            assert_eq!(again, both, "again");
        });
    }

    /// A raw colour that is clear under a fade is not warned of, for every
    /// paintable component: dimming it would change nothing. One beside it
    /// that shows is.
    ///
    /// Wrong answer: a component's own test of whether it shows that
    /// takes a clear colour for one (ruled out by no warning of the clear
    /// node, and one of the blue).
    #[test]
    fn a_clear_raw_colour_under_a_fade_is_not_warned_of() {
        alone(|alone| each_fixture!(clear_raw_under_a_fade, alone));
    }

    fn clear_raw_under_a_fade<C: Fixture>(alone: Alone) {
        let name = ShortName::of::<C>();
        let mut app = app();
        let warnings = Warnings::listen(alone);
        let root = root(&mut app);
        let clear = raw::<C>(&mut app, Color::NONE, Some(root));
        let shows = raw::<C>(&mut app, BLUE, Some(root));
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        let mut heard = Vec::new();
        for _ in 0..3 {
            heard.extend(warnings.in_a_frame(&mut app));
        }
        // A text's own `TextColor`, white and raw, is warned of too.
        let of = |node: Entity| {
            let (named, paint) = (format!("{node}:"), format!("Paint<{name}>"));
            let of_c = |w: &&String| w.starts_with(&named) && w.contains(&paint);
            heard.iter().filter(of_c).count()
        };
        assert_eq!(of(clear), 0, "{name}: clear: {heard:?}");
        let expected = if cfg!(debug_assertions) { 1 } else { 0 };
        assert_eq!(of(shows), expected, "{name}: shows: {heard:?}");
    }

    /// A raw-coloured node a game spawns under a fade from `Last`, ordered
    /// against none of the kit's systems, is warned of once, as one spawned
    /// earlier in the frame is.
    ///
    /// Wrong answer: a node marked after the frame's shares are worked out
    /// taken for one about to be let go, and passed over in the one frame
    /// it is new under the fade (ruled out by the warning).
    #[test]
    fn a_raw_colour_spawned_under_a_fade_in_last_is_warned_of() {
        alone(|alone| {
            let mut app = app();
            let warnings = Warnings::listen(alone);
            let root = root(&mut app);
            app.world_mut()
                .entity_mut(root)
                .insert(FadeOut::new(1.0, AfterFade::Stay));
            app.update();
            let mut once = true;
            app.add_systems(Last, move |mut commands: Commands| {
                if std::mem::take(&mut once) {
                    commands.spawn((Node::default(), BackgroundColor(BLUE), ChildOf(root)));
                }
            });
            let mut heard = Vec::new();
            for _ in 0..3 {
                heard.extend(warnings.in_a_frame(&mut app));
            }
            let raw = app
                .world_mut()
                .query_filtered::<Entity, (With<BackgroundColor>, Without<Paint<BackgroundColor>>)>(
                )
                .single(app.world())
                .unwrap();
            let expected = if cfg!(debug_assertions) {
                vec![format!(
                    "{raw}: it is under a fade, but has colours of its own, \
                     which no fade dims: give it Paint<BackgroundColor> instead"
                )]
            } else {
                Vec::new()
            };
            assert_eq!(heard, expected);
        });
    }

    /// Every derivation draws a faded node with the share of each fade it
    /// is under, worked out once in the frame: under two fades, both; moved
    /// from under one to under the other, in that frame, the share it is
    /// under now; spawned under both; moved out of them, none; and with
    /// one fade taken away, the other's. Two nodes painted white, the root
    /// and one between, give the shares.
    ///
    /// Wrong answers: the nearest fade's share alone, as a walk down from
    /// each fade that stops at one under it would give (ruled out by the
    /// node under both); a share kept from a frame before, as one worked
    /// out only as a node comes under a fade (ruled out by the nodes moved
    /// between the fades, and out); and a share of a fade taken away kept
    /// (ruled out by the last check).
    #[test]
    fn every_derivation_takes_the_share_of_each_fade_a_node_is_under() {
        each_fixture!(shares);
    }

    fn shares<C: Fixture>() {
        let name = ShortName::of::<C>();
        let mut app = app();
        let root = root(&mut app);
        let mid = app
            .world_mut()
            .spawn((Node::default(), paint(Color::WHITE), ChildOf(root)))
            .id();
        let away = app.world_mut().spawn(Node::default()).id();
        let deep = painted::<C>(&mut app, RED, Some(mid));
        let near = painted::<C>(&mut app, GREEN, Some(root));
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.world_mut()
            .entity_mut(mid)
            .insert(FadeOut::new(2.0, AfterFade::Stay));
        ui_testkit::frames(&mut app, 3);
        let shares = |app: &App| (drawn(app, root).alpha(), drawn(app, mid).alpha());
        let (outer, both) = shares(&app);
        assert!(0.0 < both && both < outer && outer < 1.0, "{both} {outer}");
        assert_eq!(shown::<C>(&app, deep), C::of(RED, both), "{name}: both");
        assert_eq!(shown::<C>(&app, near), C::of(GREEN, outer), "{name}");
        app.world_mut().entity_mut(deep).insert(ChildOf(root));
        app.world_mut().entity_mut(near).insert(ChildOf(mid));
        let late = painted::<C>(&mut app, BLUE, Some(mid));
        app.update();
        let (outer, both) = shares(&app);
        assert_eq!(shown::<C>(&app, deep), C::of(RED, outer), "{name}: moved");
        assert_eq!(shown::<C>(&app, near), C::of(GREEN, both), "{name}: moved");
        assert_eq!(shown::<C>(&app, late), C::of(BLUE, both), "{name}: late");
        app.world_mut().entity_mut(deep).insert(ChildOf(away));
        app.update();
        assert_eq!(shown::<C>(&app, deep), C::of(RED, 1.0), "{name}: out");
        app.world_mut().entity_mut(mid).remove::<FadeOut>();
        app.update();
        let (outer, mid_share) = shares(&app);
        assert_eq!(mid_share, outer, "the root's alone");
        assert_eq!(shown::<C>(&app, near), C::of(GREEN, outer), "{name}: one");
    }

    /// A paint is reflected, as every component of the kit's: an
    /// inspector or a scene sees what a node is painted, not only what it
    /// is drawn in.
    ///
    /// Wrong answer: a paintable component whose paint is not registered
    /// (ruled out for each, the outline's too).
    #[test]
    fn a_paint_is_reflected() {
        each_fixture!(reflected);
        reflected::<Outline>();
    }

    /// A clone copies a paint through its `Clone`, as Bevy's derive has a
    /// `Clone` component copied, and not by the cloner's default, which a
    /// game may set, and which, through reflection, copies nothing of a
    /// type not registered: a clone whose default copies nothing still
    /// copies the paint, and the colour it requires.
    ///
    /// Wrong answer: the paint's clone behaviour left as the cloner's
    /// default (ruled out by the paint on the copy, beside a component
    /// that is left to the default, and not copied).
    #[test]
    fn a_clone_copies_a_paint_whatever_its_default() {
        use bevy::ecs::entity::EntityCloner;
        /// No `Clone`, so left to the cloner's default.
        #[derive(Component)]
        struct Defaulted;
        let mut world = World::new();
        let node = world.spawn((Paint(BackgroundColor(RED)), Defaulted)).id();
        let copy = world.spawn_empty().id();
        EntityCloner::build_opt_out(&mut world)
            .with_default_clone_fn(|_, _| {})
            .clone_entity(node, copy);
        let copy = world.entity(copy);
        assert!(!copy.contains::<Defaulted>(), "left to the default");
        let paint = copy.get::<Paint<BackgroundColor>>().map(|p| p.0.0);
        assert_eq!(paint, Some(RED), "the paint");
        assert!(copy.contains::<BackgroundColor>(), "its colour");
    }

    fn reflected<C: Paintable>() {
        let app = app();
        let registry = app.world().resource::<AppTypeRegistry>().read();
        let paint = registry
            .get(std::any::TypeId::of::<Paint<C>>())
            .unwrap_or_else(|| panic!("{}: registered", ShortName::of::<C>()));
        assert!(paint.data::<ReflectComponent>().is_some());
    }

    /// A root painted white, whose alpha tells how far its fade has gone.
    fn root(app: &mut App) -> Entity {
        app.world_mut()
            .spawn((Node::default(), paint(Color::WHITE)))
            .id()
    }

    /// A game's write to a painted node's `C`, from `Update` or from
    /// `Last` before the paint is drawn, is undone in its frame, and a
    /// debug build warns of the first, naming the node and the paint to
    /// write instead. A node with no paint keeps the write.
    ///
    /// Wrong answers: a derivation that writes only when the paint
    /// changes, last writer winning (ruled out by the painted node in its
    /// paint in each frame of a write); one run before `Last` (ruled out
    /// by the write in `Last` undone); one that takes over every `C`
    /// (ruled out by the raw node keeping the write); a warning as the
    /// paint brings its colour, which no one wrote (none in the frame the
    /// node is spawned), and one in every frame of the game's writes (one,
    /// in the first).
    #[test]
    fn a_write_to_a_painted_colour_is_undone_in_its_frame() {
        alone(|alone| each_fixture!(write_undone, alone));
    }

    fn write_undone<C: Fixture>(alone: Alone) {
        let name = ShortName::of::<C>();
        let mut app = app();
        app.init_resource::<Overwrite>()
            .add_systems(Update, overwrite_each::<C, false>)
            .add_systems(Last, overwrite_each::<C, true>.before(UiPhase::FinalPaint));
        let warnings = Warnings::listen(alone);
        let painted = painted::<C>(&mut app, RED, None);
        let raw = raw::<C>(&mut app, BLUE, None);
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        assert_eq!(shown::<C>(&app, painted), C::of(RED, 1.0), "{name}");

        app.insert_resource(Overwrite {
            update: Some(GREEN),
            last: None,
            ..default()
        });
        let first = warnings.in_a_frame(&mut app);
        assert_eq!(shown::<C>(&app, painted), C::of(RED, 1.0), "{name}: undone");
        assert_eq!(shown::<C>(&app, raw), C::of(GREEN, 1.0), "{name}: kept");
        #[cfg(debug_assertions)]
        {
            assert_eq!(first.len(), 1, "{first:?}");
            assert!(first[0].contains(&format!("{painted}")), "{first:?}");
            assert!(first[0].contains(&format!("Paint<{name}>")), "{first:?}");
        }
        #[cfg(not(debug_assertions))]
        assert_eq!(first, Vec::<String>::new());

        app.insert_resource(Overwrite {
            update: None,
            last: Some(BLUE),
            ..default()
        });
        let again = warnings.in_a_frame(&mut app);
        assert_eq!(
            shown::<C>(&app, painted),
            C::of(RED, 1.0),
            "{name}: undone in Last"
        );
        assert_eq!(
            shown::<C>(&app, raw),
            C::of(BLUE, 1.0),
            "{name}: kept, from Last"
        );
        assert_eq!(again, Vec::<String>::new(), "{name}: once");
    }

    /// A game's write to what of a painted component is not a colour (a
    /// shadow's offset, a shadow more, a stop's place, a gradient of
    /// another kind), its colours as the paint's, is undone in its frame,
    /// and a debug build warns of it, as of a write to a colour: the paint
    /// is drawn whole. Run for each component that has more than colours.
    ///
    /// Wrong answer: the paint's colours drawn into the component in
    /// place, and the rest of it left as it was written, so a write that
    /// changes no colour stands, and one that moves the colours is drawn
    /// in the paint's colours where they land (ruled out by the paint
    /// drawn whole in the frame, and the warning).
    #[test]
    fn a_write_to_the_rest_of_a_painted_component_is_undone_in_its_frame() {
        alone(|alone| each_fixture!(rest_undone, alone));
    }

    fn rest_undone<C: Fixture>(alone: Alone) {
        let Some(reshaped) = C::reshaped(RED, 1.0) else {
            // Colours and nothing else.
            return;
        };
        assert_ne!(
            reshaped,
            C::of(RED, 1.0),
            "{}: shaped otherwise",
            ShortName::of::<C>()
        );
        let name = ShortName::of::<C>();
        let mut app = app();
        app.init_resource::<Overwrite>()
            .add_systems(Update, overwrite_each::<C, false>);
        let warnings = Warnings::listen(alone);
        let painted = painted::<C>(&mut app, RED, None);
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        app.insert_resource(Overwrite {
            update: Some(RED),
            last: None,
            reshaped: true,
        });
        let found = warnings.in_a_frame(&mut app);
        assert_eq!(shown::<C>(&app, painted), C::of(RED, 1.0), "{name}: undone");
        #[cfg(debug_assertions)]
        assert_eq!(found.len(), 1, "{name}: {found:?}");
        #[cfg(not(debug_assertions))]
        assert_eq!(found, Vec::<String>::new());
    }

    /// A clone of a faded painted node copies its paint, and draws its own
    /// colour from it: in full away from the fade, dimmed as the node
    /// under it. The node is left as it was.
    ///
    /// Wrong answers: the copy drawn in the colour the clone copied, as
    /// the fade dimmed the node's (ruled out by the copy away from the fade
    /// in full); and the copy under the fade dimmed again from there
    /// (ruled out by the copy beside the node drawn as the node).
    #[test]
    fn a_clone_copies_the_paint_and_draws_its_own_colour() {
        each_fixture!(clone_copies_the_paint);
    }

    fn clone_copies_the_paint<C: Fixture>() {
        let name = ShortName::of::<C>();
        let mut app = app();
        let root = root(&mut app);
        let node = painted::<C>(&mut app, RED, Some(root));
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        ui_testkit::frames(&mut app, 4);
        let alone = app
            .world_mut()
            .entity_mut(node)
            .clone_and_spawn_with_opt_out(|builder| {
                builder.deny::<ChildOf>();
            });
        let beside = app.world_mut().entity_mut(node).clone_and_spawn();
        app.update();
        let paint = app.world().get::<Paint<C>>(alone).map(|p| p.0.clone());
        assert_eq!(paint, Some(C::of(RED, 1.0)), "{name}: the paint");
        assert_eq!(
            shown::<C>(&app, alone),
            C::of(RED, 1.0),
            "{name}: alone, in full"
        );
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        assert_eq!(shown::<C>(&app, node), C::of(RED, left), "{name}: the node");
        assert_eq!(shown::<C>(&app, beside), C::of(RED, left), "{name}: beside");
    }

    /// A clone of a faded painted node that denies the paint copies the
    /// colour as drawn, dimmed, as a colour of its own, which no fade then
    /// puts back (settled question 6).
    ///
    /// Wrong answers: the copy drawn from a paint all the same, or put
    /// back by the fade's record (ruled out by the dimmed colour kept).
    #[test]
    fn a_clone_that_denies_the_paint_copies_its_colour_as_drawn() {
        each_fixture!(clone_denies_the_paint);
    }

    fn clone_denies_the_paint<C: Fixture>() {
        use crate::hold::How;
        let name = ShortName::of::<C>();
        let mut app = app();
        let root = root(&mut app);
        let node = painted::<C>(&mut app, GREEN, Some(root));
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        ui_testkit::frames(&mut app, 4);
        // The colour as the node is drawn as it is copied.
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        let copy = app.world_mut().spawn_empty().id();
        How::Deny.clone::<(Paint<C>, ChildOf)>(app.world_mut(), node, copy);
        app.update();
        assert!(!app.world().entity(copy).contains::<Paint<C>>(), "{name}");
        assert_eq!(
            shown::<C>(&app, copy),
            C::of(GREEN, left),
            "{name}: as drawn"
        );
        ui_testkit::frames(&mut app, 2);
        assert_eq!(shown::<C>(&app, copy), C::of(GREEN, left), "{name}: kept");
    }

    /// `Paint<C>` requires `C`, so a clone that denies `C` denies its paint
    /// too, as Bevy's `deny` does what requires what it denies: the copy
    /// has neither. (Bevy's `Node` requires `BackgroundColor` and
    /// `BorderColor`, and `Text` requires `TextColor`, so a copy that
    /// denies one of those is no `Node` or `Text` either.) A tint requires
    /// no image, so a copy that denies the image copies the tint, which
    /// draws nothing until an image comes.
    ///
    /// Wrong answer: the paint bringing its colour by a hook, so the copy
    /// has the paint and is drawn in it again (ruled out by no paint on
    /// the copy, which has the rest of the node: its name).
    #[test]
    fn a_clone_that_denies_the_colour_copies_no_paint() {
        each_fixture!(clone_denies_the_colour);
    }

    fn clone_denies_the_colour<C: Fixture>() {
        let name = ShortName::of::<C>();
        let mut app = app();
        let node = painted::<C>(&mut app, RED, None);
        app.world_mut()
            .entity_mut(node)
            .insert(Name::new("painted"));
        app.update();
        let copy = app
            .world_mut()
            .entity_mut(node)
            .clone_and_spawn_with_opt_out(|builder| {
                builder.deny::<C::Target>();
            });
        app.update();
        let copy = app.world().entity(copy);
        assert_eq!(copy.get::<Name>().map(Name::as_str), Some("painted"));
        assert_eq!(copy.contains::<Paint<C>>(), !C::WHOLE, "{name}: its paint");
        assert!(!copy.contains::<C::Target>(), "{name}: no colour");
        assert_eq!(
            copy.contains::<C::Node>(),
            !C::REQUIRED,
            "{name}: not what requires it"
        );
    }

    /// A clone onto a node under `InsertMode::Keep` leaves it what it has:
    /// one with a paint of its own is drawn from it; a raw one is given
    /// the paint, and drawn from it, without a warning.
    ///
    /// Wrong answers: the copied paint drawn over the node's own (ruled
    /// out by the blue drawn); the raw colour kept over the paint given,
    /// or taken for a write over it (ruled out by the green, and no
    /// warning).
    #[test]
    fn a_keep_clone_leaves_a_node_its_own_colours_paint_and_draws_the_one_it_gives() {
        alone(|alone| each_fixture!(keep_clone, alone));
    }

    fn keep_clone<C: Fixture>(alone: Alone) {
        let name = ShortName::of::<C>();
        let mut app = app();
        let warnings = Warnings::listen(alone);
        let source = painted::<C>(&mut app, GREEN, None);
        let painted = painted::<C>(&mut app, BLUE, None);
        let raw = raw::<C>(&mut app, RED, None);
        app.update();
        for target in [painted, raw] {
            crate::hold::How::Keep.clone::<()>(app.world_mut(), source, target);
        }
        assert_eq!(
            warnings.in_a_frame(&mut app),
            Vec::<String>::new(),
            "{name}"
        );
        assert_eq!(
            shown::<C>(&app, painted),
            C::of(BLUE, 1.0),
            "{name}: its own paint"
        );
        assert_eq!(
            shown::<C>(&app, raw),
            C::of(GREEN, 1.0),
            "{name}: the paint given"
        );
    }

    /// Taking a paint away under a fade leaves the node its paint,
    /// undimmed, as a colour of its own, the game's from then on, which no
    /// fade dims: in full under the fade and after it. A painted sibling
    /// that keeps its paint is the control.
    ///
    /// Wrong answer: the node left the colour as last drawn, dimmed, which
    /// would be its own for good once the fade is taken away (ruled out by
    /// the paint in full, under the fade and after it): #61's defect,
    /// which the ADR rejects.
    #[test]
    fn a_paint_taken_away_under_a_fade_leaves_the_node_its_paint_in_full() {
        each_fixture!(paint_taken_away);
    }

    fn paint_taken_away<C: Fixture>() {
        let name = ShortName::of::<C>();
        let mut app = app();
        let root = root(&mut app);
        let node = painted::<C>(&mut app, RED, Some(root));
        let kept = painted::<C>(&mut app, GREEN, Some(root));
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        ui_testkit::frames(&mut app, 3);
        app.world_mut().entity_mut(node).remove::<Paint<C>>();
        app.update();
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        assert_eq!(shown::<C>(&app, node), C::of(RED, 1.0), "{name}: in full");
        assert_eq!(
            shown::<C>(&app, kept),
            C::of(GREEN, left),
            "{name}: the control"
        );
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(shown::<C>(&app, node), C::of(RED, 1.0), "{name}: after");
        assert_eq!(
            shown::<C>(&app, kept),
            C::of(GREEN, 1.0),
            "{name}: the control, back"
        );
    }

    /// When `entity` was last marked for Bevy to draw its `C` again.
    fn marked_at<C: Fixture>(app: &App, entity: Entity) -> Tick {
        C::redrawn_at(app.world().entity(entity))
    }

    /// A painted node under a fade that has settled is gone over in every
    /// frame, and its `C` is not marked as changed again, as nothing of it
    /// changes: Bevy draws a component again for each change to it, so a
    /// still screen is drawn once. One under no fade is the control.
    ///
    /// Wrong answers: the whole component drawn and marked in every frame
    /// it is gone over (ruled out by the faded node unmarked over three
    /// frames); and its shape compared while its colours are dimmed and
    /// the paint's are not, so always unlike (the same, as the fade leaves
    /// none of their alpha).
    #[test]
    fn a_paint_under_a_settled_fade_is_not_marked_again() {
        each_fixture!(settled);
    }

    fn settled<C: Fixture>() {
        let name = ShortName::of::<C>();
        let mut app = app();
        let root = root(&mut app);
        let under = painted::<C>(&mut app, RED, Some(root));
        let off = painted::<C>(&mut app, GREEN, None);
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        ui_testkit::frames(&mut app, 6);
        assert_eq!(
            shown::<C>(&app, under),
            C::of(RED, 0.0),
            "{name}: faded out"
        );
        let (at, control) = (marked_at::<C>(&app, under), marked_at::<C>(&app, off));
        ui_testkit::frames(&mut app, 3);
        assert_eq!(marked_at::<C>(&app, under), at, "{name}: under the fade");
        assert_eq!(marked_at::<C>(&app, off), control, "{name}: the control");
        assert_eq!(shown::<C>(&app, under), C::of(RED, 0.0), "{name}: still");
    }

    /// Taking a paint away marks `C` as changed only if handing the paint
    /// back changes it: off a fade it is the paint already, and under one
    /// it was dimmed.
    ///
    /// Wrong answers: `C` marked whatever it was, as a shaped component
    /// drawn whole always would be (ruled out by the node off the fade),
    /// and never (by the one under it, undimmed).
    #[test]
    fn a_paint_taken_away_marks_its_colour_only_if_it_changes() {
        each_fixture!(unpaint_marks);
    }

    fn unpaint_marks<C: Fixture>() {
        let name = ShortName::of::<C>();
        let mut app = app();
        let root = root(&mut app);
        let under = painted::<C>(&mut app, RED, Some(root));
        let off = painted::<C>(&mut app, GREEN, None);
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        ui_testkit::frames(&mut app, 3);
        let written = |app: &mut App, node: Entity| {
            let before = app.world_mut().increment_change_tick();
            app.world_mut().entity_mut(node).remove::<Paint<C>>();
            let now = app.world().read_change_tick();
            marked_at::<C>(app, node).is_newer_than(before, now)
        };
        assert!(!written(&mut app, off), "{name}: off the fade, no change");
        assert!(written(&mut app, under), "{name}: under the fade, undimmed");
        assert_eq!(shown::<C>(&app, under), C::of(RED, 1.0), "{name}");
    }

    /// A paint put on a node under a fade that had a raw colour of its
    /// own, warned of as it came under the fade, is drawn from the paint,
    /// dimmed, and nothing more is warned of: no one wrote over a paint.
    /// One put on after the fade is drawn in full.
    ///
    /// Wrong answer: the raw colour the node had taken for a write over
    /// the paint, as it changed since the derivation last ran (ruled out
    /// by no warning in the frame each paint comes).
    #[test]
    fn a_paint_put_on_a_raw_colour_is_drawn_without_a_warning() {
        alone(|alone| {
            let mut app = app();
            let warnings = Warnings::listen(alone);
            let (root, _) = painted_under_a_root(&mut app, GREEN);
            let under = app
                .world_mut()
                .spawn((Node::default(), BackgroundColor(BLUE), ChildOf(root)))
                .id();
            let after = app
                .world_mut()
                .spawn((Node::default(), BackgroundColor(BLUE), ChildOf(root)))
                .id();
            app.world_mut()
                .entity_mut(root)
                .insert(FadeOut::new(1.0, AfterFade::Stay));
            let raw = if cfg!(debug_assertions) { 2 } else { 0 };
            assert_eq!(warnings.in_a_frame(&mut app).len(), raw, "the raw two");
            for _ in 0..2 {
                assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            }
            app.world_mut().entity_mut(under).insert(paint(RED));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new(), "under");
            let left = drawn(&app, root).alpha();
            assert!(0.0 < left && left < 1.0, "fading: {left}");
            assert_eq!(drawn(&app, under), faded(RED, left));
            assert_eq!(drawn(&app, after), BLUE, "raw, not dimmed");
            app.world_mut().entity_mut(root).remove::<FadeOut>();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(drawn(&app, under), RED);
            app.world_mut().entity_mut(after).insert(paint(RED));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new(), "after");
            assert_eq!(drawn(&app, after), RED);
        });
    }

    /// A write to a node's colour after its paint came, in the frame it
    /// came, is someone else's over the paint: undone, and warned of.
    ///
    /// Wrong answer: every write in the frame a paint comes taken for one
    /// made before it (ruled out by the warning).
    #[test]
    fn a_write_after_the_paint_came_in_its_frame_is_warned_of() {
        alone(|alone| {
            let mut app = app();
            app.init_resource::<Overwrite>()
                .add_systems(Update, overwrite::<false>);
            let warnings = Warnings::listen(alone);
            let node = app
                .world_mut()
                .spawn((Node::default(), BackgroundColor(BLUE)))
                .id();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            app.world_mut().entity_mut(node).insert(paint(RED));
            app.insert_resource(Overwrite {
                update: Some(GREEN),
                last: None,
                ..default()
            });
            let found = warnings.in_a_frame(&mut app);
            assert_eq!(drawn(&app, node), RED, "undone");
            #[cfg(debug_assertions)]
            assert_eq!(found.len(), 1, "{found:?}");
            #[cfg(not(debug_assertions))]
            assert_eq!(found, Vec::<String>::new());
        });
    }

    /// A write to a painted `C` made in `Last` after the paint is drawn
    /// is drawn for that frame, and undone in the next, which warns of it.
    ///
    /// Wrong answer: a derivation that goes over only the nodes whose
    /// paint changed (ruled out by the paint in the next frame).
    #[test]
    fn a_write_after_the_paint_is_drawn_is_undone_in_the_next_frame() {
        alone(|alone| each_fixture!(written_after, alone));
    }

    fn written_after<C: Fixture>(alone: Alone) {
        let name = ShortName::of::<C>();
        let mut app = app();
        app.init_resource::<Overwrite>()
            .add_systems(Last, overwrite_each::<C, true>.after(UiPhase::FinalPaint));
        let warnings = Warnings::listen(alone);
        let node = painted::<C>(&mut app, RED, None);
        app.update();
        app.insert_resource(Overwrite {
            update: None,
            last: Some(GREEN),
            ..default()
        });
        assert_eq!(
            warnings.in_a_frame(&mut app),
            Vec::<String>::new(),
            "{name}"
        );
        assert_eq!(
            shown::<C>(&app, node),
            C::of(GREEN, 1.0),
            "{name}: drawn for a frame"
        );
        app.insert_resource(Overwrite::default());
        let next = warnings.in_a_frame(&mut app);
        assert_eq!(shown::<C>(&app, node), C::of(RED, 1.0), "{name}: undone");
        #[cfg(debug_assertions)]
        assert_eq!(next.len(), 1, "{name}: {next:?}");
        #[cfg(not(debug_assertions))]
        assert_eq!(next, Vec::<String>::new());
    }

    /// A painted node under two fades takes the share of both, then of the
    /// one left, then none: as a node painted white between them shows.
    ///
    /// Wrong answer: the nearest fade's share alone (ruled out by both
    /// fades under way, of unlike lengths).
    #[test]
    fn a_painted_node_under_two_fades_takes_both_shares() {
        let mut app = app();
        let (root, mid) = {
            let root = app
                .world_mut()
                .spawn((Node::default(), paint(Color::WHITE)))
                .id();
            let mid = app
                .world_mut()
                .spawn((Node::default(), paint(Color::WHITE), ChildOf(root)))
                .id();
            (root, mid)
        };
        let node = app
            .world_mut()
            .spawn((Node::default(), paint(RED), ChildOf(mid)))
            .id();
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.world_mut()
            .entity_mut(mid)
            .insert(FadeOut::new(2.0, AfterFade::Stay));
        for _ in 0..4 {
            app.update();
        }
        let (outer, both) = (drawn(&app, root).alpha(), drawn(&app, mid).alpha());
        assert!(0.0 < both && both < outer && outer < 1.0, "{both} {outer}");
        assert_eq!(drawn(&app, node), faded(RED, both), "both");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        let inner = drawn(&app, mid).alpha();
        assert!(both < inner && inner < 1.0, "{inner}");
        assert_eq!(drawn(&app, node), faded(RED, inner), "the inner");
        app.world_mut().entity_mut(mid).remove::<FadeOut>();
        app.update();
        assert_eq!(drawn(&app, node), RED, "none");
    }

    /// A node warned of once is warned of again only once it has been
    /// given its paint again: what is noted of a node goes with its paint,
    /// so nothing is kept of nodes gone.
    ///
    /// Wrong answer: a note kept for good (ruled out by the warning after
    /// the paint comes again); and none kept (ruled out by one warning for
    /// two writes).
    #[test]
    fn a_node_painted_again_is_warned_of_again() {
        alone(|alone| {
            let mut app = app();
            app.init_resource::<Overwrite>()
                .add_systems(Update, overwrite::<false>);
            let warnings = Warnings::listen(alone);
            let node = app.world_mut().spawn((Node::default(), paint(RED))).id();
            app.update();
            let write = Overwrite {
                update: Some(GREEN),
                last: None,
                ..default()
            };
            let count = |app: &mut App| {
                app.insert_resource(write);
                let n = warnings.in_a_frame(app).len();
                app.insert_resource(Overwrite::default());
                app.update();
                n
            };
            let expected = if cfg!(debug_assertions) { 1 } else { 0 };
            assert_eq!(count(&mut app), expected, "the first");
            assert_eq!(count(&mut app), 0, "once");
            app.world_mut()
                .entity_mut(node)
                .remove::<Paint<BackgroundColor>>();
            app.update();
            app.world_mut().entity_mut(node).insert(paint(RED));
            app.update();
            assert_eq!(count(&mut app), expected, "painted again");
        });
    }

    /// An app that lays its nodes out, with fades and focus rings.
    fn outline_app() -> App {
        ui_testkit::layout_app(400, 800, (AnimPlugin, crate::focus::FocusPlugin))
    }

    /// A gold outline, 3 px wide and 2 px out, and a blue one of other
    /// sizes, so that one laid out or drawn as the other shows.
    fn gold() -> Outline {
        Outline::new(px(3), px(2), Color::srgba(0.9, 0.8, 0.1, 0.7))
    }

    fn blue() -> Outline {
        Outline::new(px(5), px(1), BLUE)
    }

    fn outline(app: &App, entity: Entity) -> Option<Outline> {
        app.world().get::<Outline>(entity).copied()
    }

    /// The width and offset `entity`'s outline was laid out with, in
    /// physical pixels (2 to the px).
    fn laid_out(app: &App, entity: Entity) -> (f32, f32) {
        let node = app.world().get::<ComputedNode>(entity).unwrap();
        (node.outline_width(), node.outline_offset())
    }

    /// A game's `Paint<Outline>` on a node is its outline: laid out at the
    /// paint's width and offset, drawn in its colour, which a fade dims,
    /// width and offset left as they are, and which comes back in full.
    ///
    /// Wrong answers: a derivation of the outline's colour alone, which
    /// leaves the outline the paint brings, Bevy's 1 px default, laid out
    /// (ruled out by 3 px and 2 px laid out); and one that dims the width
    /// too, or the whole outline (ruled out by the width and offset under
    /// the fade).
    #[test]
    fn a_painted_outline_is_laid_out_and_drawn_from_its_paint() {
        let mut app = outline_app();
        let root = app
            .world_mut()
            .spawn((Node::default(), paint(Color::WHITE)))
            .id();
        let node = app
            .world_mut()
            .spawn((Node::default(), Paint(gold()), ChildOf(root)))
            .id();
        app.update();
        assert_eq!(outline(&app, node), Some(gold()), "drawn");
        assert_eq!(laid_out(&app, node), (6.0, 4.0), "laid out");
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        ui_testkit::frames(&mut app, 20);
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        let dimmed = Outline {
            color: faded(gold().color, left),
            ..gold()
        };
        assert_eq!(outline(&app, node), Some(dimmed), "dimmed");
        assert_eq!(laid_out(&app, node), (6.0, 4.0), "laid out, dimmed");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(outline(&app, node), Some(gold()), "back");
    }

    /// What a node's outline is once layout has read it, in a frame.
    #[derive(Resource, Default)]
    struct AfterLayout(Option<Outline>);

    fn after_layout(outlines: Query<&Outline>, mut seen: ResMut<AfterLayout>) {
        seen.0 = outlines.single().ok().copied();
    }

    /// A paint written before layout is laid out in its frame, and drawn
    /// in it: its width and offset are the outline's as layout reads it,
    /// and its colour is the outline's from `FinalPaint` on, not before.
    ///
    /// Wrong answers: the whole outline derived in `FinalPaint`, after
    /// layout read it, which lays the new width out a frame late (ruled
    /// out by the blue width as layout reads it, and laid out); and the
    /// whole outline derived before layout, so the colour has two owners
    /// in a frame (ruled out by the gold colour still, after layout).
    #[test]
    fn an_outlines_width_is_laid_out_before_layout_and_its_colour_drawn_last() {
        let mut app = outline_app();
        app.init_resource::<AfterLayout>()
            .add_systems(PostUpdate, after_layout.in_set(UiPhase::AfterLayout));
        let node = app.world_mut().spawn((Node::default(), Paint(gold()))).id();
        app.update();
        app.world_mut().entity_mut(node).insert(Paint(blue()));
        app.update();
        let seen = app.world().resource::<AfterLayout>().0.unwrap();
        assert_eq!((seen.width, seen.offset), (blue().width, blue().offset));
        assert_eq!(seen.color, gold().color, "coloured last");
        assert_eq!(laid_out(&app, node), (10.0, 2.0), "laid out in its frame");
        assert_eq!(outline(&app, node), Some(blue()), "drawn in its frame");
    }

    /// Taking a node's `Paint<Outline>` away under a fade leaves it the
    /// paint, undimmed, as an outline of its own, which no fade dims; while
    /// an indicator, whose outline is the kit's painted or not, has none
    /// once its paint goes. A debug build warns of the plain node's raw
    /// outline under the fade, once, and of no write.
    ///
    /// Wrong answers: the outline left as last drawn, dimmed, for good
    /// (ruled out by the plain node's gold in full); the paint handed back
    /// on the indicator too, as the node's own (ruled out by none on it);
    /// and that hand-back taken for someone else's write as the
    /// indicator's outline is taken off (ruled out by the one warning,
    /// of the plain node's raw outline).
    #[test]
    fn a_paint_taken_away_under_a_fade_leaves_a_plain_node_its_outline_and_an_indicator_none() {
        alone(|alone| {
            let mut app = outline_app();
            let warnings = Warnings::listen(alone);
            let root = app
                .world_mut()
                .spawn((Node::default(), paint(Color::WHITE)))
                .id();
            let plain = app
                .world_mut()
                .spawn((Node::default(), Paint(gold()), ChildOf(root)))
                .id();
            let indicator = app
                .world_mut()
                .spawn((
                    Node::default(),
                    Paint(gold()),
                    crate::focus::FocusIndicator,
                    ChildOf(root),
                ))
                .id();
            app.update();
            app.world_mut()
                .entity_mut(root)
                .insert(FadeOut::new(1.0, AfterFade::Stay));
            ui_testkit::frames(&mut app, 10);
            for node in [plain, indicator] {
                app.world_mut().entity_mut(node).remove::<Paint<Outline>>();
            }
            let mut warned = warnings.in_a_frame(&mut app);
            let left = drawn(&app, root).alpha();
            assert!(0.0 < left && left < 1.0, "fading: {left}");
            assert_eq!(outline(&app, plain), Some(gold()), "in full");
            assert_eq!(outline(&app, indicator), None, "the indicator");
            app.world_mut().entity_mut(root).remove::<FadeOut>();
            warned.extend(warnings.in_a_frame(&mut app));
            assert_eq!(outline(&app, plain), Some(gold()), "after");
            assert_eq!(outline(&app, indicator), None, "the indicator, after");
            #[cfg(debug_assertions)]
            {
                assert_eq!(warned.len(), 1, "{warned:?}");
                assert!(warned[0].contains(&format!("{plain}:")), "{warned:?}");
                assert!(warned[0].contains("Paint<Outline>"), "{warned:?}");
            }
            #[cfg(not(debug_assertions))]
            assert_eq!(warned, Vec::<String>::new());
        });
    }

    /// A game's raw `Outline` on a node the kit draws an outline on is
    /// undone in its frame, and a debug build warns of it once: on a
    /// painted node, the paint again; on an indicator with no paint and no
    /// ring, none. A plain node with no paint keeps its own.
    ///
    /// Wrong answers: the kit's outline written only as the paint changes,
    /// last writer winning (ruled out by the gold paint again in the frame
    /// of the write); a raw outline left on an indicator that shows no
    /// ring (ruled out by none on it); every outline taken over (ruled out
    /// by the plain one kept); and no warning, or one a frame (ruled out by
    /// one for each node, over two frames of writes).
    #[test]
    fn a_raw_outline_where_the_kit_draws_one_is_undone_and_warned_of() {
        alone(|alone| {
            let mut app = outline_app();
            let warnings = Warnings::listen(alone);
            let painted = app.world_mut().spawn((Node::default(), Paint(gold()))).id();
            let indicator = app
                .world_mut()
                .spawn((Node::default(), crate::focus::FocusIndicator))
                .id();
            let plain = app.world_mut().spawn((Node::default(), gold())).id();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            let mut warned = Vec::new();
            for _ in 0..2 {
                for node in [painted, indicator, plain] {
                    app.world_mut().entity_mut(node).insert(blue());
                }
                warned.extend(warnings.in_a_frame(&mut app));
                assert_eq!(outline(&app, painted), Some(gold()), "the paint");
                assert_eq!(laid_out(&app, painted), (6.0, 4.0), "laid out so");
                assert_eq!(outline(&app, indicator), None, "none");
                assert_eq!(outline(&app, plain), Some(blue()), "its own");
            }
            #[cfg(debug_assertions)]
            {
                assert_eq!(warned.len(), 2, "{warned:?}");
                for node in [painted, indicator] {
                    let named = format!("{node}");
                    assert!(warned.iter().any(|w| w.contains(&named)), "{warned:?}");
                }
                assert!(warned.iter().all(|w| w.contains("Paint<Outline>")));
            }
            #[cfg(not(debug_assertions))]
            assert_eq!(warned, Vec::<String>::new());
        });
    }

    /// Whether the game writes a painted outline's colour, in `Last` before
    /// the colours are drawn, or its width, after layout, once.
    #[derive(Resource)]
    struct FieldWrite(Option<bool>);

    fn write_a_field<const COLOUR: bool>(
        mut write: ResMut<FieldWrite>,
        mut outlines: Query<&mut Outline>,
    ) {
        if write.0 == Some(COLOUR) {
            write.0 = None;
            for mut outline in &mut outlines {
                if COLOUR {
                    outline.color = BLUE;
                } else {
                    outline.width = px(9);
                }
            }
        }
    }

    /// A raw write to one field of a painted outline is undone and warned
    /// of once: its colour, written in `Last` before the colours are
    /// drawn, in its frame; its width, written after layout, as the
    /// outline is next laid out.
    ///
    /// Wrong answers: a write the outline's layout never saw taken for
    /// the kit's own as the colours are drawn (ruled out by the colour's
    /// warning); and a width the colours' draw passed over taken for the
    /// kit's as the outline is next laid out, since the colours drew after
    /// it (ruled out by the width's warning); and the width drawn with the
    /// colours too, so it has two owners, the colours undoing a write
    /// layout never saw (ruled out by the width written standing until
    /// the outline is next laid out).
    #[test]
    fn a_write_to_one_field_of_a_painted_outline_is_warned_of() {
        alone(|alone| {
            for colour in [true, false] {
                let mut app = outline_app();
                app.insert_resource(FieldWrite(None))
                    .add_systems(Last, write_a_field::<true>.before(UiPhase::FinalPaint));
                app.add_systems(
                    PostUpdate,
                    write_a_field::<false>.in_set(UiPhase::AfterLayout),
                );
                let warnings = Warnings::listen(alone);
                let node = app.world_mut().spawn((Node::default(), Paint(gold()))).id();
                app.update();
                app.insert_resource(FieldWrite(Some(colour)));
                let mut warned = Vec::new();
                for frame in 0..3 {
                    warned.extend(warnings.in_a_frame(&mut app));
                    if colour || frame > 0 {
                        assert_eq!(outline(&app, node), Some(gold()), "{colour} {frame}");
                    } else {
                        let written = Outline {
                            width: px(9),
                            ..gold()
                        };
                        assert_eq!(outline(&app, node), Some(written), "until laid out");
                    }
                }
                assert_eq!(laid_out(&app, node), (6.0, 4.0), "{colour}");
                let expected = if cfg!(debug_assertions) { 1 } else { 0 };
                assert_eq!(warned.len(), expected, "{colour}: {warned:?}");
            }
        });
    }

    /// A clone that denies a node's `Paint<Outline>` copies its outline
    /// as drawn: on a plain node, as a raw outline of the copy's own; on an
    /// indicator, whose outline is the kit's, the copy has none, as one
    /// spawned so. One that denies the outline denies the paint, which
    /// requires it, and the copy has neither.
    ///
    /// Wrong answers: the indicator's copy left the raw outline it was
    /// copied with (ruled out by none on it); and a paint that brings its
    /// outline by a hook, copied without it (ruled out by no paint on the
    /// copy that denied the outline).
    #[test]
    fn a_clone_that_denies_a_paint_copies_its_outline_as_drawn() {
        let mut app = outline_app();
        let plain = app.world_mut().spawn((Node::default(), Paint(gold()))).id();
        let indicator = app
            .world_mut()
            .spawn((Node::default(), Paint(gold()), crate::focus::FocusIndicator))
            .id();
        app.update();
        let copy = |app: &mut App, node: Entity, deny: fn(&mut EntityClonerBuilder<OptOut>)| {
            let copy = app
                .world_mut()
                .entity_mut(node)
                .clone_and_spawn_with_opt_out(deny);
            app.update();
            copy
        };
        use bevy::ecs::entity::{EntityClonerBuilder, OptOut};
        let deny_paint: fn(&mut EntityClonerBuilder<OptOut>) = |b| {
            b.deny::<Paint<Outline>>();
        };
        let plain_copy = copy(&mut app, plain, deny_paint);
        assert_eq!(outline(&app, plain_copy), Some(gold()), "as drawn");
        assert!(!app.world().entity(plain_copy).contains::<Paint<Outline>>());
        let indicator_copy = copy(&mut app, indicator, deny_paint);
        assert_eq!(outline(&app, indicator_copy), None, "the indicator's");
        let deny_outline: fn(&mut EntityClonerBuilder<OptOut>) = |b| {
            b.deny::<Outline>();
        };
        let bare = copy(&mut app, plain, deny_outline);
        let bare = app.world().entity(bare);
        assert!(!bare.contains::<Paint<Outline>>(), "no paint");
        assert!(!bare.contains::<Outline>(), "no outline");
        assert!(bare.contains::<Node>(), "a node still");
    }

    /// A clone onto a node under `InsertMode::Keep` leaves the node what
    /// it has: one with a paint of its own is drawn from it; one with a raw
    /// outline and no paint is given the paint, which it is drawn from,
    /// without a warning; a ringed indicator with no paint is given the
    /// paint, and stays ringed.
    ///
    /// Wrong answers: the copied paint drawn over the node's own (ruled out
    /// by the blue paint drawn); the node's raw outline kept over the paint
    /// it was given (ruled out by the gold drawn); that outline taken for
    /// someone else's write over the paint (ruled out by no warning); and
    /// the paint given drawn over the ring (ruled out by the ring, laid
    /// out).
    #[test]
    fn a_keep_clone_leaves_a_node_its_own_paint_and_draws_the_one_it_gives() {
        alone(|alone| {
            let mut app = outline_app();
            let warnings = Warnings::listen(alone);
            let node = app.world_mut().spawn((Node::default(), Paint(gold()))).id();
            let painted = app.world_mut().spawn((Node::default(), Paint(blue()))).id();
            let raw = app.world_mut().spawn((Node::default(), blue())).id();
            let ringed = app
                .world_mut()
                .spawn((Node::default(), crate::focus::FocusIndicator))
                .id();
            app.world_mut()
                .resource_mut::<bevy::input_focus::InputFocusVisible>()
                .0 = true;
            app.world_mut()
                .resource_mut::<bevy::input_focus::InputFocus>()
                .set(ringed, bevy::input_focus::FocusCause::Navigated);
            app.update();
            let ring = app.world().resource::<crate::focus::FocusRing>().outline();
            assert_eq!(outline(&app, ringed), Some(ring), "ringed");
            for target in [painted, raw, ringed] {
                crate::hold::How::Keep.clone::<()>(app.world_mut(), node, target);
            }
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(outline(&app, painted), Some(blue()), "its own paint");
            assert_eq!(outline(&app, raw), Some(gold()), "the paint given");
            assert_eq!(laid_out(&app, raw), (6.0, 4.0), "laid out so");
            assert_eq!(outline(&app, ringed), Some(ring), "still ringed");
            assert_eq!(laid_out(&app, ringed), (4.0, 6.0), "laid out as the ring");
        });
    }

    /// A paint taken away from an indicator together with its marker, in
    /// one removal, under a fade, leaves the node, plain now, the paint as
    /// an outline of its own, undimmed, as taking them away one by one
    /// does: in full under the fade, and after it.
    ///
    /// Wrong answer: the node left its outline as last drawn, dimmed,
    /// because the marker was still on as the paint went, for good (ruled
    /// out by the gold in full under the fade, and after).
    #[test]
    fn a_paint_taken_away_with_its_indicator_leaves_the_node_its_paint() {
        let mut app = outline_app();
        let root = app
            .world_mut()
            .spawn((Node::default(), paint(Color::WHITE)))
            .id();
        let node = app
            .world_mut()
            .spawn((
                Node::default(),
                Paint(gold()),
                crate::focus::FocusIndicator,
                ChildOf(root),
            ))
            .id();
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        ui_testkit::frames(&mut app, 10);
        app.world_mut()
            .entity_mut(node)
            .remove::<(Paint<Outline>, crate::focus::FocusIndicator)>();
        app.update();
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        assert_eq!(outline(&app, node), Some(gold()), "in full");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(outline(&app, node), Some(gold()), "after");
    }

    /// The outline of an indicator with no paint and no ring is the
    /// kit's, as every indicator's is, so a raw one written there under a
    /// fade is not taken for a raw colour of the node's own: it is taken
    /// off, as a write, and never warned of as a colour no fade dims. A
    /// plain node's raw outline beside it is, as the control.
    ///
    /// Wrong answer: the warning of a raw colour under a fade asking only
    /// for a paint or a cover, not the component's marks (ruled out by no
    /// such warning of the indicator).
    #[test]
    fn a_bare_indicators_outline_is_no_raw_colour_under_a_fade() {
        alone(|alone| {
            let mut app = outline_app();
            let warnings = Warnings::listen(alone);
            let root = app
                .world_mut()
                .spawn((Node::default(), paint(Color::WHITE)))
                .id();
            let indicator = app
                .world_mut()
                .spawn((Node::default(), crate::focus::FocusIndicator, ChildOf(root)))
                .id();
            let plain = app
                .world_mut()
                .spawn((Node::default(), blue(), ChildOf(root)))
                .id();
            app.update();
            app.world_mut()
                .entity_mut(root)
                .insert(FadeOut::new(1.0, AfterFade::Stay));
            let mut heard = Vec::new();
            for _ in 0..3 {
                heard.extend(warnings.in_a_frame(&mut app));
            }
            app.add_systems(
                Last,
                (move |mut commands: Commands, mut once: Local<bool>| {
                    if !*once {
                        *once = true;
                        commands.entity(indicator).insert(blue());
                    }
                })
                .before(UiPhase::FinalPaint),
            );
            for _ in 0..2 {
                heard.extend(warnings.in_a_frame(&mut app));
            }
            assert_eq!(outline(&app, indicator), None, "taken off");
            assert_eq!(outline(&app, plain), Some(blue()), "the control, undimmed");
            let under_a_fade: Vec<_> = heard
                .iter()
                .filter(|w| w.contains("under a fade"))
                .collect();
            #[cfg(debug_assertions)]
            {
                assert_eq!(under_a_fade.len(), 1, "{heard:?}");
                assert!(under_a_fade[0].contains(&format!("{plain}:")), "{heard:?}");
            }
            #[cfg(not(debug_assertions))]
            assert_eq!(under_a_fade, Vec::<&String>::new());
        });
    }

    /// Takes `C` off `nodes` once, in `Last` before the colours are drawn.
    fn take_off<C: Component>(app: &mut App, nodes: Vec<Entity>) {
        app.add_systems(
            Last,
            (move |mut commands: Commands, mut once: Local<bool>| {
                if !*once {
                    *once = true;
                    for &node in &nodes {
                        commands.entity(node).remove::<C>();
                    }
                }
            })
            .before(UiPhase::FinalPaint),
        );
    }

    /// A `C` taken off a painted node, in `Last` before the colours are
    /// drawn, is given back in that frame, drawn from the paint: whole,
    /// and dimmed under a fade. A debug build warns of each node. An image
    /// taken off a node with a paint of its tint is not given back, and
    /// nothing is said: the rest of it was the game's.
    ///
    /// Wrong answers: the derivation going over only the nodes that have
    /// `C`, so the node is drawn without it for good (ruled out by `C`
    /// back in the frame); `C` given back as its default is shaped, or as
    /// the paint undimmed (ruled out by the faded node exactly the root's
    /// share of the paint); and an image given back as its default, with
    /// the tint, which is not the image the game took away (ruled out by
    /// none).
    #[test]
    fn a_colour_taken_off_a_painted_node_is_given_back_in_its_frame() {
        alone(|alone| each_fixture!(taken_off, alone));
    }

    fn taken_off<C: Fixture>(alone: Alone) {
        let name = ShortName::of::<C>();
        let mut app = app();
        let warnings = Warnings::listen(alone);
        let root = root(&mut app);
        let under = painted::<C>(&mut app, RED, Some(root));
        let off = painted::<C>(&mut app, GREEN, None);
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        ui_testkit::frames(&mut app, 3);
        take_off::<C::Target>(&mut app, vec![under, off]);
        let warned = warnings.in_a_frame(&mut app);
        if !C::WHOLE {
            for node in [under, off] {
                let node = app.world().entity(node);
                assert!(!node.contains::<C::Target>(), "{name}: not given back");
            }
            assert_eq!(warned, Vec::<String>::new(), "{name}");
            return;
        }
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        assert_eq!(shown::<C>(&app, under), C::of(RED, left), "{name}: dimmed");
        assert_eq!(shown::<C>(&app, off), C::of(GREEN, 1.0), "{name}: in full");
        #[cfg(debug_assertions)]
        assert_eq!(warned.len(), 2, "{name}: {warned:?}");
        #[cfg(not(debug_assertions))]
        assert_eq!(warned, Vec::<String>::new());
    }

    /// An outline taken off a painted node after layout, in `Last` before
    /// the colours are drawn, is given back in that frame, laid out as its
    /// paint all the same, and a debug build warns of it.
    ///
    /// Wrong answer: the derivation going over only the nodes that have
    /// an outline, so the node is drawn without it until it is next laid
    /// out (ruled out by the outline back in the frame).
    #[test]
    fn an_outline_taken_off_a_painted_node_is_given_back_in_its_frame() {
        alone(|alone| {
            let mut app = outline_app();
            let warnings = Warnings::listen(alone);
            let node = app.world_mut().spawn((Node::default(), Paint(gold()))).id();
            app.update();
            take_off::<Outline>(&mut app, vec![node]);
            let warned = warnings.in_a_frame(&mut app);
            assert_eq!(outline(&app, node), Some(gold()));
            #[cfg(debug_assertions)]
            assert_eq!(warned.len(), 1, "{warned:?}");
            #[cfg(not(debug_assertions))]
            assert_eq!(warned, Vec::<String>::new());
        });
    }

    /// A text drawn in `colour`, as its paint, under `parent`.
    fn painted_text(app: &mut App, colour: Color, parent: Entity) -> Entity {
        app.world_mut()
            .spawn((Text::new("x"), Paint(TextColor(colour)), ChildOf(parent)))
            .id()
    }

    /// The colour `entity`'s glyphs are drawn in.
    pub(crate) fn glyphs(app: &App, entity: Entity) -> Color {
        app.world().get::<TextColor>(entity).unwrap().0
    }

    /// A game's `Paint<TextColor>` on a text and on one of its spans is
    /// what each is drawn in, dimmed by the share of both fades around
    /// it, then of the one left, then in full; a raw span beside them is
    /// the game's, and not dimmed.
    ///
    /// Wrong answers: the fade dimming a painted text's `TextColor` as
    /// well, from the colour the derivation drew, so twice (ruled out by
    /// each exactly the fades' share of its paint); a span drawn as its
    /// text, as Bevy's own inheritance would (ruled out by the span's
    /// blue under the text's green); and the nearest fade's share alone
    /// (ruled out by two fades of unlike lengths, both under way).
    #[test]
    fn a_painted_text_and_span_are_drawn_from_their_paints_under_fades() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), paint(Color::WHITE)))
            .id();
        let mid = app
            .world_mut()
            .spawn((Node::default(), paint(Color::WHITE), ChildOf(root)))
            .id();
        let text = painted_text(&mut app, GREEN, mid);
        let span = app
            .world_mut()
            .spawn((TextSpan::new("y"), Paint(TextColor(BLUE)), ChildOf(text)))
            .id();
        let raw = app
            .world_mut()
            .spawn((TextSpan::new("z"), TextColor(RED), ChildOf(text)))
            .id();
        app.update();
        assert_eq!((glyphs(&app, text), glyphs(&app, span)), (GREEN, BLUE));
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.world_mut()
            .entity_mut(mid)
            .insert(FadeOut::new(2.0, AfterFade::Stay));
        ui_testkit::frames(&mut app, 4);
        let (outer, both) = (drawn(&app, root).alpha(), drawn(&app, mid).alpha());
        assert!(0.0 < both && both < outer && outer < 1.0, "{both} {outer}");
        assert_eq!(glyphs(&app, text), faded(GREEN, both), "the text");
        assert_eq!(glyphs(&app, span), faded(BLUE, both), "the span");
        assert_eq!(glyphs(&app, raw), RED, "the raw span");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        let inner = drawn(&app, mid).alpha();
        assert!(both < inner && inner < 1.0, "{inner}");
        assert_eq!(glyphs(&app, text), faded(GREEN, inner), "the inner");
        assert_eq!(glyphs(&app, span), faded(BLUE, inner), "the inner");
        app.world_mut().entity_mut(mid).remove::<FadeOut>();
        app.update();
        assert_eq!(glyphs(&app, text), GREEN, "back");
        assert_eq!(glyphs(&app, span), BLUE, "back");
        assert_eq!(glyphs(&app, raw), RED, "the raw span, after");
    }

    /// A painted image's tint is drawn without marking the image as
    /// changed, which would lay it out again, and marked on its size,
    /// which Bevy draws it again by: dimmed once under a fade, and back in
    /// full after. The rest of the image is the game's: its crop, written
    /// in place in every frame of the fade, stands, and is warned of
    /// nowhere, while a write to its tint is undone in its frame and
    /// warned of once. A raw image beside it is the game's, not dimmed,
    /// and warned of once as a colour no fade dims.
    ///
    /// Wrong answers: the tint drawn as a write to the `ImageNode` (ruled
    /// out by its tick moving only with the game's writes); the fade
    /// dimming it too (ruled out by exactly the root's share); a write to
    /// the image taken for one to its tint, as its tick would say, so the
    /// game's crop under a fade, whose tint the kit draws anew each frame,
    /// is warned of (ruled out by no warning over the fade); and the tint
    /// written by the game, which the image's tick says no more of than
    /// the crop does, left unwarned (ruled out by the one warning).
    #[test]
    fn a_painted_tint_is_drawn_without_laying_its_image_out() {
        alone(|alone| {
            let mut app = app();
            let warnings = Warnings::listen(alone);
            let root = root(&mut app);
            let painted = app
                .world_mut()
                .spawn((image(Color::WHITE), Paint(ImageTint(RED)), ChildOf(root)))
                .id();
            let raw = app.world_mut().spawn((image(BLUE), ChildOf(root))).id();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            let ticks = |app: &App| {
                let image = app.world().entity(painted);
                [
                    image.get_ref::<ImageNode>().unwrap().last_changed(),
                    image.get_ref::<ImageNodeSize>().unwrap().last_changed(),
                ]
            };
            let tint = |app: &App, e: Entity| app.world().get::<ImageNode>(e).unwrap().color;
            assert_eq!(tint(&app, painted), RED, "drawn");
            let [laid, _] = ticks(&app);
            app.world_mut()
                .entity_mut(root)
                .insert(FadeOut::new(1.0, AfterFade::Stay));
            let mut warned = Vec::new();
            for frame in 0..4 {
                let [_, size] = ticks(&app);
                warned.extend(warnings.in_a_frame(&mut app));
                let [now, redrawn] = ticks(&app);
                assert_eq!(now, laid, "not laid out, frame {frame}");
                assert_ne!(redrawn, size, "drawn again, frame {frame}");
            }
            let left = drawn(&app, root).alpha();
            assert!(0.0 < left && left < 1.0, "fading: {left}");
            assert_eq!(tint(&app, painted), faded(RED, left), "dimmed once");
            assert_eq!(tint(&app, raw), BLUE, "the raw one, not dimmed");
            // The game's crop, in place, in every frame of the fade.
            let crop = Rect::new(0.0, 0.0, 8.0, 8.0);
            for _ in 0..3 {
                app.world_mut().get_mut::<ImageNode>(painted).unwrap().rect = Some(crop);
                warned.extend(warnings.in_a_frame(&mut app));
            }
            // The raw image is warned of, once, as a colour no fade dims.
            let (under_a_fade, mut warned): (Vec<_>, Vec<_>) =
                warned.into_iter().partition(|w| w.contains("under a fade"));
            let raw_warned = if cfg!(debug_assertions) { 1 } else { 0 };
            assert_eq!(under_a_fade.len(), raw_warned, "{under_a_fade:?}");
            assert_eq!(warned, Vec::<String>::new(), "no write over the tint");
            let left = drawn(&app, root).alpha();
            assert_eq!(tint(&app, painted), faded(RED, left), "dimmed still");
            let shown = app.world().get::<ImageNode>(painted).unwrap();
            assert_eq!(shown.rect, Some(crop), "the game's crop");
            // The game's tint, twice.
            for _ in 0..2 {
                app.world_mut().get_mut::<ImageNode>(painted).unwrap().color = GREEN;
                warned.extend(warnings.in_a_frame(&mut app));
                let left = drawn(&app, root).alpha();
                assert_eq!(tint(&app, painted), faded(RED, left), "undone");
            }
            #[cfg(debug_assertions)]
            {
                assert_eq!(warned.len(), 1, "{warned:?}");
                assert!(warned[0].contains(&format!("{painted}")), "{warned:?}");
                assert!(warned[0].contains("Paint<ImageTint>"), "{warned:?}");
            }
            #[cfg(not(debug_assertions))]
            assert_eq!(warned, Vec::<String>::new());
            app.world_mut().entity_mut(root).remove::<FadeOut>();
            app.update();
            assert_eq!(tint(&app, painted), RED, "back in full");
            assert_eq!(tint(&app, raw), BLUE, "the raw one, after");
        });
    }

    /// A painted inline image's size, written by the game in place, is
    /// laid out in its frame, as Bevy reads it before layout, while the
    /// kit draws its tint, dimmed once under a fade, and warns of nothing.
    ///
    /// Wrong answers: the image painted whole, its size drawn with its
    /// tint in `FinalPaint`, after layout read it, which would lay a new
    /// size out a frame late, or undo the game's (ruled out by the box at
    /// the new size in the frame of the write, and kept); and a write to
    /// the image taken for one to its tint, as its tick would say, so the
    /// game's size under a fade is warned of (ruled out by no warning).
    #[test]
    fn an_inline_images_size_beside_a_painted_tint_is_laid_out_in_its_frame() {
        alone(|alone| {
            let mut app = ui_testkit::layout_app(400, 400, AnimPlugin);
            let warnings = Warnings::listen(alone);
            let texture = app
                .world_mut()
                .resource_mut::<Assets<Image>>()
                .add(Image::default());
            let root = app
                .world_mut()
                .spawn((Node::default(), paint(Color::WHITE)))
                .id();
            let text = app.world_mut().spawn((Text::new("x"), ChildOf(root))).id();
            let image = app
                .world_mut()
                .spawn((
                    InlineImage {
                        image: texture,
                        ..inline(Color::WHITE)
                    },
                    Paint(InlineImageTint(RED)),
                    ChildOf(text),
                ))
                .id();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            let size = |app: &App| {
                app.world()
                    .get::<bevy::text::InlineBox>(image)
                    .unwrap()
                    .size
            };
            let tint = |app: &App| app.world().get::<InlineImage>(image).unwrap().color;
            assert_eq!(size(&app), Vec2::new(12.0, 7.0), "laid out");
            assert_eq!(tint(&app), RED, "drawn");
            app.world_mut()
                .entity_mut(root)
                .insert(FadeOut::new(1.0, AfterFade::Stay));
            ui_testkit::frames(&mut app, 3);
            let mut warned = Vec::new();
            for width in [20.0, 26.0] {
                app.world_mut().get_mut::<InlineImage>(image).unwrap().width = Some(width);
                warned.extend(warnings.in_a_frame(&mut app));
                assert_eq!(size(&app), Vec2::new(width, 7.0), "laid out in its frame");
                let left = drawn(&app, root).alpha();
                assert!(0.0 < left && left < 1.0, "fading: {left}");
                assert_eq!(tint(&app), faded(RED, left), "dimmed once");
            }
            assert_eq!(warned, Vec::<String>::new());
            let shown = app.world().get::<InlineImage>(image).unwrap();
            assert_eq!(shown.width, Some(26.0), "the game's");
        });
    }

    /// A tint written through [`ImageRedraw`] on a painted image, which
    /// moves no tick of the image's, is undone in its frame all the same,
    /// off a fade, and a debug build warns of it: `ImageRedraw` is the
    /// game's to use too.
    ///
    /// Wrong answer: the derivation going over a painted image only for a
    /// change to its `ImageNode`, so a tint `ImageRedraw` wrote stands
    /// until the paint or a fade next draws it (ruled out by the paint's
    /// red in the frame of the write).
    #[test]
    fn a_tint_written_through_image_redraw_over_a_paint_is_undone_in_its_frame() {
        alone(|alone| {
            let mut app = app();
            let warnings = Warnings::listen(alone);
            let painted = app
                .world_mut()
                .spawn((image(Color::WHITE), Paint(ImageTint(RED))))
                .id();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            app.add_systems(
                Update,
                move |mut images: Query<ImageRedraw>, mut once: Local<bool>| {
                    if !*once {
                        *once = true;
                        images.get_mut(painted).unwrap().tint(GREEN);
                    }
                },
            );
            let warned = warnings.in_a_frame(&mut app);
            assert_eq!(
                app.world().get::<ImageNode>(painted).unwrap().color,
                RED,
                "undone"
            );
            #[cfg(debug_assertions)]
            assert_eq!(warned.len(), 1, "{warned:?}");
            #[cfg(not(debug_assertions))]
            assert_eq!(warned, Vec::<String>::new());
        });
    }

    /// An image taken off a painted node and another put in its place, in
    /// the same frame or a later one, is drawn in the paint, and nothing
    /// is warned of: an image that comes is the kit's to draw over,
    /// whatever its tint. A write to the new image's tint after that is
    /// warned of, once for each node.
    ///
    /// Wrong answers: the tint last drawn on the old image forgotten only
    /// after the frame's draws are judged, so an image put back in the
    /// frame the old one went is judged against the old one's tint
    /// (ruled out by no warning on `now`); never forgotten (ruled out by
    /// none on `later`); and nothing kept of the new image, so a write to
    /// its tint is not told (ruled out by one warning for each).
    #[test]
    fn an_image_put_in_place_of_a_painted_ones_is_drawn_over_without_a_warning() {
        alone(|alone| {
            let mut app = app();
            let warnings = Warnings::listen(alone);
            let [now, later] = [(); 2].map(|_| {
                app.world_mut()
                    .spawn((image(Color::WHITE), Paint(ImageTint(RED))))
                    .id()
            });
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            let tint = |app: &App, e: Entity| app.world().get::<ImageNode>(e).unwrap().color;
            for node in [now, later] {
                app.world_mut().entity_mut(node).remove::<ImageNode>();
            }
            app.world_mut().entity_mut(now).insert(image(BLUE));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new(), "now");
            assert_eq!(tint(&app, now), RED, "drawn over in its frame");
            app.world_mut().entity_mut(later).insert(image(GREEN));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new(), "later");
            assert_eq!(tint(&app, later), RED, "drawn over");
            let mut warned = Vec::new();
            for node in [now, later] {
                app.world_mut().get_mut::<ImageNode>(node).unwrap().color = BLUE;
                warned.extend(warnings.in_a_frame(&mut app));
                assert_eq!(tint(&app, node), RED, "undone");
            }
            #[cfg(debug_assertions)]
            {
                assert_eq!(warned.len(), 2, "{warned:?}");
                for node in [now, later] {
                    let named = format!("{node}");
                    assert!(warned.iter().any(|w| w.contains(&named)), "{warned:?}");
                }
            }
            #[cfg(not(debug_assertions))]
            assert_eq!(warned, Vec::<String>::new());
        });
    }

    /// A paint of a tint taken away leaves the image the game's: a tint it
    /// writes then stands, and a paint put on again draws over it without
    /// a warning, as over any image's tint the kit has drawn nothing on.
    ///
    /// Wrong answer: the tint last drawn kept as the paint goes, so the
    /// game's tint, written while the image was its own, is judged against
    /// it as the paint comes back (ruled out by no warning).
    #[test]
    fn a_tint_written_while_the_paint_was_away_is_drawn_over_without_a_warning() {
        alone(|alone| {
            let mut app = app();
            let warnings = Warnings::listen(alone);
            let node = app
                .world_mut()
                .spawn((image(Color::WHITE), Paint(ImageTint(RED))))
                .id();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            let tint = |app: &App| app.world().get::<ImageNode>(node).unwrap().color;
            app.world_mut()
                .entity_mut(node)
                .remove::<Paint<ImageTint>>();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            app.world_mut().get_mut::<ImageNode>(node).unwrap().color = GREEN;
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(tint(&app), GREEN, "the game's");
            app.world_mut()
                .entity_mut(node)
                .insert(Paint(ImageTint(BLUE)));
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            assert_eq!(tint(&app), BLUE, "the paint's");
        });
    }

    /// A text cursor's paint is drawn into Bevy's `TextCursorStyle` field
    /// for field, each colour where Bevy reads it: the generic tests read
    /// what is drawn back through the same mirror, which would undo a
    /// swap. Its default is Bevy's, and a style read into a paint keeps
    /// each field in its place too.
    ///
    /// Wrong answers: two colours swapped in the mirror's conversions,
    /// both ways, so the round trip hides it and Bevy draws the selection
    /// in the unfocused one's colour (ruled out by each field of the style
    /// itself, all unlike); and a default of the kit's own (ruled out by
    /// Bevy's, field for field).
    #[test]
    fn a_text_cursors_paint_is_drawn_into_bevys_style_field_for_field() {
        let mut app = app();
        let paint = TextCursor {
            color: RED,
            selection_color: GREEN,
            unfocused_selection_color: BLUE,
            selected_text_color: Some(Color::BLACK),
            selection_radius: 0.25,
        };
        let node = app.world_mut().spawn((Node::default(), Paint(paint))).id();
        app.update();
        let fields = |s: &TextCursorStyle| {
            (
                s.color,
                s.selection_color,
                s.unfocused_selection_color,
                s.selected_text_color,
                s.selection_radius,
            )
        };
        let style = app.world().get::<TextCursorStyle>(node).unwrap();
        let painted = (RED, GREEN, BLUE, Some(Color::BLACK), 0.25);
        assert_eq!(fields(style), painted, "drawn");
        let read = TextCursor::from(*style);
        assert_eq!(
            (
                read.color,
                read.selection_color,
                read.unfocused_selection_color,
                read.selected_text_color,
                read.selection_radius,
            ),
            painted,
            "read back"
        );
        let ours = TextCursor::default();
        assert_eq!(
            (
                ours.color,
                ours.selection_color,
                ours.unfocused_selection_color,
                ours.selected_text_color,
                ours.selection_radius,
            ),
            fields(&TextCursorStyle::default()),
            "Bevy's default"
        );
    }

    /// A text's painted background is drawn again, by a mark on the text's
    /// layout, in each frame a fade dims it, and as the fade goes: its
    /// glyphs, clear and raw, are left as they are, unmarked, and nothing
    /// is warned of. A painted span's background is marked on the span,
    /// which Bevy draws again by. Once the fade is over, nothing is marked.
    ///
    /// Wrong answers: the background drawn and marked as any component
    /// the kit draws, alone, which Bevy 0.20 doesn't draw again on a text
    /// whose glyphs don't change (ruled out by the layout marked in each
    /// such frame); the glyphs' `TextColor` marked instead, which is the
    /// game's, or the kit's on a painted text, whose derivation would take
    /// the mark for a write (ruled out by its tick never moving, and no
    /// warning); and the layout marked every frame the text is under a
    /// fade, so a still screen is drawn each frame (ruled out by none once
    /// the fade is over).
    #[test]
    fn a_painted_text_background_is_drawn_again_by_its_layout() {
        alone(|alone| {
            let mut app = app();
            let warnings = Warnings::listen(alone);
            let root = root(&mut app);
            let clear = GREEN.with_alpha(0.0);
            let text = app
                .world_mut()
                .spawn((
                    Text::new("x"),
                    TextColor(clear),
                    Paint(TextBackgroundColor(RED)),
                    ChildOf(root),
                ))
                .id();
            let span = app
                .world_mut()
                .spawn((
                    TextSpan::new("y"),
                    TextColor(clear),
                    Paint(TextBackgroundColor(BLUE)),
                    ChildOf(text),
                ))
                .id();
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
            let tick = |app: &App, entity: Entity, layout: bool| {
                let entity = app.world().entity(entity);
                if layout {
                    entity
                        .get_ref::<bevy::text::TextLayoutInfo>()
                        .unwrap()
                        .last_changed()
                } else {
                    entity
                        .get_ref::<TextBackgroundColor>()
                        .unwrap()
                        .last_changed()
                }
            };
            let glyphs_at = |app: &App| {
                let at = |e: Entity| {
                    app.world()
                        .entity(e)
                        .get_ref::<TextColor>()
                        .unwrap()
                        .last_changed()
                };
                [at(text), at(span)]
            };
            let glyphs = glyphs_at(&app);
            // Whether a frame marked the text's layout and the span's
            // background, warning of nothing.
            let marked = |app: &mut App| {
                let before = [tick(app, text, true), tick(app, span, false)];
                assert_eq!(warnings.in_a_frame(app), Vec::<String>::new());
                let after = [tick(app, text, true), tick(app, span, false)];
                [after[0] != before[0], after[1] != before[1]]
            };
            app.world_mut()
                .entity_mut(root)
                .insert(FadeOut::new(0.3, AfterFade::Stay));
            for frame in 0..3 {
                assert_eq!(marked(&mut app), [true, true], "as it fades, {frame}");
            }
            let left = drawn(&app, root).alpha();
            assert!(0.0 < left && left < 1.0, "fading: {left}");
            let background =
                |app: &App, e: Entity| app.world().get::<TextBackgroundColor>(e).unwrap().0;
            assert_eq!(background(&app, text), faded(RED, left), "dimmed once");
            assert_eq!(background(&app, span), faded(BLUE, left), "dimmed once");
            ui_testkit::frames(&mut app, 3);
            assert_eq!(background(&app, text), faded(RED, 0.0), "faded out");
            assert_eq!(marked(&mut app), [false, false], "over");
            app.world_mut().entity_mut(root).remove::<FadeOut>();
            assert_eq!(marked(&mut app), [true, true], "as the fade goes");
            assert_eq!(background(&app, text), RED);
            assert_eq!(background(&app, span), BLUE);
            assert_eq!(glyphs_at(&app), glyphs, "the glyphs unmarked");
        });
    }
}
