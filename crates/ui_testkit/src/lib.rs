//! What the kits' tests and benchmarks share: apps that lay a UI out
//! without a window or a renderer, on a fixed 60 fps clock, and a scripted
//! finger. It knows neither kit: each caller adds the one it looks at.
//!
//! Development only. No kit depends on it outside its tests.

use std::{collections::BTreeMap, process::Command, sync::Mutex, time::Duration};

use bevy::{
    app::Plugins,
    asset::LoadState,
    camera::{CameraPlugin, NormalizedRenderTarget, RenderTargetInfo},
    ecs::query::QueryFilter,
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

/// Names, in the environment of a process [`alone`] starts, the test the
/// process runs alone.
const ALONE: &str = "UI_TESTKIT_ALONE";

/// Printed, in a process [`alone`] starts, with the test's name, once the
/// test has run to its end there.
const RAN: &str = "ui_testkit::alone ran";

/// Runs `test` in a process of its own: the test binary, started again to
/// run this test alone, runs `test` in it, with the [`Alone`] that proves
/// it. What it prints there is printed here, so the test harness shows
/// it as it would the test's own. The test fails here if it fails there,
/// with what it printed there. Whatever it does before and after it calls
/// this runs in both: call this once, around the whole test.
///
/// What such a process does is the test's own. One running tests side by
/// side is no test's: with Bevy's `multi_threaded`, every app's systems
/// and tasks run on one pool its threads share, and a thread waiting in a
/// scope (a schedule's, a parallel query's, transform propagation's)
/// runs other apps' tasks as it waits, so no thread, the test's own
/// included, runs one test alone.
///
/// A `#[should_panic]` test can't run alone: its panic would pass it in
/// its process, and nothing would panic here.
///
/// # Panics
///
/// If `test` fails in its process, or isn't run to its end there: the
/// test is found by the name of the thread calling this, which the test
/// harness gives it.
pub fn alone(test: impl FnOnce(Alone)) {
    let thread = std::thread::current();
    let name = thread
        .name()
        .expect("the test is found by its thread's name, the test harness's");
    let ran = format!("{RAN} {name}\n");
    if std::env::var_os(ALONE).is_some_and(|alone| alone == name) {
        test(Alone(()));
        print!("{ran}");
        return;
    }
    let run = Command::new(std::env::current_exe().expect("the test binary"))
        .args([
            name,
            "--exact",
            "--include-ignored",
            "--test-threads=1",
            "--nocapture",
        ])
        .env(ALONE, name)
        .output()
        .expect("the test binary runs");
    let (out, err) = (
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr),
    );
    assert!(
        run.status.success() && out.contains(&ran),
        "{name}, run alone:\n{out}{err}"
    );
    print!("{out}");
    eprint!("{err}");
}

/// What a test is given in the process it runs [`alone`] in, and only
/// there: what proves that it is, to what needs a process of its own.
///
/// ```compile_fail
/// let alone = ui_testkit::Alone(());
/// ```
#[derive(Clone, Copy)]
pub struct Alone(());

/// The messages logged at the warning level in a test run [`alone`],
/// while it listens: on any of its threads, so from all its app does,
/// the tasks it leaves on Bevy's pools among them, and from nothing
/// another test does. What the kits warn of (a write over what they draw,
/// in a debug build) is heard this way.
#[derive(Clone, Copy)]
pub struct Warnings(());

/// What is heard, while [`Warnings`] listens.
static HEARD: Mutex<Option<Vec<String>>> = Mutex::new(None);

/// Hears the warnings of every thread, for [`Warnings`] to keep: one
/// subscriber for the whole process, so that what a callsite is listened
/// for, which tracing keeps for every thread, is never worked out without
/// it.
struct Listener;

impl<S: Subscriber> Layer<S> for Listener {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        struct Message<'a>(&'a mut String);
        impl Visit for Message<'_> {
            fn record_debug(&mut self, _: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                self.0.push_str(&format!("{value:?}"));
            }
        }
        if *event.metadata().level() != tracing::Level::WARN {
            return;
        }
        // Recorded before the lock is taken, so that a value logging as it
        // is written out waits for nothing.
        let mut message = String::new();
        event.record(&mut Message(&mut message));
        if let Some(heard) = HEARD.lock().unwrap().as_mut() {
            heard.push(message);
        }
    }
}

impl Warnings {
    /// Listens to the test from now on: what is heard is kept for
    /// [`Warnings::heard`]. Only a test run [`alone`] can: in a process
    /// running tests side by side, what is heard would be any test's.
    pub fn listen(_: Alone) -> Self {
        static LISTENING: std::sync::Once = std::sync::Once::new();
        LISTENING.call_once(|| {
            let subscriber = Registry::default().with(Listener);
            tracing::subscriber::set_global_default(subscriber)
                .expect("no other subscriber in the tests");
        });
        *HEARD.lock().unwrap() = Some(Vec::new());
        Warnings(())
    }

    /// What was warned of since the test listened, or since this or
    /// [`Warnings::in_a_frame`] last gave it.
    pub fn heard(&self) -> Vec<String> {
        HEARD
            .lock()
            .unwrap()
            .replace(Vec::new())
            .unwrap_or_default()
    }

    /// Runs a frame, and gives what was warned of while it ran. What was
    /// warned of before, and not yet given, is let go. A task the frame
    /// leaves on a pool that warns after it is heard after it too, in
    /// what is given next.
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

    /// A test that fails alone fails, with what it printed in its process.
    ///
    /// Wrong answer: an `alone` that runs nothing, or only reports that
    /// its process ran, which every test run alone would pass. Ruled out
    /// by: the failure, seen from the binary's process, with the
    /// process's own message in it. In the test's process, the failure
    /// caught is the closure's own panic, which this checks for no such
    /// thing, so it fails there as it must.
    #[test]
    fn a_failure_alone_fails_the_test() {
        let failed = std::panic::catch_unwind(|| alone(|_| panic!("failed in its process")))
            .expect_err("the test fails");
        let message = failed.downcast_ref::<String>().map_or("", String::as_str);
        assert!(
            message.starts_with("tests::a_failure_alone_fails_the_test, run alone:")
                && message.contains("failed in its process"),
            "{message}"
        );
    }

    /// A test passes alone only if its closure ran to its end in its
    /// process.
    ///
    /// Wrong answers: going by the process's exit, which a process that
    /// runs no test passes (ruled out by a thread named after no test);
    /// and by the harness's count of tests passed there, which a test
    /// that doesn't reach `alone` in its process passes (ruled out by
    /// this one, which returns before it there).
    #[test]
    fn alone_passes_only_a_closure_run_to_its_end() {
        if std::env::var_os(ALONE).is_some() {
            return;
        }
        let never_run = std::panic::catch_unwind(|| alone(|_| {}));
        assert!(never_run.is_err(), "the closure never ran in its process");
        let no_test = std::thread::Builder::new()
            .name("no such test".into())
            .spawn(|| std::panic::catch_unwind(|| alone(|_| {})).is_err())
            .unwrap()
            .join()
            .unwrap();
        assert!(no_test, "its process ran no test");
    }

    /// Prints in its process, for
    /// [`what_a_test_prints_alone_is_printed_here`].
    #[test]
    fn a_test_that_prints_alone() {
        alone(|_| println!("printed in its process"));
    }

    /// What a test prints alone is printed here as well, as if it ran
    /// here: shown with `--nocapture` though the test passes.
    ///
    /// Wrong answer: what the process printed kept for a failure alone.
    /// Ruled out by: the binary run with `--nocapture` on a passing test
    /// that prints alone.
    #[test]
    fn what_a_test_prints_alone_is_printed_here() {
        let run = Command::new(std::env::current_exe().expect("the test binary"))
            .args(["tests::a_test_that_prints_alone", "--exact", "--nocapture"])
            .env_remove(ALONE)
            .output()
            .expect("the test binary runs");
        let printed = String::from_utf8_lossy(&run.stdout);
        assert!(
            run.status.success() && printed.contains("printed in its process"),
            "{printed}"
        );
    }

    /// With Bevy's `multi_threaded`, an app's systems and tasks run on one
    /// pool all apps share.
    #[cfg(feature = "multi_threaded")]
    mod shared_pool {
        use std::{
            sync::{
                Arc,
                atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
            },
            thread::ThreadId,
            time::Instant,
        };

        use bevy::tasks::{ComputeTaskPool, Task, TaskPool, TaskPoolBuilder, block_on};

        use super::*;

        /// While a test listens, another test warning, on its thread and
        /// on the shared pool, is not heard.
        ///
        /// Wrong answer: a listener that hears a process running tests
        /// side by side, every thread's. Ruled out by: the other test's
        /// warnings, which an app in its process waits for, a second at
        /// most, to be logged twice while it listens, and would hear.
        /// Alone, there is nothing to wait for. The app's own warning
        /// beside them is heard, so the listener isn't deaf.
        #[test]
        fn another_tests_warnings_are_not_heard() {
            let logged = Arc::new(AtomicUsize::new(0));
            let stop = Arc::new(AtomicBool::new(false));
            // The other test runs in the binary's process, beside this one
            // and not in the process this one runs alone in.
            let other = std::env::var_os(ALONE).is_none().then(|| {
                let (logged, stop) = (logged.clone(), stop.clone());
                std::thread::spawn(move || {
                    let pool = ComputeTaskPool::get_or_init(TaskPool::default);
                    while !stop.load(SeqCst) {
                        warn!("another test's");
                        pool.spawn(async { warn!("another test's, on the pool") })
                            .detach();
                        logged.fetch_add(1, SeqCst);
                        std::thread::sleep(Duration::from_millis(1));
                    }
                })
            });
            let other_here = other.is_some();
            alone(|alone| {
                let mut app = headless_app();
                let warnings = Warnings::listen(alone);
                app.add_systems(Update, move || {
                    warn!("the app's own");
                    let (before, start) = (logged.load(SeqCst), Instant::now());
                    while other_here
                        && logged.load(SeqCst) < before + 2
                        && start.elapsed().as_secs() < 1
                    {
                        std::thread::yield_now();
                    }
                });
                assert_eq!(warnings.in_a_frame(&mut app), ["the app's own"]);
            });
            stop.store(true, SeqCst);
            if let Some(other) = other {
                other.join().unwrap();
            }
        }

        /// The app's warnings are heard from every thread they are logged
        /// on: a system's in a schedule run on the pool, a task's the app
        /// leaves on the pool, and an exclusive system's, which runs on
        /// the test's own thread. The pool has one thread, the fewest Bevy
        /// gives it (on two or three cores), so nothing the app does waits
        /// on the pool from a thread of the pool's.
        ///
        /// Wrong answer: a listener that hears only its own thread, the
        /// test's. Ruled out by: the pool's warnings beside the exclusive
        /// system's, each checked to be logged on the thread it says.
        #[test]
        fn the_apps_warnings_are_heard_from_every_thread() {
            #[derive(Resource)]
            struct Left(Task<ThreadId>);
            alone(|alone| {
                let pool =
                    ComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(1).build());
                assert_eq!(pool.thread_num(), 1, "the pool the app runs on");
                let test = std::thread::current().id();
                let on_the_pool = move || {
                    assert_ne!(std::thread::current().id(), test, "on the pool");
                };
                let mut app = headless_app();
                let warnings = Warnings::listen(alone);
                app.add_systems(PreUpdate, move || {
                    on_the_pool();
                    warn!("in PreUpdate");
                })
                .add_systems(Update, move |mut commands: Commands| {
                    on_the_pool();
                    warn!("in Update");
                    let task = ComputeTaskPool::get().spawn(async {
                        warn!("in a task on the pool");
                        std::thread::current().id()
                    });
                    commands.insert_resource(Left(task));
                })
                .add_systems(Last, move |world: &mut World| {
                    let Left(task) = world.remove_resource().expect("a task left");
                    assert_ne!(block_on(task), test, "the task on the pool");
                    assert_eq!(std::thread::current().id(), test, "on the test's thread");
                    warn!("on the test's thread");
                });
                assert_eq!(
                    warnings.in_a_frame(&mut app),
                    [
                        "in PreUpdate",
                        "in Update",
                        "in a task on the pool",
                        "on the test's thread"
                    ]
                );
            });
        }
    }
}
