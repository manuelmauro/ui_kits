//! The used layer: the colour components Bevy draws a node in, and its
//! outline, worked out from its [`Paint`], the focus ring and the fades
//! around it, by the kit and no one else (the ADR *The kit owns the used
//! layer*).
//!
//! The kit owns a node's `C` where the node has a [`Paint`] of it, and
//! the [`Outline`] of a focus indicator ([`FocusIndicator`],
//! [`FocusWithinIndicator`]), painted or not. Each colour of the used `C`
//! is the paint's, or the ring's on an indicator whose ring shows, with
//! the share of its alpha the fades around the node leave it (all of it
//! with no fade); every other field is the paint's, or the ring's. An
//! indicator with neither has no outline. Nothing the node had is read,
//! so there is nothing to put back.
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
//!   `PostUpdate`, as the fade does, since Bevy reads colours only to
//!   draw them. It goes over the nodes it draws that are under a fade,
//!   every frame, and those whose paint or `C` changed. A node no fade
//!   covers any more is still marked as faded as it goes, before the fade
//!   lets go of it, so it is drawn undimmed in that frame. The colour
//!   systems write no component in common, so they run side by side
//!   ([`Derive`]).

use std::marker::PhantomData;

#[cfg(debug_assertions)]
use bevy::ecs::entity::EntityHashSet;
use bevy::{
    ecs::{
        change_detection::Tick,
        query::{QueryData, QueryFilter},
        system::{ReadOnlySystemParam, StaticSystemParam, SystemChangeTick, SystemParamItem},
    },
    prelude::*,
};

use crate::anim::{Faded, Fades};
use crate::focus::{FocusIndicator, FocusRing, FocusWithinIndicator, Ringed};
use crate::paint::{Paint, Paintable, sealed::dim};
use crate::schedule::UiPhase;

/// The components the kit derives, each paintable and drawn from its
/// paint: a component is made paintable here, by naming it, which
/// registers its derivation with it. How it is drawn is its [`Derived`].
macro_rules! derived {
    ($($component:ty),+ $(,)?) => {
        $(impl Paintable for $component {})+

        fn derive_each(app: &mut App) {
            $(paintable::<$component>(app);)+
        }
    };
}

derived!(BackgroundColor, Outline);

/// How the kit draws a paintable component: from the node's paint,
/// unless something the kit shows covers it (the focus ring, of an
/// outline), which may cover a node with no paint.
pub(crate) trait Derived: Paintable {
    /// On a node drawn in what covers its paint ([`Derived::cover`]),
    /// painted or not.
    type Covered: Component;
    /// What the cover is read from.
    type Cover: ReadOnlySystemParam + 'static;
    /// The nodes the kit draws `Self` on only for their paint, which a
    /// paint taken away leaves its colours to.
    type PaintOnly: QueryFilter + 'static;

    /// What covers the paint, on a node [`Derived::Covered`].
    fn cover(cover: &SystemParamItem<'_, '_, Self::Cover>) -> Option<Self>;
}

/// On no node: nothing covers a paint of the component.
#[derive(Component)]
pub(crate) struct Uncovered;

impl Derived for BackgroundColor {
    type Covered = Uncovered;
    type Cover = ();
    type PaintOnly = ();

    fn cover((): &()) -> Option<Self> {
        None
    }
}

/// An outline is the ring while it shows, over its paint or none, and
/// the kit draws it on every indicator, painted or not.
impl Derived for Outline {
    type Covered = Ringed;
    type Cover = Res<'static, FocusRing>;
    type PaintOnly = (
        Without<FocusIndicator>,
        Without<FocusWithinIndicator>,
        Without<Ringed>,
    );

    fn cover(ring: &Res<FocusRing>) -> Option<Self> {
        Some(ring.outline())
    }
}

/// The derivation of every used colour and outline: the outlines in each
/// frame's [`UiPhase::BeforeLayout`], the colours in its
/// [`UiPhase::FinalPaint`]. Part of
/// [`HeadlessUiPlugin`](crate::HeadlessUiPlugin), of
/// [`AnimPlugin`](crate::anim::AnimPlugin), whose fade leaves painted
/// colours to it, and of [`FocusPlugin`](crate::focus::FocusPlugin),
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
        app.init_resource::<FocusRing>()
            .configure_sets(Last, Derive.in_set(UiPhase::FinalPaint))
            .add_systems(PostUpdate, derive_outlines.in_set(UiPhase::BeforeLayout));
        derive_each(app);
    }

    fn is_unique(&self) -> bool {
        false
    }
}

/// The systems that write the used colours, in [`UiPhase::FinalPaint`].
/// The fade runs after them, so a node no fade covers any more is still
/// marked as faded as they go over it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Derive;

/// Makes `C` drawn from its paint: its paint reflected, its derivation in
/// [`Derive`], and its colours left to a node as its paint is taken away.
fn paintable<C: Derived>(app: &mut App) {
    app.register_type::<Paint<C>>()
        .init_resource::<Drawn<C>>()
        .add_observer(unpaint::<C>)
        .add_systems(Last, derive_colours::<C>.in_set(Derive));
}

/// When the kit last drew `C`, on any node, and the nodes a debug build
/// has warned of. Every system of the kit's that writes a `C` it owns
/// stamps the tick it drew at: the colours' in [`Derive`] (the fade
/// leaves what the kit draws out), and, for the outline,
/// [`derive_outlines`]. So a `C` changed since one of them last drew, and
/// not by the other, nor as the node came to be drawn by the kit, was
/// written by someone else: that is what the derivation warns of.
#[derive(Resource)]
struct Drawn<C> {
    /// The tick [`derive_colours`] last drew at.
    at: Tick,
    /// The tick [`derive_outlines`] last laid outlines out at: for the
    /// outline only.
    laid_out: Option<Tick>,
    /// The nodes warned of, each until it is no longer the kit's to draw.
    #[cfg(debug_assertions)]
    warned: EntityHashSet,
    of: PhantomData<fn() -> C>,
}

impl<C> Default for Drawn<C> {
    fn default() -> Self {
        Drawn {
            at: Tick::new(0),
            laid_out: None,
            #[cfg(debug_assertions)]
            warned: EntityHashSet::default(),
            of: PhantomData,
        }
    }
}

impl<C: Paintable> Drawn<C> {
    /// Warns of a write by someone else to `entity`'s `C`, which the kit
    /// undoes, in a debug build: once, while the kit draws it.
    fn warn(&mut self, entity: Entity) {
        #[cfg(debug_assertions)]
        if self.warned.insert(entity) {
            warn!(
                "{entity}: its {name} was written, but the kit draws it from \
                 its Paint<{name}>: write that instead",
                name = ShortName::of::<C>(),
            );
        }
        #[cfg(not(debug_assertions))]
        let _ = entity;
    }

    /// Forgets `entity`, which may be warned of again.
    fn forget(&mut self, entity: Entity) {
        #[cfg(debug_assertions)]
        self.warned.remove(&entity);
        #[cfg(not(debug_assertions))]
        let _ = entity;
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

/// The nodes the colour derivation goes over in a frame: those it draws,
/// painted or covered, under a fade, or with their paint or `C` changed.
/// Each with its paint, its cover, its `C` and whether it is under a fade.
type Repainted<'w, 's, C> = Query<
    'w,
    's,
    (
        Entity,
        Option<Ref<'static, Paint<C>>>,
        Option<Ref<'static, <C as Derived>::Covered>>,
        &'static mut C,
        Has<Faded>,
    ),
    (
        Or<(With<Paint<C>>, With<<C as Derived>::Covered>)>,
        Or<(With<Faded>, Changed<Paint<C>>, Changed<C>)>,
    ),
>;

/// Draws every node the kit draws `C` on that is under a fade, and every
/// one whose paint or `C` changed, in its paint or what covers it, dimmed
/// by the fades around it: only its colours, and marked as changed only
/// if one of them changes. A `C` someone else wrote is written over, and
/// a debug build warns of the first such write on each node while the kit
/// draws it.
fn derive_colours<C: Derived>(
    mut nodes: Repainted<C>,
    cover: StaticSystemParam<C::Cover>,
    fades: Fades,
    mut drawn: ResMut<Drawn<C>>,
    ticks: SystemChangeTick,
    mut unpainted: RemovedComponents<Paint<C>>,
) {
    // A node is warned of again once painted again, and nothing is kept
    // of one gone.
    for entity in unpainted.read() {
        drawn.forget(entity);
    }
    let cover = C::cover(&cover);
    let now = ticks.this_run();
    for (entity, paint, covered, mut used, faded) in &mut nodes {
        let source = match (&cover, &covered, &paint) {
            (Some(cover), Some(_), _) => cover,
            (_, _, Some(paint)) => &paint.0,
            _ => continue,
        };
        let left = if faded { fades.left(entity) } else { None };
        let left = left.unwrap_or(1.0);
        let mut changed = false;
        used.bypass_change_detection()
            .each(Some(source), |colour, painted| {
                if let Some(painted) = painted {
                    let to = dim(painted, left);
                    changed |= *colour != to;
                    *colour = to;
                }
            });
        if !changed {
            continue;
        }
        // Written since the kit last drew it, and since the node came to
        // be drawn by the kit: what the node had before its paint or its
        // cover is theirs to draw over. The outline's own layout is the
        // kit's too.
        #[cfg(debug_assertions)]
        {
            let since = latest(
                now,
                [
                    Some(drawn.at),
                    paint.as_ref().map(|p| p.added()),
                    covered.as_ref().map(|c| c.added()),
                ],
            );
            let written = used.last_changed();
            if written.is_newer_than(since, now) && Some(written) != drawn.laid_out {
                drawn.warn(entity);
            }
        }
        used.set_changed();
    }
    drawn.at = now;
}

/// Leaves a node whose paint is taken away its paint's colours, undimmed,
/// as its own: under a fade, the fade dims them from there, and puts them
/// back in full, instead of taking the colours as last drawn, dimmed, for
/// the node's own. A node the kit draws `C` on without its paint (an
/// indicator's outline) is left to the derivation.
fn unpaint<C: Derived>(
    remove: On<Remove<Paint<C>>>,
    mut nodes: Query<(&Paint<C>, &mut C), C::PaintOnly>,
) {
    let Ok((paint, mut used)) = nodes.get_mut(remove.entity) else {
        return;
    };
    let mut changed = false;
    used.bypass_change_detection()
        .each(Some(&paint.0), |colour, painted| {
            if let Some(painted) = painted {
                changed |= *colour != painted;
                *colour = painted;
            }
        });
    if changed {
        used.set_changed();
    }
}

/// What [`derive_outlines`] reads of a node: its paint, its ring, its
/// indicators, its outline.
#[derive(QueryData)]
#[query_data(mutable)]
struct Outlined {
    entity: Entity,
    paint: Option<Ref<'static, Paint<Outline>>>,
    ringed: Option<Ref<'static, Ringed>>,
    indicator: Option<Ref<'static, FocusIndicator>>,
    within: Option<Ref<'static, FocusWithinIndicator>>,
    outline: Option<Mut<'static, Outline>>,
}

/// The nodes the kit lays the outline of out: painted, ringed or
/// indicators.
type OutlineOwned = Or<(
    With<Paint<Outline>>,
    With<Ringed>,
    With<FocusIndicator>,
    With<FocusWithinIndicator>,
)>;

/// Those of them whose outline, paint, ring or indicator came or changed.
type Relaid = Or<(
    Changed<Paint<Outline>>,
    Changed<Outline>,
    Added<Ringed>,
    Added<FocusIndicator>,
    Added<FocusWithinIndicator>,
)>;

/// The nodes whose outline came, changed or went, and every node the kit
/// may lay the outline of out, to look up.
type Outlines<'w, 's> = ParamSet<
    'w,
    's,
    (
        Query<'static, 'static, Outlined, (OutlineOwned, Relaid)>,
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
/// came, changed or went, and every ring as [`FocusRing`] changes; marks
/// an outline changed whose colour the ring's coming, going or restyle
/// changes, for the colours to follow.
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
    mut again: Local<Vec<(Entity, Again)>>,
    mut commands: Commands,
) {
    let now = ticks.this_run();
    let lay = Lay {
        ring: ring.outline(),
        restyled: ring.is_changed(),
        now,
        since: drawn.laid_out.unwrap_or(drawn.at),
    };
    let (unringed, unpainted, taken, unmarked, unmarked_within) = &mut gone;
    for entity in unmarked.read().chain(unmarked_within.read()) {
        drawn.forget(entity);
    }
    for node in &mut nodes.p0() {
        lay.out(node, Again::Changed, &mut drawn, &mut commands);
    }
    again.clear();
    again.extend(unringed.read().map(|e| (e, Again::Unringed)));
    again.extend(unpainted.read().map(|e| (e, Again::Changed)));
    again.extend(taken.read().map(|e| (e, Again::Changed)));
    if lay.restyled {
        again.extend(rings.iter().map(|e| (e, Again::Restyled)));
    }
    let mut all = nodes.p1();
    for &(entity, why) in again.iter() {
        if let Ok(node) = all.get_mut(entity) {
            lay.out(node, why, &mut drawn, &mut commands);
        }
    }
    drawn.laid_out = Some(now);
}

/// Why [`derive_outlines`] lays out a node it found in no change of its
/// own: its ring went, or was restyled. Else, it changed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Again {
    Changed,
    Unringed,
    Restyled,
}

/// What [`derive_outlines`] lays outlines out by in a frame.
struct Lay {
    /// The ring, as [`FocusRing`] has it.
    ring: Outline,
    /// Whether [`FocusRing`] changed since the outlines were last laid
    /// out.
    restyled: bool,
    now: Tick,
    /// The tick the outlines were last laid out at: an outline changed
    /// since, not by the colours, was written by someone else.
    since: Tick,
}

impl Lay {
    /// Lays out `node`'s outline, found for `why`.
    fn out(
        &self,
        node: OutlinedItem,
        why: Again,
        drawn: &mut Drawn<Outline>,
        commands: &mut Commands,
    ) {
        let OutlinedItem {
            entity,
            paint,
            ringed,
            indicator,
            within,
            outline,
        } = node;
        let geometry = match (&ringed, &paint) {
            (Some(_), _) => Some((self.ring.width, self.ring.offset)),
            (None, Some(paint)) => Some((paint.0.width, paint.0.offset)),
            (None, None) => None,
        };
        if geometry.is_none() && indicator.is_none() && within.is_none() {
            // No longer the kit's: what is left of a ring that went with
            // the indicator goes too, and any other outline is the game's.
            if why == Again::Unringed && outline.is_some() {
                commands.entity(entity).try_remove::<Outline>();
            }
            return;
        }
        // Written by someone else since the kit last drew it, and since
        // it came to draw it: what the node had before its paint, its ring
        // or its indicator is theirs to replace.
        let since = latest(
            self.now,
            [
                Some(self.since),
                paint.as_ref().map(|p| p.added()),
                ringed.as_ref().map(|r| r.added()),
                indicator.as_ref().map(|i| i.added()),
                within.as_ref().map(|w| w.added()),
            ],
        );
        let written = outline.as_ref().is_some_and(|o| {
            let at = o.last_changed();
            at.is_newer_than(since, self.now) && at != drawn.at
        });
        // The colour the ring's coming, going or restyle changes.
        let recoloured = match why {
            Again::Changed => ringed.as_ref().is_some_and(|r| r.is_added()),
            Again::Unringed => true,
            Again::Restyled => true,
        };
        match (geometry, outline) {
            (Some((width, offset)), Some(mut outline)) => {
                if (outline.width, outline.offset) != (width, offset) {
                    if written {
                        drawn.warn(entity);
                    }
                    let laid = outline.bypass_change_detection();
                    laid.width = width;
                    laid.offset = offset;
                    outline.set_changed();
                } else if recoloured {
                    outline.set_changed();
                }
            }
            (Some((width, offset)), None) => {
                // Taken away by someone else: a paint or a ring brings one.
                drawn.warn(entity);
                let outline = Outline::new(width, offset, Color::NONE);
                commands.entity(entity).try_insert(outline);
            }
            (None, Some(_)) => {
                if written {
                    drawn.warn(entity);
                }
                commands.entity(entity).try_remove::<Outline>();
            }
            (None, None) => {}
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use bevy::{
        ecs::schedule::{ScheduleLabel, SingleThreadedExecutor},
        log::{
            tracing::{self, Event, Subscriber, field::Visit},
            tracing_subscriber::{Layer, layer::Context, layer::SubscriberExt, registry::Registry},
        },
        time::TimeUpdateStrategy,
    };
    use std::time::Duration;

    use super::*;
    use crate::{
        anim::{AfterFade, AnimPlugin, FadeOut},
        schedule::UiPhase,
    };

    /// Colours unalike in hue and alpha, so that one dimmed by another's
    /// share, or dimmed twice, shows.
    const RED: Color = Color::srgba(0.9, 0.1, 0.2, 0.8);
    const GREEN: Color = Color::srgba(0.1, 0.7, 0.3, 0.6);
    const BLUE: Color = Color::srgba(0.2, 0.3, 0.9, 0.9);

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
    fn faded(colour: Color, left: f32) -> Color {
        colour.with_alpha(colour.alpha() * left)
    }

    /// A white root with no paint, whose alpha tells how far its fade has
    /// gone, and a node under it painted `colour`, drawn once.
    fn painted_under_a_root(app: &mut App, colour: Color) -> (Entity, Entity) {
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
            .id();
        let node = app
            .world_mut()
            .spawn((Node::default(), paint(colour), ChildOf(root)))
            .id();
        app.update();
        (root, node)
    }

    /// A paint brings its colour component, through Bevy's requirement on
    /// the paint's type parameter: on a node that has no other that
    /// requires it, as a UI node does.
    ///
    /// Wrong answer: the requirement left out of a generic component's
    /// registration, so the paint is never drawn (ruled out by an entity
    /// with the paint alone).
    #[test]
    fn a_paint_brings_its_colour() {
        let mut app = app();
        let alone = app.world_mut().spawn(paint(RED)).id();
        app.update();
        assert_eq!(drawn(&app, alone), RED);
    }

    /// A painted node is drawn in its paint, fades from it, each colour
    /// by the fade's share of its alpha, and is drawn in its paint again
    /// once the fade is taken away.
    ///
    /// Wrong answers: a derivation that runs only when the paint changes,
    /// which leaves the node undimmed under the fade and dimmed once it is
    /// taken away (ruled out by both: the frame the fade is taken away
    /// has no paint change); and the fade dimming the painted
    /// `BackgroundColor` too, from the colour the derivation drew, so dimmed
    /// twice (ruled out by the colour exactly the root's share of the
    /// paint's).
    #[test]
    fn a_painted_node_fades_from_its_paint_and_comes_back() {
        let mut app = app();
        let (root, node) = painted_under_a_root(&mut app, RED);
        assert_eq!(drawn(&app, node), RED, "drawn in its paint");
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..5 {
            app.update();
        }
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        assert_eq!(drawn(&app, node), faded(RED, left), "as the root");
        for _ in 0..10 {
            app.update();
        }
        assert_eq!(drawn(&app, node), faded(RED, 0.0), "faded out");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(drawn(&app, node), RED, "back");
    }

    /// A paint written under a fade fades from the new paint.
    ///
    /// Wrong answer: the paint the node had as the fade began dimmed on
    /// (ruled out by the new paint's hue and alpha).
    #[test]
    fn a_paint_written_under_a_fade_fades_from_the_new_value() {
        let mut app = app();
        let (root, node) = painted_under_a_root(&mut app, RED);
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..3 {
            app.update();
        }
        app.world_mut().entity_mut(node).insert(paint(GREEN));
        app.update();
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        assert_eq!(drawn(&app, node), faded(GREEN, left));
    }

    /// A node with a raw `BackgroundColor` and no paint fades from what it
    /// has, as it did before paints, beside a painted one: the fade leaves
    /// out only the painted node's.
    ///
    /// Wrong answer: the fade leaving `BackgroundColor` out on every node
    /// once a paint of it is anywhere, or on a node beside a painted one
    /// (ruled out by the raw node dimmed beside the painted, and back).
    #[test]
    fn a_raw_coloured_node_still_fades_beside_a_painted_one() {
        let mut app = app();
        let (root, painted) = painted_under_a_root(&mut app, RED);
        let raw = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(BLUE), ChildOf(root)))
            .id();
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..4 {
            app.update();
        }
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        assert_eq!(drawn(&app, raw), faded(BLUE, left), "raw");
        assert_eq!(drawn(&app, painted), faded(RED, left), "painted");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(drawn(&app, raw), BLUE, "raw, back");
        assert_eq!(drawn(&app, painted), RED, "painted, back");
    }

    /// The colour the game writes over every `BackgroundColor`, in
    /// `Update` and in `Last` before the paint is drawn, if any.
    #[derive(Resource, Clone, Copy, Default)]
    struct Overwrite {
        update: Option<Color>,
        last: Option<Color>,
    }

    fn overwrite<const LAST: bool>(over: Res<Overwrite>, mut colours: Query<&mut BackgroundColor>) {
        if let Some(colour) = if LAST { over.last } else { over.update } {
            for mut background in &mut colours {
                background.0 = colour;
            }
        }
    }

    /// The messages logged at the warning level on this thread, while it
    /// listens.
    #[derive(Clone, Copy, Default)]
    pub(crate) struct Warnings;

    std::thread_local! {
        static HEARD: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    }

    /// Hears every thread's warnings, for the one that logs each to keep
    /// if it listens: one subscriber for the whole run, so that what a
    /// callsite is listened for, which tracing keeps for every thread, is
    /// never worked out without it.
    struct Listener;

    impl<S: Subscriber> Layer<S> for Listener {
        fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
            struct Message<'a>(&'a mut String);
            impl Visit for Message<'_> {
                fn record_debug(&mut self, _: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                    self.0.push_str(&format!("{value:?}"));
                }
            }
            if *event.metadata().level() == tracing::Level::WARN {
                HEARD.with_borrow_mut(|heard| {
                    if let Some(heard) = heard {
                        let mut message = String::new();
                        event.record(&mut Message(&mut message));
                        heard.push(message);
                    }
                });
            }
        }
    }

    impl Warnings {
        /// Runs a frame, and gives what it warned of on this thread.
        pub(crate) fn in_a_frame(&self, app: &mut App) -> Vec<String> {
            static LISTENING: std::sync::Once = std::sync::Once::new();
            LISTENING.call_once(|| {
                let subscriber = Registry::default().with(Listener);
                tracing::subscriber::set_global_default(subscriber)
                    .expect("no other subscriber in the tests");
            });
            HEARD.set(Some(Vec::new()));
            app.update();
            HEARD.take().unwrap_or_default()
        }
    }

    /// A game's write to a painted node's `BackgroundColor`, from
    /// `Update` or from `Last` before the paint is drawn, is undone in its
    /// frame, and a debug build warns of the first, naming the node and
    /// the paint to write instead. A node with no paint keeps the write.
    ///
    /// Wrong answers: a derivation that writes only when the paint
    /// changes, last writer winning (ruled out by the painted node in its
    /// paint in each frame of a write); one run before `Last` (ruled out
    /// by the write in `Last` undone); one that takes over every
    /// `BackgroundColor` (ruled out by the raw node keeping the write); a
    /// warning as the paint brings its colour, which no one wrote (none
    /// in the frame the node is spawned), and one in every frame of the
    /// game's writes (one, in the first).
    #[test]
    fn a_write_to_a_painted_colour_is_undone_in_its_frame() {
        let mut app = app();
        single_threaded(&mut app);
        app.init_resource::<Overwrite>()
            .add_systems(Update, overwrite::<false>)
            .add_systems(Last, overwrite::<true>.before(UiPhase::FinalPaint));
        let warnings = Warnings;
        let painted = app.world_mut().spawn((Node::default(), paint(RED))).id();
        let raw = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(BLUE)))
            .id();
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        assert_eq!(drawn(&app, painted), RED);

        app.insert_resource(Overwrite {
            update: Some(GREEN),
            last: None,
        });
        let first = warnings.in_a_frame(&mut app);
        assert_eq!(drawn(&app, painted), RED, "undone");
        assert_eq!(drawn(&app, raw), GREEN, "kept");
        #[cfg(debug_assertions)]
        {
            assert_eq!(first.len(), 1, "{first:?}");
            assert!(first[0].contains(&format!("{painted}")), "{first:?}");
            assert!(first[0].contains("Paint<BackgroundColor>"), "{first:?}");
        }
        #[cfg(not(debug_assertions))]
        assert_eq!(first, Vec::<String>::new());

        app.insert_resource(Overwrite {
            update: None,
            last: Some(BLUE),
        });
        let again = warnings.in_a_frame(&mut app);
        assert_eq!(drawn(&app, painted), RED, "undone in Last");
        assert_eq!(drawn(&app, raw), BLUE, "kept, from Last");
        assert_eq!(again, Vec::<String>::new(), "once");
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
        let mut app = app();
        let (root, node) = painted_under_a_root(&mut app, RED);
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..4 {
            app.update();
        }
        let alone = app
            .world_mut()
            .entity_mut(node)
            .clone_and_spawn_with_opt_out(|builder| {
                builder.deny::<ChildOf>();
            });
        let beside = app.world_mut().entity_mut(node).clone_and_spawn();
        app.update();
        assert_eq!(app.world().get(alone), Some(&paint(RED)), "the paint");
        assert_eq!(drawn(&app, alone), RED, "alone: in full");
        let left = drawn(&app, root).alpha();
        assert_eq!(drawn(&app, node), faded(RED, left), "the node");
        assert_eq!(drawn(&app, beside), faded(RED, left), "beside");
    }

    /// `Paint<C>` requires `C`, so a clone that denies `BackgroundColor`
    /// denies its paint too, as Bevy's `deny` does what requires what it
    /// denies: the copy has neither. (Bevy's `Node` requires
    /// `BackgroundColor` as well, so the copy is no node either.)
    ///
    /// Wrong answer: the paint bringing its colour by a hook, so the copy
    /// has the paint and is drawn in it again (ruled out by no paint on
    /// the copy, which has the rest of the node: its name).
    #[test]
    fn a_clone_that_denies_the_colour_copies_no_paint() {
        let mut app = app();
        let node = app
            .world_mut()
            .spawn((Node::default(), paint(RED), Name::new("painted")))
            .id();
        app.update();
        let copy = app
            .world_mut()
            .entity_mut(node)
            .clone_and_spawn_with_opt_out(|builder| {
                builder.deny::<BackgroundColor>();
            });
        app.update();
        let copy = app.world().entity(copy);
        assert_eq!(copy.get::<Name>().map(Name::as_str), Some("painted"));
        assert!(!copy.contains::<Paint<BackgroundColor>>(), "no paint");
        assert!(!copy.contains::<BackgroundColor>(), "no colour");
        assert!(!copy.contains::<Node>(), "no node, which requires it");
    }

    /// Taking a paint away under a fade leaves the node its paint, as a
    /// colour of its own, which the fade dims once from there: in full
    /// once the fade is taken away. A painted sibling that keeps its paint
    /// is the control.
    ///
    /// Wrong answer: the node left the colour as last drawn, dimmed, which
    /// the fade then takes for the node's own, so dims twice and puts back
    /// dimmed for good (ruled out by the node exactly the root's share of
    /// the paint under the fade, and the paint in full after it): #61's
    /// defect, which the ADR rejects.
    #[test]
    fn a_paint_taken_away_under_a_fade_fades_once_and_comes_back_in_full() {
        let mut app = app();
        let (root, node) = painted_under_a_root(&mut app, RED);
        let kept = app
            .world_mut()
            .spawn((Node::default(), paint(GREEN), ChildOf(root)))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..3 {
            app.update();
        }
        app.world_mut()
            .entity_mut(node)
            .remove::<Paint<BackgroundColor>>();
        app.update();
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        assert_eq!(drawn(&app, node), faded(RED, left), "dimmed once");
        assert_eq!(drawn(&app, kept), faded(GREEN, left), "the control");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(drawn(&app, node), RED, "back in full");
        assert_eq!(drawn(&app, kept), GREEN, "the control, back");
    }

    /// Taking a paint away marks the colour as written only if handing
    /// the paint's colours back changes it: off a fade it is the paint
    /// already, and under one it was dimmed.
    ///
    /// Wrong answers: the colour marked as written whatever it was (ruled
    /// out by the node off the fade), and never (by the one under it).
    #[test]
    fn a_paint_taken_away_marks_its_colour_only_if_it_changes() {
        let mut app = app();
        let (root, under) = painted_under_a_root(&mut app, RED);
        let off = app.world_mut().spawn((Node::default(), paint(GREEN))).id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..3 {
            app.update();
        }
        let written = |app: &mut App, node: Entity| {
            let before = app.world_mut().increment_change_tick();
            app.world_mut()
                .entity_mut(node)
                .remove::<Paint<BackgroundColor>>();
            let now = app.world().read_change_tick();
            let colour = app
                .world()
                .entity(node)
                .get_ref::<BackgroundColor>()
                .unwrap();
            colour.last_changed().is_newer_than(before, now)
        };
        assert!(!written(&mut app, off), "off the fade: no change");
        assert!(written(&mut app, under), "under the fade: undimmed");
        assert_eq!(drawn(&app, under), RED);
    }

    /// A paint put on a node whose own colour the kit wrote just before,
    /// the fade dimming it, or putting it back as the fade went, is drawn
    /// and nothing is warned of: no one wrote over a paint. Over a whole
    /// fade, nothing is.
    ///
    /// Wrong answer: any write since the derivation last ran taken for
    /// someone else's, so the fade's own dimming of a raw colour, made
    /// after the derivation in the frame before, warned of (ruled out by
    /// no warning in the frame each paint comes).
    #[test]
    fn a_paint_put_on_a_colour_the_fade_wrote_is_drawn_without_a_warning() {
        let mut app = app();
        single_threaded(&mut app);
        let warnings = Warnings;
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
        for _ in 0..3 {
            assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        }
        app.world_mut().entity_mut(under).insert(paint(RED));
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new(), "under");
        let left = drawn(&app, root).alpha();
        assert!(0.0 < left && left < 1.0, "fading: {left}");
        assert_eq!(drawn(&app, under), faded(RED, left));
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        assert_eq!(drawn(&app, under), RED);
        assert_eq!(drawn(&app, after), BLUE, "put back");
        app.world_mut().entity_mut(after).insert(paint(RED));
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new(), "after");
        assert_eq!(drawn(&app, after), RED);
    }

    /// A write to a node's colour after its paint came, in the frame it
    /// came, is someone else's over the paint: undone, and warned of.
    ///
    /// Wrong answer: every write in the frame a paint comes taken for one
    /// made before it (ruled out by the warning).
    #[test]
    fn a_write_after_the_paint_came_in_its_frame_is_warned_of() {
        let mut app = app();
        single_threaded(&mut app);
        app.init_resource::<Overwrite>()
            .add_systems(Update, overwrite::<false>);
        let warnings = Warnings;
        let node = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(BLUE)))
            .id();
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        app.world_mut().entity_mut(node).insert(paint(RED));
        app.insert_resource(Overwrite {
            update: Some(GREEN),
            last: None,
        });
        let found = warnings.in_a_frame(&mut app);
        assert_eq!(drawn(&app, node), RED, "undone");
        #[cfg(debug_assertions)]
        assert_eq!(found.len(), 1, "{found:?}");
        #[cfg(not(debug_assertions))]
        assert_eq!(found, Vec::<String>::new());
    }

    /// A write to a painted colour made in `Last` after the paint is drawn
    /// is drawn for that frame, and undone in the next, which warns of it.
    ///
    /// Wrong answer: a derivation that goes over only the nodes whose
    /// paint changed (ruled out by the paint in the next frame).
    #[test]
    fn a_write_after_the_paint_is_drawn_is_undone_in_the_next_frame() {
        let mut app = app();
        single_threaded(&mut app);
        app.init_resource::<Overwrite>()
            .add_systems(Last, overwrite::<true>.after(UiPhase::FinalPaint));
        let warnings = Warnings;
        let node = app.world_mut().spawn((Node::default(), paint(RED))).id();
        app.update();
        app.insert_resource(Overwrite {
            update: None,
            last: Some(GREEN),
        });
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        assert_eq!(drawn(&app, node), GREEN, "drawn for a frame");
        app.insert_resource(Overwrite::default());
        let next = warnings.in_a_frame(&mut app);
        assert_eq!(drawn(&app, node), RED, "undone");
        #[cfg(debug_assertions)]
        assert_eq!(next.len(), 1, "{next:?}");
        #[cfg(not(debug_assertions))]
        assert_eq!(next, Vec::<String>::new());
    }

    /// A painted node under two fades takes the share of both, then of the
    /// one left, then none: as a white raw node between them shows.
    ///
    /// Wrong answer: the nearest fade's share alone (ruled out by both
    /// fades under way, of unlike lengths).
    #[test]
    fn a_painted_node_under_two_fades_takes_both_shares() {
        let mut app = app();
        let (root, mid) = {
            let root = app
                .world_mut()
                .spawn((Node::default(), BackgroundColor(Color::WHITE)))
                .id();
            let mid = app
                .world_mut()
                .spawn((
                    Node::default(),
                    BackgroundColor(Color::WHITE),
                    ChildOf(root),
                ))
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
        let mut app = app();
        single_threaded(&mut app);
        app.init_resource::<Overwrite>()
            .add_systems(Update, overwrite::<false>);
        let warnings = Warnings;
        let node = app.world_mut().spawn((Node::default(), paint(RED))).id();
        app.update();
        let write = Overwrite {
            update: Some(GREEN),
            last: None,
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
    }

    /// A paint is reflected, as every component of the kit's: an
    /// inspector or a scene sees what a node is painted, not only what it
    /// is drawn in.
    #[test]
    fn a_paint_is_reflected() {
        let app = app();
        let registry = app.world().resource::<AppTypeRegistry>().read();
        let paint = registry
            .get(std::any::TypeId::of::<Paint<BackgroundColor>>())
            .expect("registered");
        assert!(paint.data::<ReflectComponent>().is_some());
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
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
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
    /// paint as an outline of its own, which the fade dims once from
    /// there, and puts back in full; while an indicator, whose outline is
    /// the kit's painted or not, has none once its paint goes. Neither
    /// warns.
    ///
    /// Wrong answers: the outline left as last drawn, dimmed, which the
    /// fade dims again and puts back dimmed (ruled out by the plain node's
    /// gold exactly the share of the paint, and in full after); the paint
    /// handed back on the indicator too, as the node's own (ruled out by
    /// none on it); and that hand-back taken for someone else's write as
    /// the indicator's outline is taken off (ruled out by no warning).
    #[test]
    fn a_paint_taken_away_under_a_fade_leaves_a_plain_node_its_outline_and_an_indicator_none() {
        let mut app = outline_app();
        single_threaded(&mut app);
        let warnings = Warnings;
        let root = app
            .world_mut()
            .spawn((Node::default(), BackgroundColor(Color::WHITE)))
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
        let dimmed = Outline {
            color: faded(gold().color, left),
            ..gold()
        };
        assert_eq!(outline(&app, plain), Some(dimmed), "dimmed once");
        assert_eq!(outline(&app, indicator), None, "the indicator");
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        warned.extend(warnings.in_a_frame(&mut app));
        assert_eq!(outline(&app, plain), Some(gold()), "back in full");
        assert_eq!(outline(&app, indicator), None, "the indicator, after");
        assert_eq!(warned, Vec::<String>::new());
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
        let mut app = outline_app();
        single_threaded(&mut app);
        let warnings = Warnings;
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
    /// it (ruled out by the width's warning).
    #[test]
    fn a_write_to_one_field_of_a_painted_outline_is_warned_of() {
        for colour in [true, false] {
            let mut app = outline_app();
            single_threaded(&mut app);
            app.insert_resource(FieldWrite(None))
                .add_systems(Last, write_a_field::<true>.before(UiPhase::FinalPaint));
            app.add_systems(
                PostUpdate,
                write_a_field::<false>.in_set(UiPhase::AfterLayout),
            );
            let warnings = Warnings;
            let node = app.world_mut().spawn((Node::default(), Paint(gold()))).id();
            app.update();
            app.insert_resource(FieldWrite(Some(colour)));
            let mut warned = Vec::new();
            for frame in 0..3 {
                warned.extend(warnings.in_a_frame(&mut app));
                if colour || frame > 0 {
                    assert_eq!(outline(&app, node), Some(gold()), "{colour} {frame}");
                }
            }
            assert_eq!(laid_out(&app, node), (6.0, 4.0), "{colour}");
            let expected = if cfg!(debug_assertions) { 1 } else { 0 };
            assert_eq!(warned.len(), expected, "{colour}: {warned:?}");
        }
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
    /// without a warning; a ringed indicator stays ringed.
    ///
    /// Wrong answers: the copied paint drawn over the node's own (ruled out
    /// by the blue paint drawn); the node's raw outline kept over the paint
    /// it was given (ruled out by the gold drawn); and that outline taken
    /// for someone else's write over the paint (ruled out by no warning).
    #[test]
    fn a_keep_clone_leaves_a_node_its_own_paint_and_draws_the_one_it_gives() {
        let mut app = outline_app();
        single_threaded(&mut app);
        let warnings = Warnings;
        let node = app.world_mut().spawn((Node::default(), Paint(gold()))).id();
        let painted = app.world_mut().spawn((Node::default(), Paint(blue()))).id();
        let raw = app.world_mut().spawn((Node::default(), blue())).id();
        app.update();
        for target in [painted, raw] {
            crate::hold::How::Keep.clone::<()>(app.world_mut(), node, target);
        }
        assert_eq!(warnings.in_a_frame(&mut app), Vec::<String>::new());
        assert_eq!(outline(&app, painted), Some(blue()), "its own paint");
        assert_eq!(outline(&app, raw), Some(gold()), "the paint given");
        assert_eq!(laid_out(&app, raw), (6.0, 4.0), "laid out so");
    }

    /// Runs `Update`, `PostUpdate` and `Last` on this thread, which the
    /// warnings are listened for on.
    pub(crate) fn single_threaded(app: &mut App) {
        for label in [Update.intern(), PostUpdate.intern(), Last.intern()] {
            app.edit_schedule(label, |schedule| {
                schedule.set_executor(SingleThreadedExecutor::new());
            });
        }
    }
}
