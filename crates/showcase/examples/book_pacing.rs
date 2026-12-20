//! The book's frame-pacing page: a game that sleeps between inputs, and
//! a pacing system that tells from the kits' requests when something
//! moves, and holds the game to 30 fps while it saves power. Fling the
//! list into an end and let go: the glow fades out to the end, and the log
//! says when the screen moves and when it rests. Press S to save power.
//!
//! ```text
//! cargo run -p showcase --example book_pacing
//! ```
//!
//! The book includes it (`book/src/concepts/frame-pacing.md`), so it is
//! built by `just ci` and the book's code can't drift from the kit's.

use std::time::Duration;

use bevy::{
    ecs::message::MessageCursor,
    prelude::*,
    window::RequestRedraw,
    winit::{UpdateMode, WinitSettings},
};
use neon_ui::{
    NeonUiPlugins, containers::screen_root, controls::NeonCheckbox, schedule::UiPhase,
    scroll::NeonScroll, theme,
};

// ANCHOR: app
fn main() -> AppExit {
    App::new()
        .add_plugins((DefaultPlugins, NeonUiPlugins))
        .insert_resource(ClearColor(theme::neon::VOID))
        // Runs a frame for input, for a request, or once a second.
        .insert_resource(WinitSettings {
            focused_mode: UpdateMode::reactive(AT_REST),
            unfocused_mode: UpdateMode::reactive_low_power(Duration::from_secs(5)),
        })
        .init_resource::<SavingPower>()
        .add_systems(Startup, setup)
        .add_systems(Update, save_power_on_s)
        // After the kits have asked for the next frame.
        .add_systems(Last, pace.after(UiPhase::FinalPaint))
        .run()
}
// ANCHOR_END: app

fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);
    let rows: Vec<_> = (0..40)
        .map(|row| {
            let label = format!("OPTION {row}");
            bsn! { @NeonCheckbox { @label: label } }
        })
        .collect();
    commands.spawn_scene(bsn! {
        @screen_root()
        Children [
            @NeonScroll
            Node { flex_grow: 1., min_height: px(0) }
            Children [ {rows} ]
        ]
    });
}

/// How long the app sleeps at rest: it runs a frame for input, for a
/// request, or once a second.
const AT_REST: Duration = Duration::from_secs(1);

/// A frame while saving power: 30 fps.
const CAPPED: Duration = Duration::from_nanos(1_000_000_000 / 30);

/// Whether the game saves power, and holds itself to 30 fps.
#[derive(Resource, Default)]
struct SavingPower(bool);

fn save_power_on_s(keys: Res<ButtonInput<KeyCode>>, mut saving: ResMut<SavingPower>) {
    if keys.just_pressed(KeyCode::KeyS) {
        saving.0 = !saving.0;
        info!("saving power: {}", saving.0);
    }
}

// ANCHOR: pace
/// Paces the game by what the kits ask for: a frame that asked for the
/// next has something moving. While the game saves power, it takes the
/// requests back, which would run the next frame at once, and its wait
/// holds it to 30 fps instead; the kit's animations still play to their
/// end, at 30 fps.
fn pace(
    mut requests: ResMut<Messages<RequestRedraw>>,
    mut read: Local<MessageCursor<RequestRedraw>>,
    saving: Res<SavingPower>,
    mut winit: ResMut<WinitSettings>,
    mut was_moving: Local<bool>,
) {
    let moving = read.read(&requests).count() > 0;
    if saving.0 {
        requests.clear();
    }
    let wait = if moving && saving.0 { CAPPED } else { AT_REST };
    let mode = UpdateMode::reactive(wait);
    if winit.focused_mode != mode {
        winit.focused_mode = mode;
    }
    if moving != *was_moving {
        *was_moving = moving;
        info!("{}", if moving { "moving" } else { "at rest" });
    }
}
// ANCHOR_END: pace
