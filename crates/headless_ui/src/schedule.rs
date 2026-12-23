//! When the kits' systems run: the [`UiPhase`]s of a frame, and the
//! frames themselves, which every animation of the kits asks for while it
//! moves ([`NextFrame`]).
//!
//! Every system of every kit is, in each schedule it runs in, in exactly
//! one phase, one of that schedule's (the release of focus under a fade
//! runs in two), and the kits order phases, not pairs of systems. What a
//! system reads and writes decides its phase:
//!
//! - nothing layout or visibility propagation reads is written after
//!   [`UiPhase::FocusRings`], except past change detection, as
//!   [`ImageRedraw`](crate::redraw::ImageRedraw) does, or to derive the
//!   outline in [`UiPhase::BeforeLayout`]; after layout, write only what
//!   is drawn or read by the accessibility tree;
//! - a pass that needs the last word goes at a schedule boundary;
//! - each field has one owner, which writes it only on a real change;
//! - invariants are kept in structure (relationships, required components,
//!   children), not patched up by systems.
//!
//! A game orders its own systems against the phases. One that changes a
//! kit's widget from code (a carousel's page, a dropdown's choice, options
//! or open state, a control disabled) goes before [`UiPhase::Parts`], where
//! the kits' widgets and their headless parts take it up, so it shows in
//! that frame. One that reads what the kits did in the frame (a look, a
//! label, a [`ContentInk`](crate::paint::ContentInk)) goes after
//! [`UiPhase::Looks`]. One that moves text into or out of a kit's widget,
//! or gives or takes away [`OwnTextColor`](crate::paint::OwnTextColor),
//! goes before [`UiPhase::Looks`], where the kit settles the text's ink, so
//! it shows in that frame. One that spawns, despawns or moves a kit's widgets
//! or their parts in `PostUpdate` (a carousel's pages, a skinned widget)
//! goes before [`UiPhase::Structure`], where the kits take up the tree.
//! One that writes what layout reads in `PostUpdate`, a node's
//! `Paint<Outline>` among it, goes before Bevy's layout
//! (`UiSystems::Layout`), as Bevy has it. One that colours nodes in `Last`
//! goes before [`UiPhase::FinalPaint`]. A system ordered against none of them may run
//! on either side of any phase of its schedule, from frame to frame.

use bevy::{
    a11y::AccessibilitySystems,
    camera::visibility::VisibilitySystems,
    ecs::{
        message::{MessageRegistry, MessageUpdateSystems, ShouldUpdateMessages},
        schedule::{InternedScheduleLabel, ScheduleLabel},
        system::SystemParam,
    },
    input::InputSystems,
    input_focus::InputFocusSystems,
    picking::PickingSystems,
    prelude::*,
    ui::UiSystems,
    ui_widgets::MenuFocusSystem,
    window::RequestRedraw,
};

/// The phases of a frame the kits' systems run in, in the order they run.
/// Layout (Bevy's `ui_layout_system`) comes between
/// [`BeforeLayout`](UiPhase::BeforeLayout) and
/// [`AfterLayout`](UiPhase::AfterLayout), and render extraction after
/// [`FinalPaint`](UiPhase::FinalPaint).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UiPhase {
    /// In `PreUpdate`, before Bevy's picking and focus dispatch send this
    /// frame's pointer events and keys, whose observers read kit state,
    /// and before picking copies the hovered widget's cursor to the
    /// window (`PickingSystems::Last`): lost drags and swipes are
    /// forgotten, focus under a fade or on a carousel's page off the keys
    /// is let go, and the game's writes to a cursor held at "not allowed"
    /// (a widget that looks disabled) are held back.
    Ready,
    /// In `PreUpdate`, between picking's hover maps and the pointer events
    /// it sends from them (both in `PickingSystems::Hover`): what each
    /// pointer is about to press or lift on is known, and no observer has
    /// heard of it yet. A control another button than a pointer's primary
    /// is about to press or lift on is held off for the frame, so the
    /// event does nothing to it.
    Hovered,
    /// In `PreUpdate`, after picking and focus dispatch: what they and the
    /// window sent is read into kit state. Drags and swipes end, flings
    /// are caught, the window's size class is followed.
    Input,
    /// The kits' first phase in `Update`: kit widgets and their headless
    /// parts agree, and the parts check and lock what they say
    /// (`Checked`, `InteractionDisabled`), which the states follow. A
    /// game's change to a widget goes before it.
    Parts,
    /// In `Update`: quick taps settle, and every
    /// [`VisualState`](crate::interaction::VisualState) is worked out.
    VisualStates,
    /// In `Update`: what widgets do. Popups open and close, carousels
    /// move, scrolls fling, fades tick, labels and displays show their
    /// values.
    Behaviour,
    /// The kits' last phase in `Update`: how widgets show what they now
    /// are. Skins ease, content is painted, the palette's shared parts are
    /// lit, and controls are named to screen readers. Nothing orders it
    /// against a game's own `Update` systems: one that reads the looks
    /// goes after it.
    Looks,
    /// In `PostUpdate`, before the UI is prepared and stacked
    /// (`UiSystems::Stack`, which picking and drawing go by) and visibility
    /// propagated: the tree and layout inputs. Nodes are spawned,
    /// despawned and reparented, skins dressed, pages and popups placed
    /// (from the last layout), the text scale and the safe area applied.
    Structure,
    /// In `PostUpdate`, after Bevy's menus put focus on what they open and
    /// before the frame's focus events and layout: focus that can't stay
    /// where it is (under a fade, on a carousel's page off the keys) is let
    /// go, and then the focus rings (outlines, which layout reads) are
    /// drawn. Bevy's `menu_on_lose_focus` and tab lists'
    /// `update_tablist_derived_state` read the focus too, but are in no
    /// set this can be ordered against: they may see focus let go here a
    /// frame late.
    FocusRings,
    /// In `PostUpdate`, in Bevy's [`UiSystems::Layout`] just before layout
    /// reads the nodes (`ui_layout_system`), so after every system ordered
    /// before layout: the last word over what layout reads that the kit
    /// derives. Outlines are laid out from their paint or their focus
    /// ring, over anyone else's write to them.
    BeforeLayout,
    /// In `PostUpdate`, after layout and what Bevy works out from it
    /// (`UiSystems::PostLayout`: clipping, text, the accessibility nodes'
    /// labels and bounds), and before the accessibility tree is built:
    /// writes only for drawing or the accessibility tree, past layout's
    /// change detection, with the last word over Bevy's. Pattern layers are
    /// cut and fitted to their laid-out nodes, and a node held hidden from
    /// screen readers (marked
    /// [`HiddenFromScreenReaders`](crate::a11y::HiddenFromScreenReaders),
    /// under a fade, or on a carousel page off the keys) that someone
    /// showed is hidden again.
    AfterLayout,
    /// In `Last`: painted nodes drawn in their
    /// [`Paint`](crate::paint::Paint), and focus rings in the ring's, dimmed
    /// under a fade, over anyone else's write to what the kit draws; and
    /// the fades, which work out each node's share of them before those
    /// colours are drawn, hold back a node's `Pickable` and let go of what
    /// no fade covers any more, after everything
    /// `Update` and `PostUpdate` spawn, move or colour: what a fade dims
    /// is dimmed in the frame
    /// that draws it, however late in it a node came under the fade or was
    /// given a colour. Bevy's UI and text read those colours only to draw
    /// them, so dimming them last costs no frame. A
    /// system that reads one under a fade after `Update`, as bevy_feathers'
    /// themed icons read their `TextColor` in `PostUpdate`, gets it as it
    /// stands then: as the fade dimmed it the frame before, or undimmed if
    /// it was written since.
    FinalPaint,
}

impl UiPhase {
    /// Every phase, in the order they run.
    pub const ALL: [UiPhase; 12] = [
        UiPhase::Ready,
        UiPhase::Hovered,
        UiPhase::Input,
        UiPhase::Parts,
        UiPhase::VisualStates,
        UiPhase::Behaviour,
        UiPhase::Looks,
        UiPhase::Structure,
        UiPhase::FocusRings,
        UiPhase::BeforeLayout,
        UiPhase::AfterLayout,
        UiPhase::FinalPaint,
    ];

    /// The schedule the phase is configured in: in any other it orders
    /// nothing. A phase added here must go in [`UiPhase::ALL`] too.
    pub fn schedule(self) -> InternedScheduleLabel {
        use UiPhase::*;
        match self {
            Ready | Hovered | Input => PreUpdate.intern(),
            Parts | VisualStates | Behaviour | Looks => Update.intern(),
            Structure | FocusRings | BeforeLayout | AfterLayout => PostUpdate.intern(),
            FinalPaint => Last.intern(),
        }
    }
}

/// What an animation of the kits asks for the next frame with: Bevy's
/// [`RequestRedraw`], for which a reactive app (`WinitSettings` in
/// `UpdateMode::Reactive`, as an idle game paces itself) runs the next
/// frame at once, without input and before its wait is over.
///
/// Whatever moves on its own, by the clock rather than by input (a fade,
/// a fling, an edge's glow fading, a carousel's spring, a skin's ease),
/// asks for the next frame in every frame after which it is still on its
/// way, and in no other: not once it has drawn its end, nor while it waits
/// on a finger, which wakes the app itself. So an app that only runs when
/// asked draws every animation to its end, and a settled screen lets it
/// sleep. A game's pacing that picks a frame rate goes by the same
/// requests: while one comes each frame, something is moving.
///
/// The system that moves an animation asks, after moving it for the
/// frame, in the phase it moves it in, and no later than
/// [`UiPhase::FinalPaint`]: a request read after that (a game's pacing in
/// `Last`) is there to read.
///
///
/// It is also the clock the animation moves by ([`NextFrame::step`]): the
/// real one, `Time<Real>`. The kits' UI is not the game: it moves while a
/// game pauses its own clock (`Time<Virtual>`) under a pause menu, or
/// slows it.
///
/// A system takes one `NextFrame`, takes its [`step`](NextFrame::step),
/// and calls [`ask_if`](NextFrame::ask_if) once in every run, for all it
/// moves.
#[derive(SystemParam)]
pub struct NextFrame<'w, 's> {
    time: Res<'w, Time<Real>>,
    redraw: MessageWriter<'w, RequestRedraw>,
    /// Whether the system asked for this frame.
    asked: Local<'s, bool>,
}

/// The longest a motion moves in the frame that sets it off: a frame of a
/// 60 Hz display.
pub const FIRST_STEP: f32 = 1.0 / 60.0;

impl NextFrame<'_, '_> {
    /// How long what the system moves moves on by in this frame, in
    /// seconds: the time since the frame before, by the real clock, while
    /// the system asked for this frame. Otherwise nothing it moves was on
    /// its way before this frame, and what moves now was set off in it (a
    /// finger lifted, a page turned), so at most [`FIRST_STEP`]: the time
    /// since the frame before may be all the time the app slept, which is
    /// not the motion's.
    pub fn step(&self) -> f32 {
        let since = self.time.delta_secs();
        if *self.asked {
            since
        } else {
            since.min(FIRST_STEP)
        }
    }

    /// Asks for the next frame if what the system moves is `moving`: still
    /// on its way after this frame. Call it once in every run of the
    /// system, for all it moves: it is also how [`step`](Self::step)
    /// knows the next frame was asked for.
    pub fn ask_if(&mut self, moving: bool) {
        *self.asked = moving;
        if moving {
            self.redraw.write(RequestRedraw);
        }
    }
}

/// Configures the phases, and registers the [`RequestRedraw`] a
/// [`NextFrame`] writes, so the kits need no `WindowPlugin` to run. Every
/// public plugin of headless_ui adds it, so any of them alone has its
/// systems' phases ordered and its animations' requests registered; added
/// more than once, it configures once.
pub(crate) struct PhasesPlugin;

impl Plugin for PhasesPlugin {
    fn build(&self, app: &mut App) {
        use UiPhase::*;
        app.add_message::<RequestRedraw>()
            .add_systems(First, age_requests.before(MessageUpdateSystems))
            .configure_sets(
                PreUpdate,
                (
                    Ready
                        .after(InputSystems)
                        .before(PickingSystems::Hover)
                        .before(PickingSystems::Last)
                        .before(InputFocusSystems::Dispatch),
                    Hovered
                        .after(bevy::picking::hover::generate_hovermap)
                        .before(bevy::picking::events::pointer_events),
                    Input
                        .after(PickingSystems::Last)
                        .after(InputFocusSystems::Dispatch),
                )
                    .chain(),
            )
            .configure_sets(Update, (Parts, VisualStates, Behaviour, Looks).chain())
            .configure_sets(
                PostUpdate,
                (
                    // Bevy orders its UI stack, which picking and drawing go
                    // by, against none of its other sets: before it, a node
                    // spawned here is picked and drawn in this frame.
                    Structure
                        .before(UiSystems::Prepare)
                        .before(UiSystems::Stack)
                        .before(VisibilitySystems::VisibilityPropagate),
                    FocusRings
                        .after(MenuFocusSystem)
                        .before(InputFocusSystems::FocusChangeEvents)
                        .before(UiSystems::Layout),
                    BeforeLayout
                        .in_set(UiSystems::Layout)
                        .before(bevy::ui::ui_layout_system),
                    AfterLayout
                        .after(UiSystems::Layout)
                        .after(UiSystems::PostLayout)
                        .before(AccessibilitySystems::Update),
                )
                    .chain(),
            )
            .configure_sets(Last, FinalPaint);
    }
}

/// Moves the [`RequestRedraw`]s on a frame in each frame Bevy doesn't, so
/// a request is kept for the frame it is written in and the next, as Bevy
/// keeps any message, and then dropped.
///
/// Bevy's runner (bevy_winit) reads, after each frame, every request still
/// kept. Bevy moves messages on only in a frame after a fixed step
/// (`TimePlugin` holds them until `FixedUpdate` has seen them), and a
/// paused game clock (`Time<Virtual>`) takes no fixed step: the last
/// request would be kept, and read again, for as long as the pause lasts,
/// so the app would run frame after frame. This keeps it to one frame past
/// the last request, whatever the game's clock does.
fn age_requests(registry: Res<MessageRegistry>, mut requests: ResMut<Messages<RequestRedraw>>) {
    if registry.should_update == ShouldUpdateMessages::Waiting {
        requests.update();
    }
}

/// Adds [`PhasesPlugin`] unless it is in already.
pub(crate) fn add_phases(app: &mut App) {
    if !app.is_plugin_added::<PhasesPlugin>() {
        app.add_plugins(PhasesPlugin);
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::{component::ComponentId, schedule::ScheduleLabel};

    use super::*;
    use crate::HeadlessUiPlugin;

    /// The probes in the order they ran: each by its pair, and whether it
    /// is the pair's later one.
    #[derive(Resource, Default)]
    struct Ran(Vec<(usize, bool)>);

    /// What the two probes of pair `N` both write: unless the schedule
    /// orders them, Bevy reports them as conflicting on it.
    #[derive(Resource, Default)]
    struct Pair<const N: usize>;

    fn probe<const N: usize, const LATER: bool>(_: ResMut<Pair<N>>, mut ran: ResMut<Ran>) {
        ran.0.push((N, LATER));
    }

    /// Puts a probe of pair `N` in `before` and one in `after`, both in
    /// `schedule`. Gives back `N` and what the two share.
    fn pair<const N: usize>(
        app: &mut App,
        schedule: impl ScheduleLabel + Clone,
        before: impl SystemSet,
        after: impl SystemSet,
    ) -> (usize, ComponentId) {
        app.add_systems(schedule.clone(), probe::<N, false>.in_set(before));
        app.add_systems(schedule, probe::<N, true>.in_set(after));
        (N, app.world_mut().init_resource::<Pair<N>>())
    }

    /// A game's systems that write what layout reads, ordered before
    /// layout as Bevy has it, and against no phase.
    #[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
    struct GameBeforeLayout;

    /// Systems that run after Bevy's layout itself, in its set or not.
    #[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
    struct GameAfterLayout;

    /// Each phase is ordered after the one before it and against each
    /// Bevy set it is placed against, in an app with the kit and Bevy's
    /// input, picking, focus, widgets and UI.
    ///
    /// Wrong answer: a placement left out that the executor happens to
    /// keep anyway (`Ready` after `InputSystems`, `AfterLayout` before the
    /// accessibility tree), which a check of the order the probes ran in
    /// alone passes. Ruled out by: each pair's two probes write a resource
    /// of their own, so a pair the schedule leaves unordered conflicts.
    /// `FocusRings` after `MenuFocusSystem` and before `FocusChangeEvents`
    /// can't fail here: Bevy's own orderings imply both in this app. Nor
    /// can `Ready` before `PickingSystems::Last`, which picking's own chain
    /// implies; the scroll's window tests, in an app without picking's
    /// sets, fail without it.
    #[test]
    fn each_phase_is_ordered_where_it_is_placed() {
        use UiPhase::*;
        let mut app = ui_testkit::layout_app(400, 800, HeadlessUiPlugin);
        app.init_resource::<Ran>();
        app.configure_sets(PostUpdate, GameBeforeLayout.before(UiSystems::Layout))
            .configure_sets(
                PostUpdate,
                GameAfterLayout.after(bevy::ui::ui_layout_system),
            );
        let (focus_events, propagate) = (
            InputFocusSystems::FocusChangeEvents,
            VisibilitySystems::VisibilityPropagate,
        );
        let pairs = [
            (
                pair::<0>(&mut app, PreUpdate, InputSystems, Ready),
                "input, Ready",
            ),
            (
                pair::<1>(&mut app, PreUpdate, Ready, PickingSystems::Hover),
                "Ready, hover",
            ),
            (
                pair::<2>(&mut app, PreUpdate, Ready, InputFocusSystems::Dispatch),
                "Ready, dispatch",
            ),
            (pair::<3>(&mut app, PreUpdate, Ready, Input), "Ready, Input"),
            (
                pair::<4>(&mut app, PreUpdate, PickingSystems::Last, Input),
                "picking, Input",
            ),
            (
                pair::<5>(&mut app, PreUpdate, InputFocusSystems::Dispatch, Input),
                "dispatch, Input",
            ),
            (
                pair::<6>(&mut app, Update, Parts, VisualStates),
                "Parts, VisualStates",
            ),
            (
                pair::<7>(&mut app, Update, VisualStates, Behaviour),
                "VisualStates, Behaviour",
            ),
            (
                pair::<8>(&mut app, Update, Behaviour, Looks),
                "Behaviour, Looks",
            ),
            (
                pair::<9>(&mut app, PostUpdate, Structure, UiSystems::Prepare),
                "Structure, prepare",
            ),
            (
                pair::<10>(&mut app, PostUpdate, Structure, propagate),
                "Structure, visibility",
            ),
            (
                pair::<11>(&mut app, PostUpdate, Structure, FocusRings),
                "Structure, FocusRings",
            ),
            (
                pair::<12>(&mut app, PostUpdate, MenuFocusSystem, FocusRings),
                "menus, FocusRings",
            ),
            (
                pair::<13>(&mut app, PostUpdate, FocusRings, focus_events),
                "FocusRings, events",
            ),
            (
                pair::<14>(&mut app, PostUpdate, FocusRings, UiSystems::Layout),
                "FocusRings, layout",
            ),
            (
                pair::<15>(&mut app, PostUpdate, FocusRings, AfterLayout),
                "FocusRings, AfterLayout",
            ),
            (
                pair::<16>(&mut app, PostUpdate, UiSystems::Layout, AfterLayout),
                "layout, AfterLayout",
            ),
            (
                pair::<17>(
                    &mut app,
                    PostUpdate,
                    AfterLayout,
                    AccessibilitySystems::Update,
                ),
                "AfterLayout, a11y",
            ),
            (
                pair::<18>(&mut app, PostUpdate, UiSystems::PostLayout, AfterLayout),
                "post-layout, AfterLayout",
            ),
            (
                pair::<19>(&mut app, PreUpdate, Ready, PickingSystems::Last),
                "Ready, picking's cursor",
            ),
            (
                pair::<20>(&mut app, PostUpdate, FocusRings, BeforeLayout),
                "FocusRings, BeforeLayout",
            ),
            (
                pair::<21>(&mut app, PostUpdate, GameBeforeLayout, BeforeLayout),
                "a game's write before layout, BeforeLayout",
            ),
            (
                pair::<22>(&mut app, PostUpdate, BeforeLayout, GameAfterLayout),
                "BeforeLayout, layout",
            ),
            (
                pair::<23>(&mut app, PostUpdate, BeforeLayout, AfterLayout),
                "BeforeLayout, AfterLayout",
            ),
            (
                pair::<24>(&mut app, PreUpdate, Ready, Hovered),
                "Ready, Hovered",
            ),
            (
                pair::<25>(&mut app, PreUpdate, Hovered, Input),
                "Hovered, Input",
            ),
            (
                pair::<26>(&mut app, PostUpdate, Structure, UiSystems::Stack),
                "Structure, stack",
            ),
        ];
        app.update();
        for (label, schedule) in app.world().resource::<Schedules>().iter() {
            for (_, _, on) in schedule.graph().conflicting_systems().iter() {
                for ((_, shared), name) in &pairs {
                    assert!(!on.contains(shared), "{name}: unordered in {label:?}");
                }
            }
        }
        let ran = &app.world().resource::<Ran>().0;
        for ((n, _), name) in pairs {
            let at = |later| {
                ran.iter()
                    .position(|&probe| probe == (n, later))
                    .unwrap_or_else(|| panic!("{name}: a probe didn't run"))
            };
            assert!(at(false) < at(true), "{name}: run the other way round");
        }
    }

    /// Whether `PreUpdate`'s graph orders `from` before `to`: by a path of
    /// `before`/`after` edges, not by how the executor happens to run
    /// systems it may run in either order.
    fn ordered(app: &App, from: impl SystemSet, to: impl SystemSet) -> bool {
        use bevy::ecs::schedule::{NodeId, graph::Direction};
        let graph = app
            .world()
            .resource::<Schedules>()
            .get(PreUpdate)
            .unwrap()
            .graph();
        let node = |set: bevy::ecs::schedule::InternedSystemSet| {
            NodeId::Set(graph.system_sets.get_key(set).unwrap())
        };
        let to = node(to.intern());
        let mut to_visit = vec![node(from.intern())];
        let mut visited = bevy::platform::collections::HashSet::new();
        while let Some(at) = to_visit.pop() {
            if at == to {
                return true;
            }
            if visited.insert(at) {
                to_visit.extend(
                    graph
                        .dependency()
                        .neighbors_directed(at, Direction::Outgoing),
                );
            }
        }
        false
    }

    /// `Hovered` runs between picking's hover maps and the pointer events
    /// it sends from them: what a pointer is about to press or lift on is
    /// known, and nothing has heard of it yet.
    ///
    /// Wrong answer: `Hovered` in picking's `Hover` set, or merely after
    /// `Ready`, which the executor may run on either side of the maps or
    /// the events. Ruled out by: the graph's edges from the maps to the
    /// phase and from the phase to the events. Picking's systems are
    /// sets of their own type, which no probe can be put in, so the graph
    /// is read rather than a pair of probes.
    #[test]
    fn hovered_is_between_the_hover_maps_and_the_pointer_events() {
        use bevy::picking::{events::pointer_events, hover::generate_hovermap};
        let mut app = ui_testkit::layout_app(400, 800, HeadlessUiPlugin);
        app.update();
        let maps = generate_hovermap.into_system_set();
        let events = pointer_events.into_system_set();
        assert!(ordered(&app, maps, UiPhase::Hovered), "the maps, Hovered");
        assert!(
            ordered(&app, UiPhase::Hovered, events),
            "Hovered, the events"
        );
    }

    /// Whether the probe's motion is on its way after each frame, and the
    /// steps its `NextFrame` gave it.
    #[derive(Resource, Default)]
    struct Steps {
        moving: bool,
        taken: Vec<f32>,
    }

    fn step_probe(mut next: NextFrame, mut steps: ResMut<Steps>) {
        let step = next.step();
        steps.taken.push(step);
        let moving = steps.moving;
        next.ask_if(moving);
    }

    /// A motion steps by the whole time since the frame before while it
    /// asked for this frame, however long that was (a game that caps its
    /// rate runs the next frame late); and by no more than a frame of
    /// 60 Hz in a frame it didn't ask for, which comes after however long
    /// the app slept.
    ///
    /// Wrong answers: every step clamped, which slows every motion in a
    /// game that draws under 60 fps; and none clamped, which takes the
    /// sleep for the motion's own time. Ruled out by: a late frame asked
    /// for, which takes its whole time, and one not asked for, clamped.
    #[test]
    fn a_motion_steps_by_the_time_it_was_on_its_way() {
        let mut app = ui_testkit::headless_app();
        app.add_plugins(PhasesPlugin)
            .init_resource::<Steps>()
            .add_systems(Update, step_probe);
        app.update();
        app.world_mut().resource_mut::<Steps>().moving = true;
        ui_testkit::a_frame_after(&mut app, 0.5);
        ui_testkit::a_frame_after(&mut app, 0.25);
        app.world_mut().resource_mut::<Steps>().moving = false;
        app.update();
        ui_testkit::a_frame_after(&mut app, 2.0);
        let taken = &app.world().resource::<Steps>().taken;
        assert_eq!(taken[1..], [FIRST_STEP, 0.25, ui_testkit::DT, FIRST_STEP]);
    }

    /// Bevy keeps a request for the frame it is written in and the next,
    /// and then drops it, though no fixed step comes (the game's clock
    /// paused): its runner reads every request kept, and runs a frame for
    /// each.
    ///
    /// Wrong answer: requests left to Bevy's message update alone, which
    /// waits on a fixed step: one kept for the whole pause. And moved on a
    /// second time in a frame Bevy moves them too: one dropped before the
    /// frame after it ends. Ruled out by: the request still kept after
    /// the next frame with fixed steps coming, and gone after the one past
    /// it in both cases.
    #[test]
    fn a_request_is_kept_for_its_frame_and_the_next() {
        for paused in [false, true] {
            let mut app = ui_testkit::headless_app();
            app.add_plugins(PhasesPlugin)
                .init_resource::<Steps>()
                .add_systems(Update, step_probe);
            frames_of(&mut app, 3);
            if paused {
                app.world_mut().resource_mut::<Time<Virtual>>().pause();
            }
            app.world_mut().resource_mut::<Steps>().moving = true;
            app.update();
            app.world_mut().resource_mut::<Steps>().moving = false;
            let kept = |app: &App| app.world().resource::<Messages<RequestRedraw>>().len();
            assert_eq!(kept(&app), 1, "paused {paused}: written");
            app.update();
            assert_eq!(kept(&app), 1, "paused {paused}: the next frame");
            app.update();
            assert_eq!(kept(&app), 0, "paused {paused}: the one past it");
        }
    }

    fn frames_of(app: &mut App, n: usize) {
        for _ in 0..n {
            app.update();
        }
    }
}
