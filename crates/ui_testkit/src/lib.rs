//! What the kits' tests and benchmarks share: apps that lay a UI out
//! without a window or a renderer, on a fixed 60 fps clock, and a scripted
//! finger. It knows neither kit: each caller adds the one it looks at.
//!
//! Development only. No kit depends on it outside its tests.

use std::{cell::RefCell, collections::BTreeMap, time::Duration};

use bevy::{
    app::Plugins,
    asset::LoadState,
    camera::{CameraPlugin, NormalizedRenderTarget, RenderTargetInfo},
    ecs::{
        query::QueryFilter,
        schedule::{ScheduleLabel, SingleThreadedExecutor},
    },
    input::{
        InputPlugin,
        touch::{TouchInput, TouchPhase},
    },
    input_focus::InputFocusPlugin,
    log::{
        tracing::{self, Event, Subscriber, field::Visit},
        tracing_subscriber::{Layer, layer::Context, layer::SubscriberExt, registry::Registry},
    },
    picking::{
        backend::HitData,
        events::{PointerCancel, PointerDrag, PointerDragEnd, PointerState},
        pointer::{Location, PointerButton, PointerId},
    },
    prelude::*,
    scene::ScenePlugin,
    time::TimeUpdateStrategy,
    ui::{UiPlugin, UiScale},
    window::{
        ExitCondition, PrimaryWindow, RequestRedraw, WindowEvent, WindowPlugin, WindowResolution,
    },
};

/// One frame, in seconds. The apps' time steps by exactly this each update
/// but the first, which only starts the clock and takes no time.
pub const DT: f32 = 1.0 / 60.0;

/// A headless app (no layout, no window) whose clock steps a 60th of a
/// second a frame.
pub fn headless_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, InputPlugin, InputFocusPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            DT,
        )))
        .init_resource::<UiScale>();
    app
}

/// An app laying out its UI in a `width` × `height` dp window at scale 2,
/// its clock stepping a 60th of a second a frame, with Bevy's headless
/// widgets and `plugins` (the kit, usually) added.
pub fn layout_app<M>(width: u32, height: u32, plugins: impl Plugins<M>) -> App {
    layout_app_at(width, height, 2.0, plugins)
}

/// A [`layout_app`] at `scale` physical pixels to the dp. At 2 every
/// half dp is a whole pixel; at 1 or 1.5 Bevy rounds what lies between
/// pixels, as it does on most screens.
pub fn layout_app_at<M>(width: u32, height: u32, scale: f32, plugins: impl Plugins<M>) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        ScenePlugin,
        InputPlugin,
        InputFocusPlugin,
        bevy::ui_widgets::UiWidgetsPlugins,
        bevy::picking::DefaultPickingPlugins,
        TransformPlugin,
        CameraPlugin,
        WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::DontExit,
            close_when_requested: false,
            ..default()
        },
        UiPlugin,
        bevy::text::TextPlugin,
        bevy::image::ImagePlugin::default(),
    ))
    .add_plugins(plugins)
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        DT,
    )))
    .init_asset::<bevy::image::TextureAtlasLayout>()
    .init_asset::<bevy::mesh::Mesh>()
    .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>();
    let world = app.world_mut();
    world.spawn((
        Window {
            resolution: WindowResolution::new(width, height),
            ..default()
        },
        PrimaryWindow,
    ));
    let mut camera = Camera::default();
    camera.computed.target_info = Some(RenderTargetInfo {
        physical_size: (UVec2::new(width, height).as_vec2() * scale)
            .round()
            .as_uvec2(),
        scale_factor: scale,
    });
    world.spawn((Camera2d, camera));
    app
}

/// Loads the faces at `paths` and runs frames until they are in, so text
/// spawned after is measured from its first frame, as it would be after a
/// loading screen. How many frames that takes varies: spawn what is traced
/// or measured after it.
///
/// # Panics
///
/// If a face fails to load, or is not in after 1000 frames.
pub fn load_faces<const N: usize>(app: &mut App, paths: [&'static str; N]) {
    let server = app.world().resource::<AssetServer>().clone();
    let faces: Vec<Handle<Font>> = paths.into_iter().map(|path| server.load(path)).collect();
    for _ in 0..1000 {
        let mut loaded = true;
        for (face, path) in faces.iter().zip(paths) {
            match server.load_state(face) {
                LoadState::Loaded => {}
                LoadState::Failed(error) => panic!("{path} failed to load: {error}"),
                _ => loaded = false,
            }
        }
        if loaded {
            // Kept, so the faces aren't dropped and loaded again.
            app.world_mut().spawn(KeptFaces(faces));
            return;
        }
        app.update();
        std::thread::yield_now();
    }
    panic!("the faces never loaded: {paths:?}");
}

/// Holds the loaded faces for as long as the app runs.
#[derive(Component)]
struct KeptFaces(#[expect(dead_code, reason = "held, never read")] Vec<Handle<Font>>);

/// Shows `scene` in `app` and runs `settling` frames, for everything in it
/// to be in place: a chart, say, draws its parts a frame after it is laid
/// out.
pub fn showing(mut app: App, scene: impl Scene, settling: usize) -> App {
    app.world_mut().commands().spawn_scene(scene);
    frames(&mut app, settling);
    app
}

/// Runs `n` frames.
pub fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

/// The one entity with a `C`.
pub fn one<C: Component>(app: &mut App) -> Entity {
    let world = app.world_mut();
    world
        .query_filtered::<Entity, With<C>>()
        .single(world)
        .unwrap()
}

/// Every entity matching `F`, by index: in spawn order, as long as none was
/// despawned before them, since a later spawn may take its index again.
pub fn all<F: QueryFilter>(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    let mut found: Vec<Entity> = world.query_filtered::<Entity, F>().iter(world).collect();
    // `Entity`'s own order compares opaque bits, which run against the index.
    found.sort_by_key(|entity| entity.index_u32());
    found
}

/// Where `entity` was laid out, in dp.
pub fn rect(app: &App, entity: Entity) -> Rect {
    let world = app.world();
    let node = world.get::<ComputedNode>(entity).unwrap();
    let at = world.get::<UiGlobalTransform>(entity).unwrap();
    let scale = node.inverse_scale_factor;
    Rect::from_center_size(at.translation * scale, node.size() * scale)
}

/// The touch the tests drag with (touch 1), for the pointer events they
/// trigger.
pub fn pointer() -> Pointer {
    pointer_of(PointerId::Touch(1))
}

/// Pointer `id`, for the pointer events the tests trigger.
pub fn pointer_of(id: PointerId) -> Pointer {
    let location = Location {
        target: NormalizedRenderTarget::None {
            width: 400,
            height: 800,
        },
        position: Vec2::ZERO,
    };
    Pointer::new(id, location)
}

/// Picking has `pointer`'s `button` down, as it has for any drag and
/// from a press to its release: on `on`, unless it is down on something
/// already. The kits' drag areas follow the fingers picking has down
/// (`PointerState`), and take one it no longer has for cancelled.
pub fn pressing(app: &mut App, pointer: PointerId, button: PointerButton, on: Entity) {
    let location = pointer_of(pointer).location().clone();
    let hit = HitData::new(Entity::PLACEHOLDER, 0.0, None, None);
    let mut state = app.world_mut().get_resource_or_init::<PointerState>();
    let buttons = state.get_mut(pointer, button);
    if buttons.pressing.is_empty() {
        buttons
            .pressing
            .insert(on, (location, bevy::platform::time::Instant::now(), hit));
    }
}

/// Picking has the touch the tests drag with down on `entity` (see
/// [`pressing`]).
pub fn touching(app: &mut App, entity: Entity) {
    pressing(app, PointerId::Touch(1), PointerButton::Primary, entity);
}

/// Picking no longer has `pointer` down, as once it sends its drag's end
/// or its cancel.
pub fn lifted(app: &mut App, pointer: PointerId) {
    app.world_mut()
        .get_resource_or_init::<PointerState>()
        .clear(pointer);
}

/// Triggers a drag by `delta` on `entity`, as picking would, the touch
/// down (see [`touching`]). Unlike [`end_drag`] and [`cancel`] it writes
/// no message: the kits observe drags where they bubble, and read only
/// the ends from picking's messages.
pub fn drag(app: &mut App, entity: Entity, delta: Vec2) {
    touching(app, entity);
    app.world_mut().trigger(PointerDrag {
        entity,
        pointer: pointer(),
        button: PointerButton::Primary,
        distance: Vec2::ZERO,
        delta,
    });
}

/// Ends the drag on `entity`, as picking would: the touch up, the end
/// triggered on it, and written as a message for what reads them.
pub fn end_drag(app: &mut App, entity: Entity) {
    let end = PointerDragEnd {
        entity,
        pointer: pointer(),
        button: PointerButton::Primary,
        distance: Vec2::ZERO,
    };
    lifted(app, PointerId::Touch(1));
    app.world_mut().trigger(end.clone());
    app.world_mut().write_message(end);
}

/// Cancels the touch on `entity`, as the system would: the touch up, and
/// the cancel triggered on it and written as a message.
pub fn cancel(app: &mut App, entity: Entity) {
    let hit = HitData::new(Entity::PLACEHOLDER, 0.0, None, None);
    let cancel = PointerCancel {
        entity,
        pointer: pointer(),
        hit,
    };
    lifted(app, PointerId::Touch(1));
    app.world_mut().trigger(cancel.clone());
    app.world_mut().write_message(cancel);
}

/// Runs a frame, and lists the UI entities it wrote each component of, by
/// the component's name: what Bevy must lay out, extract or draw again. It
/// looks at every component there is, so a new one needs no listing here.
///
/// It sees what is there once the frame is over, on entities that have a
/// [`Node`] then, and that was added or written during it. A component
/// written with the value it had counts too, as it does to Bevy's change
/// detection.
///
/// It does not see:
///
/// - a component taken away, or one inserted and taken away in the frame;
/// - anything on an entity despawned in the frame;
/// - entities without a [`Node`], such as text spans, cameras and
///   observers;
/// - resources, assets and messages;
/// - how often a component was written: many times in a frame is once.
///
/// # Panics
///
/// If Bevy's `debug` feature is off, without which components have no names
/// to tell them apart by.
pub fn written_in_a_frame(app: &mut App) -> BTreeMap<String, Vec<Entity>> {
    assert!(
        components_have_names(),
        "components have no names without Bevy's `debug` feature: turn it on in the \
         dev-dependencies of the crate that counts them"
    );
    // Moved on, so what queued commands write as the frame starts is newer.
    let before = app.world_mut().increment_change_tick();
    app.update();
    let after = app.world_mut().change_tick();
    let world = app.world();
    let mut written: BTreeMap<String, Vec<Entity>> = BTreeMap::new();
    for entity in world.iter_entities().filter(|e| e.contains::<Node>()) {
        for &id in entity.archetype().components() {
            let changed = entity
                .get_change_ticks_by_id(id)
                .is_some_and(|ticks| ticks.is_changed(before, after));
            if changed {
                let name = world.components().get_name(id).expect("it is on an entity");
                let name = name.shortname().to_string();
                written.entry(name).or_default().push(entity.id());
            }
        }
    }
    written
}

/// Whether components have names, which Bevy's `debug` feature gives them.
/// Without it every type goes by the same placeholder.
fn components_have_names() -> bool {
    DebugName::type_name::<Node>() != DebugName::type_name::<Text>()
}

/// Runs a frame, and counts the UI entities it wrote each component of, by
/// the component's name. It sees what [`written_in_a_frame`] does, and
/// misses what that misses.
///
/// # Panics
///
/// If Bevy's `debug` feature is off, as [`written_in_a_frame`] does.
pub fn changes_in_a_frame(app: &mut App) -> BTreeMap<String, usize> {
    written_in_a_frame(app)
        .into_iter()
        .map(|(component, entities)| (component, entities.len()))
        .collect()
}

/// Runs `frame`, which runs a frame of `app`, and says beside what it
/// returns whether that frame asked for the next: wrote Bevy's
/// [`RequestRedraw`]. A reactive app (`WinitSettings` in
/// `UpdateMode::Reactive`) runs the next frame at once for it, with no
/// input and its wait not over.
///
/// # Panics
///
/// If nothing in `app` registered [`RequestRedraw`].
pub fn asking<T>(app: &mut App, frame: impl FnOnce(&mut App) -> T) -> (T, bool) {
    let requests = |app: &App| {
        app.world()
            .get_resource::<Messages<RequestRedraw>>()
            .expect("nothing registered RequestRedraw")
            .get_cursor_current()
    };
    let mut cursor = requests(app);
    let ran = frame(app);
    let messages = app.world().resource::<Messages<RequestRedraw>>();
    let asked = cursor.read(messages).next().is_some();
    (ran, asked)
}

/// Runs a frame, and says whether it asked for the next (see [`asking`]).
pub fn asks_for_a_frame(app: &mut App) -> bool {
    asking(app, App::update).1
}

/// Frames an idle app is given to come to rest after its last input: five
/// seconds. A bound for the tests, not a length any animation is promised:
/// the fastest fling runs for about 3.3 s, a glow it lights fades for
/// 0.35 s more, and a fade lasts as long as the game asks.
pub const REST_LIMIT: usize = 300;

/// Runs `app` on from its last input as the strictest reactive app with
/// nothing else to wake it does: the frame that input wakes, then each
/// frame the one before asked for, until a frame asks for no other (see
/// [`asking`]). Gives back how many frames ran, and what the last wrote
/// (see [`changes_in_a_frame`]).
///
/// Bevy's own runner (bevy_winit's `Reactive` update mode) is looser: it
/// also reads the requests of the frame before, so it runs one frame past
/// the last one asked for. An animation that ends here ends there too.
///
/// # Panics
///
/// If frames still come after [`REST_LIMIT`].
pub fn frames_stop(app: &mut App) -> (usize, BTreeMap<String, usize>) {
    for ran in 1..=REST_LIMIT {
        let (written, asked) = asking(app, changes_in_a_frame);
        if !asked {
            return (ran, written);
        }
    }
    panic!("frames never stop coming");
}

/// Runs `app` on from its last input as [`frames_stop`] does, and checks
/// that what moved was drawn to its end: the last frame drew something
/// past `at_rest`, what a frame of the settled screen writes, so it wasn't
/// asked for in vain; and the frame after it, which such an app wouldn't
/// run, writes no more than `at_rest`, so nothing was left part way.
/// Gives back how many frames ran.
///
/// # Panics
///
/// If frames never stop, if the last drew nothing, or if the one after
/// still moves something.
pub fn left_alone(app: &mut App, at_rest: &BTreeMap<String, usize>) -> usize {
    let (ran, written) = frames_stop(app);
    assert_ne!(
        &written, at_rest,
        "the last frame drew nothing, but the one before asked for it"
    );
    assert_eq!(&changes_in_a_frame(app), at_rest, "left part way");
    ran
}

/// Runs a frame that comes `seconds` after the one before, as one does
/// after an app slept, and goes back to frames a [`DT`] apart.
pub fn a_frame_after(app: &mut App, seconds: f32) {
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        seconds,
    )));
    app.update();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        DT,
    )));
}

/// A finger on the screen at `at`, in dp, landing, moving or lifting in
/// the next frame. It is written as the window's own event, so picking
/// finds what is under it, as on a phone.
pub fn touch(app: &mut App, phase: TouchPhase, at: Vec2) {
    let touch = TouchInput {
        phase,
        position: at,
        window: one::<PrimaryWindow>(app),
        force: None,
        id: 1,
    };
    app.world_mut().write_message(touch);
    app.world_mut().write_message(WindowEvent::from(touch));
}

/// The messages logged at the warning level on this thread, while it
/// listens: made by [`Warnings::listen`], which runs the app's frames on
/// it. What the kits warn of (a write over what they draw, in a debug
/// build) is heard this way.
#[derive(Clone, Copy)]
pub struct Warnings(());

std::thread_local! {
    static HEARD: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

/// Hears every thread's warnings, for the one that logs each to keep if it
/// listens: one subscriber for the whole run, so that what a callsite is
/// listened for, which tracing keeps for every thread, is never worked out
/// without it.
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
    /// Listens to `app`, whose `Update`, `PostUpdate` and `Last` it runs
    /// on this thread from now on: a system run on another would warn
    /// unheard. What is heard from then on is kept for
    /// [`Warnings::heard`].
    pub fn listen(app: &mut App) -> Self {
        static LISTENING: std::sync::Once = std::sync::Once::new();
        LISTENING.call_once(|| {
            let subscriber = Registry::default().with(Listener);
            tracing::subscriber::set_global_default(subscriber)
                .expect("no other subscriber in the tests");
        });
        for label in [Update.intern(), PostUpdate.intern(), Last.intern()] {
            app.edit_schedule(label, |schedule| {
                schedule.set_executor(SingleThreadedExecutor::new());
            });
        }
        HEARD.set(Some(Vec::new()));
        Warnings(())
    }

    /// What was warned of on this thread since it listened, or since this
    /// or [`Warnings::in_a_frame`] last gave it.
    pub fn heard(&self) -> Vec<String> {
        HEARD.replace(Some(Vec::new())).unwrap_or_default()
    }

    /// Runs a frame, and gives what it warned of on this thread.
    pub fn in_a_frame(&self, app: &mut App) -> Vec<String> {
        self.heard();
        app.update();
        self.heard()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Entity`'s own order runs against the order of spawning: sorting by
    /// it lists the last one first.
    #[test]
    fn all_lists_in_spawn_order() {
        let mut app = App::new();
        let spawned: Vec<Entity> = (0..4)
            .map(|_| app.world_mut().spawn(Node::default()).id())
            .collect();
        // Moved to another table, the first is no longer the first a query
        // meets.
        app.world_mut()
            .entity_mut(spawned[0])
            .insert(Name::new("moved"));
        assert_eq!(all::<With<Node>>(&mut app), spawned);
    }

    /// A wrong path fails at once and by name, not after a thousand frames.
    #[test]
    #[should_panic(expected = "fonts/missing.ttf failed to load")]
    fn a_face_that_is_not_there_is_named() {
        let mut app = layout_app(400, 300, ());
        load_faces(&mut app, ["fonts/missing.ttf"]);
    }

    /// Every way a frame writes a component counts, for the entity it is on,
    /// and nothing else does.
    ///
    /// Wrong answers: missing what commands queued before the frame write
    /// as it starts; counting what was written before it, or what is not
    /// on the UI; taking a value written again unchanged for no write.
    #[test]
    fn a_frame_lists_what_it_wrote() {
        #[derive(Component)]
        struct Same;
        let mut app = App::new();
        let [node, queued, earlier] =
            [(); 3].map(|()| app.world_mut().spawn((Node::default(), ZIndex(0))).id());
        app.world_mut().spawn((ZIndex(0), Same));
        app.world_mut().entity_mut(node).insert(Same);
        app.add_systems(Update, |mut same: Query<&mut ZIndex, With<Same>>| {
            for mut z in &mut same {
                z.0 = 0;
            }
        });
        app.update();
        app.world_mut().get_mut::<ZIndex>(earlier).unwrap().0 = 1;
        app.world_mut()
            .commands()
            .entity(queued)
            .insert(BackgroundColor(Color::WHITE));
        let expected = [("BackgroundColor", vec![queued]), ("ZIndex", vec![node])]
            .map(|(component, entities)| (component.to_owned(), entities));
        assert_eq!(written_in_a_frame(&mut app), BTreeMap::from(expected));
    }

    /// A frame asks for the next only by what it writes itself: the
    /// strict model [`frames_stop`] counts by.
    ///
    /// Not the model: reading every request Bevy still keeps, which holds
    /// the frame before's too. Bevy's runner reads them so, and runs one
    /// frame past the last asked for; counted so, the frame after a
    /// request would seem to ask for another, and an animation that stops
    /// asking a frame early would pass. Ruled out by: the quiet frame after
    /// the one asking.
    #[test]
    fn a_frame_asks_for_the_next_by_what_it_writes() {
        #[derive(Resource)]
        struct Ask(bool);
        let mut app = layout_app(400, 300, ());
        app.insert_resource(Ask(false)).add_systems(
            Update,
            |ask: Res<Ask>, mut redraw: MessageWriter<RequestRedraw>| {
                if ask.0 {
                    redraw.write(RequestRedraw);
                }
            },
        );
        app.update();
        assert!(!asks_for_a_frame(&mut app), "nothing asked");
        app.insert_resource(Ask(true));
        assert!(asks_for_a_frame(&mut app), "asked");
        app.insert_resource(Ask(false));
        assert!(!asks_for_a_frame(&mut app), "the request before");
    }

    /// A node that moves a dp each frame, `asks` of them, and asks for the
    /// next in each of the first `asks - 1`, or in all of them if `ask_last`.
    fn moving_for(asks: u32, ask_last: bool) -> App {
        #[derive(Resource)]
        struct Left(u32, bool);
        let mut app = layout_app(400, 300, ());
        app.world_mut().spawn(Node::default());
        frames(&mut app, 2);
        app.insert_resource(Left(asks, ask_last)).add_systems(
            Update,
            move |mut left: ResMut<Left>,
                  mut nodes: Query<&mut Node>,
                  mut redraw: MessageWriter<RequestRedraw>| {
                if left.0 == 0 {
                    return;
                }
                left.0 -= 1;
                for mut node in &mut nodes {
                    node.left = px(asks - left.0);
                }
                if left.0 > 0 || left.1 {
                    redraw.write(RequestRedraw);
                }
            },
        );
        app
    }

    /// What a frame of [`moving_for`]'s app writes at rest.
    fn at_rest() -> BTreeMap<String, usize> {
        let mut app = moving_for(0, false);
        changes_in_a_frame(&mut app)
    }

    /// Left alone, an app runs until a frame asks for no other, and that
    /// frame drew the end.
    ///
    /// Wrong answer: stopping a frame early or late. Ruled out by: the
    /// exact count of frames.
    #[test]
    fn an_app_left_alone_runs_the_frames_asked_for() {
        assert_eq!(left_alone(&mut moving_for(5, false), &at_rest()), 5);
    }

    /// One frame asked for too many draws nothing, which `left_alone`
    /// refuses.
    #[test]
    #[should_panic(expected = "the last frame drew nothing")]
    fn left_alone_refuses_a_frame_asked_for_in_vain() {
        left_alone(&mut moving_for(5, true), &at_rest());
    }

    /// A motion that stops asking before it ends is left part way, which
    /// `left_alone` refuses.
    #[test]
    #[should_panic(expected = "left part way")]
    fn left_alone_refuses_a_motion_left_part_way() {
        let mut app = moving_for(5, false);
        // The request of its second frame is taken back.
        app.add_systems(
            Last,
            |mut requests: ResMut<Messages<RequestRedraw>>, mut ran: Local<u32>| {
                *ran += 1;
                if *ran == 2 {
                    requests.clear();
                }
            },
        );
        left_alone(&mut app, &at_rest());
    }

    /// A frame after a sleep steps the clock by the sleep, and the next
    /// frame by a [`DT`] again.
    #[test]
    fn a_frame_after_a_sleep_takes_its_length() {
        let mut app = layout_app(400, 300, ());
        app.update();
        a_frame_after(&mut app, 2.0);
        let delta = |app: &App| app.world().resource::<Time<Real>>().delta_secs();
        assert_eq!(delta(&app), 2.0);
        app.update();
        assert_eq!(delta(&app), DT);
    }

    /// The counts are how many entities are listed, not how many components.
    #[test]
    fn a_frame_counts_the_entities_it_wrote() {
        let mut app = App::new();
        // Spawned first: spawning runs the commands queued before it.
        let nodes = [(); 3].map(|()| app.world_mut().spawn(Node::default()).id());
        for node in nodes {
            app.world_mut()
                .commands()
                .entity(node)
                .insert(BackgroundColor(Color::WHITE));
        }
        let changes = changes_in_a_frame(&mut app);
        assert_eq!(changes.get("BackgroundColor"), Some(&3));
    }
}
