//! The book's quick start, in neon: a window, the kit, and a pause screen
//! with a checkbox, a stepper and two buttons.
//!
//! ```text
//! cargo run -p showcase --example book_neon
//! ```
//!
//! The book includes it (`book/src/getting-started/quick-start.md`), so it
//! is built by `just ci` and the book's code can't drift from the kit's.

// ANCHOR: imports
use bevy::{
    prelude::*,
    ui_widgets::{Activate, checkbox_self_update},
};
use neon_ui::{
    NeonUiPlugins,
    containers::screen_root,
    controls::{NeonCheckbox, NeonStepper, NeonTextButton},
    headless::{Stepper, stepper_self_update},
    skin,
    theme::{self, Tint},
};
// ANCHOR_END: imports

// ANCHOR: app
fn main() -> AppExit {
    App::new()
        .add_plugins((DefaultPlugins, NeonUiPlugins))
        // The deep space the kit is drawn over.
        .insert_resource(ClearColor(theme::neon::VOID))
        // Checkboxes and steppers are controlled: accept every change.
        .add_observer(checkbox_self_update)
        .add_observer(stepper_self_update)
        .add_systems(Startup, setup)
        .run()
}
// ANCHOR_END: app

// ANCHOR: screen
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
            @theme::display("PAUSED", theme::FONT_3XL, Tint::CHROME)
            --
            @theme::panel()
            Children [
                @NeonCheckbox { @label: "MUSIC", @checked: true }
                --
                @NeonStepper { @suffix: " LIVES" }
                Stepper { value: 3, min: 1, max: 5 }
            ]
            --
            @NeonTextButton { @label: "RESUME", @skin: skin::ROW_ACCENT }
            on(|_: On<Activate>| info!("resume"))
            Node { height: px(theme::TARGET_COMFORT) }
            --
            @NeonTextButton { @label: "QUIT" }
            on(|_: On<Activate>, mut exit: MessageWriter<AppExit>| {
                exit.write(AppExit::Success);
            })
            Node { height: px(theme::TARGET_COMFORT) }
        ]
    });
}
// ANCHOR_END: screen
