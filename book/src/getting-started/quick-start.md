# Quick start

In this page you put a screen on a window: a title, a panel with a
checkbox and a stepper, and two buttons. You write it in neon first, then
in pastel, so you can see how little changes between the two kits.

If you'd rather run it before reading it, clone the repository and run
the example this page is built from:

```sh
cargo run -p showcase --example book_neon
cargo run -p showcase --example book_pastel
```

## Add the dependencies

The kits enable only the Bevy features they use. A window and rendering
are your game's choice, so your game depends on Bevy with its default
features, plus the kit, pinned to a revision:

```toml
[dependencies]
bevy = "0.20.1"
neon_ui = { git = "https://github.com/manuelmauro/ui_kits", rev = "..." }
```

For pastel, depend on `pastel_ui` instead. Cargo finds either crate by
name in the workspace.

## Add the kit

```rust,ignore
{{#include ../../../crates/showcase/examples/book_neon.rs:app}}
```

`NeonUiPlugins` adds the kit along with three plugins the kit needs:
`TabNavigationPlugin` and `CursorIconPlugin`, which `DefaultPlugins`
leaves out, and `ResponsivePlugin`, the fallback scale for very narrow
windows. If your game sets `UiScale` itself, disable that last one:
`NeonUiPlugins.build().disable::<ResponsivePlugin>()`.

The two observers are there because checkboxes and steppers are
*controlled*. A control doesn't change its own value. It triggers a
`ValueChange`, and your code decides whether to accept it.
`checkbox_self_update` (from Bevy's `bevy_ui_widgets`) and
`stepper_self_update` (from the kit's `headless` module) accept every
change. Leave them out, and write your own observers, when the game has
to approve a change first.

## Spawn a screen

These are the imports:

```rust,ignore
{{#include ../../../crates/showcase/examples/book_neon.rs:imports}}
```

And this is the screen, written with Bevy's `bsn!` scenes:

```rust,ignore
{{#include ../../../crates/showcase/examples/book_neon.rs:screen}}
```

There are four things to notice:

- **`screen_root()`** is the root of a screen. It is never larger than the
  window, and it keeps clear of notches and rounded corners on phones. If
  content may not fit (a long list, or a large text size), put it in a
  `NeonScroll` with `Node { flex_grow: 1., min_height: px(0) }`.
  Otherwise, centred content that is too tall is cut off at the top as
  well as the bottom.
- **Controls are scene components with props.** `@NeonCheckbox { @label:
  "MUSIC", @checked: true }` sets two props and leaves the rest at their
  defaults.
- **State lives on the headless part.** The stepper's value isn't a prop.
  It is on the `Stepper` part the control comes with, and you patch that
  part in the same scene: `Stepper { value: 3, min: 1, max: 5 }`. Pagers
  (`Pager { pages: 4 }`) and choices (`Choice { selected: 1 }`) work the
  same way. neon's dropdown is the exception: its choice is a field of
  the control, `NeonDropdown { selected }`, which the kit keeps in step
  with the headless `Dropdown` it comes with.
- **Buttons trigger `Activate`** when tapped. `on(...)` adds an observer
  for it to that button. `@skin: skin::ROW_ACCENT` dresses the button in
  one of the kit's skins.

Sizes are in dp, and they come from the kit's tokens rather than bare
numbers: the buttons are `theme::TARGET_COMFORT` (56 dp) tall, a
comfortable target for primary actions, and the rows are
`theme::SP_LG` (16 dp) apart. The kit already holds every control to at
least 48 dp in both directions (`TARGET_MIN`).

## The same screen in pastel

Swap the crate, the plugin group, the clear colour and a few containers.
The controls change name, but their props, parts and events stay the
same:

```rust,ignore
{{#include ../../../crates/showcase/examples/book_pastel.rs:imports}}
```

```rust,ignore
{{#include ../../../crates/showcase/examples/book_pastel.rs:app}}
```

```rust,ignore
{{#include ../../../crates/showcase/examples/book_pastel.rs:screen}}
```

A `paper()` covers the window with the page, and a `card()` replaces
neon's `panel()`. Titles are written in a face of the kit's
(`theme::flourish`, the copperplate), and the forward skin is
`skin::BUTTON_FORWARD`. pastel writes its labels in sentence case where
neon writes capitals. The props, the `Stepper` part, the `Activate`
observers and the two self-update observers are exactly as they were in
neon.

## Recap

- Add `NeonUiPlugins` or `PastelUiPlugins`, and a camera.
- Spawn screens with `bsn!`, under a `screen_root()`.
- Set a control's props with `@Control { @prop: ... }`, and its state by
  patching its headless part.
- Observe `Activate` on buttons and `ValueChange` on controlled widgets.

## Next steps

- [The headless core and skins](../concepts/headless-core-and-skins.md):
  what a control is made of, and why both kits behave alike.
- [The frame schedule](../concepts/frame-schedule.md): where to put the
  systems that change these widgets from code.
- Adding a kit to a game (planned, see
  [its plan](../contributing/planned-pages.md#adding-a-kit-to-a-game)):
  fonts, palettes and the plugin group in a real game.
