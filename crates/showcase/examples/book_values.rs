//! The book's page on the values a game writes: a game locking one of its
//! controls while the kit may be holding it too, and fading a screen out.
//! `L` locks and unlocks the button, `Escape` fades the screen away.
//!
//! ```text
//! cargo run -p showcase --example book_values
//! ```
//!
//! The book includes it (`book/src/concepts/values-the-game-writes.md`),
//! so it is built by `just ci` and the book's code can't drift from the
//! kit's.

use bevy::{prelude::*, ui::InteractionDisabled};
use neon_ui::{
    NeonUiPlugins,
    anim::{AfterFade, FadeOut},
    containers::screen_root,
    controls::NeonTextButton,
    scroll::NeonScroll,
    theme,
};

/// The screen, to fade.
#[derive(Component, Clone, Default)]
struct Menu;

/// The button the game locks and unlocks.
#[derive(Component, Clone, Default)]
struct Shop;

fn main() -> AppExit {
    App::new()
        .add_plugins((DefaultPlugins, NeonUiPlugins))
        .insert_resource(ClearColor(theme::neon::VOID))
        .init_resource::<ShopLocked>()
        .add_systems(Startup, setup)
        .add_systems(Update, (lock_the_shop, fade_the_menu))
        .run()
}

fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);
    commands.spawn_scene(bsn! {
        @screen_root()
        Menu
        Children [
            @NeonScroll
            Node { flex_grow: 1., min_height: px(0), padding: UiRect::all(px(20)), row_gap: theme::SP_LG }
            Children [
                @NeonTextButton { @label: "PLAY" }
                Node { height: px(theme::TARGET_COMFORT) }
                --
                @NeonTextButton { @label: "SHOP" }
                Shop
                Node { height: px(theme::TARGET_COMFORT) }
            ]
        ]
    });
}

// ANCHOR: lock
/// Whether the game has locked the shop. The game keeps this itself: while
/// a drag holds the button off, the button has `InteractionDisabled`
/// whatever the game wrote, so reading the component back would give the
/// kit's value, not the game's.
#[derive(Resource, Default)]
struct ShopLocked(bool);

/// Locks the shop, or unlocks it, with `L`. A drag that starts on the
/// button holds it off too; whatever the game wrote last is what the
/// button has once the drag lets go.
fn lock_the_shop(
    keys: Res<ButtonInput<KeyCode>>,
    mut locked: ResMut<ShopLocked>,
    shops: Query<Entity, With<Shop>>,
    mut commands: Commands,
) {
    if !keys.just_pressed(KeyCode::KeyL) {
        return;
    }
    locked.0 = !locked.0;
    for shop in &shops {
        if locked.0 {
            commands.entity(shop).insert(InteractionDisabled);
        } else {
            commands.entity(shop).remove::<InteractionDisabled>();
        }
    }
}
// ANCHOR_END: lock

// ANCHOR: fade
/// Fades the menu out with `Escape`, and despawns it once it has faded.
/// It is inert from the first frame: off the pointer, out of the tab
/// order and hidden from screen readers.
fn fade_the_menu(
    keys: Res<ButtonInput<KeyCode>>,
    menus: Query<Entity, (With<Menu>, Without<FadeOut>)>,
    mut commands: Commands,
) {
    if !keys.just_pressed(KeyCode::Escape) {
        return;
    }
    for menu in &menus {
        commands
            .entity(menu)
            .insert(FadeOut::new(0.3, AfterFade::Despawn));
    }
}
// ANCHOR_END: fade
