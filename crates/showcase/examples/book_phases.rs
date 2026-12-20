//! The book's frame-schedule page: a game's own systems ordered against the
//! kits' `UiPhase`s. The arrow keys turn a pager from code, before the
//! kits take the change up; a system after the looks logs the buttons'
//! visual states as they change.
//!
//! ```text
//! cargo run -p showcase --example book_phases
//! ```
//!
//! The book includes it (`book/src/concepts/frame-schedule.md`), so it is
//! built by `just ci` and the book's code can't drift from the kit's.

use bevy::prelude::*;
// ANCHOR: imports
// Each kit re-exports the phases, so a game orders against them through
// its kit and never depends on headless_ui itself.
use neon_ui::{interaction::VisualState, schedule::UiPhase};
// ANCHOR_END: imports
use neon_ui::{
    NeonUiPlugins,
    containers::screen_root,
    controls::{NeonPager, NeonTextButton},
    headless::{Pager, PagerStep},
    theme,
};

// ANCHOR: app
fn main() -> AppExit {
    App::new()
        .add_plugins((DefaultPlugins, NeonUiPlugins))
        .insert_resource(ClearColor(theme::neon::VOID))
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                // Changes a kit widget from code: before `Parts`, so the
                // pager's buttons and label show it in this frame.
                turn_pages.before(UiPhase::Parts),
                // Reads what the kits did this frame: after `Looks`.
                log_states.after(UiPhase::Looks),
            ),
        )
        .run()
}
// ANCHOR_END: app

fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);
    commands.spawn_scene(bsn! {
        @screen_root()
        Node {
            padding: UiRect::all(px(20)),
            row_gap: theme::SP_LG,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
        }
        Children [
            @NeonPager
            Pager { pages: 4 }
            --
            @NeonTextButton { @label: "PLAY" }
            Node { height: px(theme::TARGET_COMFORT) }
        ]
    });
}

// ANCHOR: systems
/// Turns every pager a page with the arrow keys.
fn turn_pages(keys: Res<ButtonInput<KeyCode>>, mut pagers: Query<&mut Pager>) {
    let step = if keys.just_pressed(KeyCode::ArrowRight) {
        PagerStep::Next
    } else if keys.just_pressed(KeyCode::ArrowLeft) {
        PagerStep::Previous
    } else {
        return;
    };
    for mut pager in &mut pagers {
        let page = pager.turned(step);
        // Only a real turn is written, so a pager at its end isn't
        // marked changed.
        if page != pager.page {
            pager.go_to(page);
        }
    }
}

/// Logs each widget's visual state as it changes.
fn log_states(states: Query<(Entity, &VisualState), Changed<VisualState>>) {
    for (widget, state) in &states {
        info!("{widget}: {state:?}");
    }
}
// ANCHOR_END: systems
