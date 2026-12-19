//! The book's quick start, in pastel: the same pause screen as
//! `book_neon`, on paper.
//!
//! ```text
//! cargo run -p showcase --example book_pastel
//! ```
//!
//! The book includes it (`book/src/getting-started/quick-start.md`), so it
//! is built by `just ci` and the book's code can't drift from the kit's.

// ANCHOR: imports
use bevy::{
    prelude::*,
    ui_widgets::{Activate, checkbox_self_update},
};
use pastel_ui::{
    PastelUiPlugins,
    containers::screen_root,
    controls::{PastelCheckbox, PastelStepper, PastelTextButton},
    headless::{Stepper, stepper_self_update},
    skin,
    theme::{self, Tint},
};
// ANCHOR_END: imports

// ANCHOR: app
fn main() -> AppExit {
    App::new()
        .add_plugins((DefaultPlugins, PastelUiPlugins))
        .insert_resource(ClearColor(theme::pastel::CREAM))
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
        @theme::paper()
        Children [
            @screen_root()
            Node {
                padding: UiRect::all(px(20)),
                row_gap: theme::SP_LG,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
            }
            Children [
                @theme::flourish("Paused", theme::FONT_3XL, Tint::CHROME)
                --
                @theme::card()
                Children [
                    @PastelCheckbox { @label: "Music", @checked: true }
                    --
                    @PastelStepper { @suffix: " lives" }
                    Stepper { value: 3, min: 1, max: 5 }
                ]
                --
                @PastelTextButton { @label: "Resume", @skin: skin::BUTTON_FORWARD }
                on(|_: On<Activate>| info!("resume"))
                Node { height: px(theme::TARGET_COMFORT) }
                --
                @PastelTextButton { @label: "Quit" }
                on(|_: On<Activate>, mut exit: MessageWriter<AppExit>| {
                    exit.write(AppExit::Success);
                })
                Node { height: px(theme::TARGET_COMFORT) }
            ]
        ]
    });
}
// ANCHOR_END: screen
