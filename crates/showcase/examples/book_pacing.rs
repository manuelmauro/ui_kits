//! The book's frame-pacing page: a game that sleeps between inputs, and
//! a pacing system that tells from the kits' requests when something
//! moves. Fling the list into an end and let go: the glow fades out to
//! the end, and the log says when the screen moves and when it rests.
//!
//! ```text
//! cargo run -p showcase --example book_pacing
//! ```
//!
//! The book includes it (`book/src/concepts/frame-pacing.md`), so it is
//! built by `just ci` and the book's code can't drift from the kit's.

use std::time::Duration;

use bevy::{
    prelude::*,
    window::RequestRedraw,
    winit::{UpdateMode, WinitSettings},
};
use neon_ui::{
    NeonUiPlugins, containers::screen_root, controls::NeonCheckbox, scroll::NeonScroll, theme,
};

// ANCHOR: app
fn main() -> AppExit {
    App::new()
        .add_plugins((DefaultPlugins, NeonUiPlugins))
        .insert_resource(ClearColor(theme::neon::VOID))
        // Runs a frame for input, for a request, or once a second.
        .insert_resource(WinitSettings {
            focused_mode: UpdateMode::reactive(Duration::from_secs(1)),
            unfocused_mode: UpdateMode::reactive_low_power(Duration::from_secs(5)),
        })
        .add_systems(Startup, setup)
        .add_systems(Last, follow_the_screen)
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

// ANCHOR: pace
/// Logs when the screen starts and stops moving on its own: a frame that
/// asked for the next has something moving. A game's pacing would pick
/// its frame rate here.
fn follow_the_screen(mut requests: MessageReader<RequestRedraw>, mut moving: Local<bool>) {
    let now = requests.read().count() > 0;
    if now != *moving {
        *moving = now;
        info!("{}", if now { "moving" } else { "at rest" });
    }
}
// ANCHOR_END: pace
