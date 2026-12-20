//! The used layer: the colour components Bevy draws a painted node in,
//! worked out from its [`Paint`] and the fades around it, by the kit and
//! no one else (the ADR *The kit owns the used layer*).
//!
//! For a node and a colour component `C` it has a [`Paint`] of, each
//! colour of the used `C` is the paint's, with the share of its alpha the
//! fades around the node leave it (all of it with no fade). Only the
//! colours are written. Nothing the node had is read, so there is nothing
//! to put back.
//!
//! The derivation runs in [`UiPhase::FinalPaint`], after everything that
//! spawns, moves or colours nodes in `Update` and `PostUpdate`, as the
//! fade does: Bevy reads colours only to draw them. It goes over the
//! painted nodes under a fade, every frame, and those whose paint or `C`
//! changed. A node no fade covers any more is still marked as faded as it
//! goes, before the fade lets go of it, so it is drawn in its paint in
//! that frame.
//!
//! Each paintable component has a system of its own, in [`Derive`]: they
//! write no component in common, so they run side by side.

use std::marker::PhantomData;

#[cfg(debug_assertions)]
use bevy::ecs::entity::EntityHashSet;
use bevy::{
    ecs::{change_detection::Tick, system::SystemChangeTick},
    prelude::*,
};

use crate::anim::{Faded, Fades};
use crate::paint::{Paint, Paintable, sealed::dim};
use crate::schedule::UiPhase;

/// The components the kit derives, each paintable and drawn from its
/// paint: a component is made paintable here, by naming it, which
/// registers its derivation with it.
macro_rules! derived {
    ($($component:ty),+ $(,)?) => {
        $(impl Paintable for $component {})+

        fn derive_each(app: &mut App) {
            $(paintable::<$component>(app);)+
        }
    };
}

derived!(BackgroundColor);

/// The derivation of every painted node's used colours, in each frame's
/// [`UiPhase::FinalPaint`]. Part of
/// [`HeadlessUiPlugin`](crate::HeadlessUiPlugin) and of
/// [`AnimPlugin`](crate::anim::AnimPlugin), whose fade leaves painted
/// colours to it: added more than once, it sets up once.
pub(crate) struct UsedPlugin;

impl Plugin for UsedPlugin {
    fn build(&self, app: &mut App) {
        // While a plugin builds it isn't counted as added yet, so this
        // finds only an earlier one.
        if app.is_plugin_added::<UsedPlugin>() {
            return;
        }
        crate::schedule::add_phases(app);
        app.configure_sets(Last, Derive.in_set(UiPhase::FinalPaint));
        derive_each(app);
    }

    fn is_unique(&self) -> bool {
        false
    }
}

/// The systems that write the used colours of painted nodes, in
/// [`UiPhase::FinalPaint`]. The fade runs after them, so a node no fade
/// covers any more is still marked as faded as they go over it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Derive;

/// Makes `C` drawn from its paint: its paint reflected, its derivation in
/// [`Derive`], and its colours left to a node as its paint is taken away.
fn paintable<C: Paintable>(app: &mut App) {
    app.register_type::<Paint<C>>()
        .init_resource::<Drawn<C>>()
        .add_observer(unpaint::<C>)
        .add_systems(Last, derive_colours::<C>.in_set(Derive));
}

/// The tick the kit last drew `C` at, on any node. Every system of the
/// kit's that writes a painted node's `C` is in [`Derive`] and stamps it
/// as it runs (the fade leaves painted colours out), so a `C` changed
/// since, and since its paint came, was written by someone else: that is
/// what the derivation warns of.
#[derive(Resource)]
struct Drawn<C> {
    at: Tick,
    of: PhantomData<fn() -> C>,
}

impl<C> Default for Drawn<C> {
    fn default() -> Self {
        Drawn {
            at: Tick::new(0),
            of: PhantomData,
        }
    }
}

/// The painted nodes the derivation goes over in a frame: under a fade,
/// or with their paint or `C` changed. Each with its paint, its `C` and
/// whether it is under a fade.
type Repainted<'w, 's, C> = Query<
    'w,
    's,
    (Entity, Ref<'static, Paint<C>>, &'static mut C, Has<Faded>),
    Or<(With<Faded>, Changed<Paint<C>>, Changed<C>)>,
>;

/// Draws every painted node under a fade, and every one whose paint or
/// `C` changed, in its paint, dimmed by the fades around it: only its
/// colours, and marked as changed only if one of them changes. A `C`
/// someone else wrote is written over, and a debug build warns of the
/// first such write on each node while it has its paint.
fn derive_colours<C: Paintable>(
    mut nodes: Repainted<C>,
    fades: Fades,
    mut drawn: ResMut<Drawn<C>>,
    ticks: SystemChangeTick,
    #[cfg(debug_assertions)] mut warned: Local<EntityHashSet>,
    #[cfg(debug_assertions)] mut unpainted: RemovedComponents<Paint<C>>,
) {
    // A node is warned of again once painted again, and nothing is kept
    // of one gone.
    #[cfg(debug_assertions)]
    for entity in unpainted.read() {
        warned.remove(&entity);
    }
    for (entity, paint, mut used, faded) in &mut nodes {
        let left = if faded { fades.left(entity) } else { None };
        let left = left.unwrap_or(1.0);
        let mut changed = false;
        used.bypass_change_detection()
            .each(Some(&paint.0), |colour, painted| {
                if let Some(painted) = painted {
                    let to = dim(painted, left);
                    changed |= *colour != to;
                    *colour = to;
                }
            });
        if !changed {
            continue;
        }
        // Written since the kit last drew it, and since its paint came:
        // what the node had before its paint is the paint's to draw over.
        #[cfg(debug_assertions)]
        {
            let since = if paint.is_added_after(drawn.at) {
                paint.added()
            } else {
                drawn.at
            };
            if used.is_changed_after(since) && warned.insert(entity) {
                warn!(
                    "{entity}: its {name} was written, but the kit draws it from \
                     its Paint<{name}>: write that instead",
                    name = ShortName::of::<C>(),
                );
            }
        }
        used.set_changed();
    }
    drawn.at = ticks.this_run();
}

/// Leaves a node whose paint is taken away its paint's colours, undimmed,
/// as its own: under a fade, the fade dims them from there, and puts them
/// back in full, instead of taking the colours as last drawn, dimmed, for
/// the node's own.
fn unpaint<C: Paintable>(remove: On<Remove<Paint<C>>>, mut nodes: Query<(&Paint<C>, &mut C)>) {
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

#[cfg(test)]
mod tests {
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

    /// Runs `Update` and `Last` on this thread, which the warnings are
    /// listened for on.
    fn single_threaded(app: &mut App) {
        for label in [Update.intern(), Last.intern()] {
            app.edit_schedule(label, |schedule| {
                schedule.set_executor(SingleThreadedExecutor::new());
            });
        }
    }
}
