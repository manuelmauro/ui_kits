# Planned pages

The book is being written. The pages below aren't written yet: the
sidebar shows them greyed out, and this page says what each will cover.
When one is written, its plan moves out of here and into the page.

## Getting started

### Adding a kit to a game

How a game depends on a kit before the crates are published: by git
revision, with `neon_ui` or `pastel_ui` pinned to one `rev` (the kit
re-exports everything a game needs from `headless_ui`), and the Bevy features
the game must turn on itself, since the kits enable only what they use
and leave rendering and a window backend to the game. It will cover the
plugin groups (`NeonUiPlugins`, `PastelUiPlugins`), what they add that
`DefaultPlugins` leaves out, how to disable `ResponsivePlugin` in a game
that sets `UiScale` itself, and loading the fonts before the first
screen.

### Choosing a kit

neon_ui and pastel_ui side by side: the same screen in each, what each
kit has that the other lacks (neon's dropdown, charts and displays;
pastel's patterns and calligraphy), and what stays the same whichever
you pick, because both are drawn over one headless core: the role names
of the palette (chrome, pointer, forward), the controls' conventions,
and how they behave to the finger, the mouse, the keyboard and the
screen reader.

### The showcase

The `showcase` app, which shows the `screens` crate's screens in a
window: `just showcase pastel`, `just showcase neon` and `just showcase
gallery`. It will cover building it for the web (`just web`), capturing
a screen in headless Chrome (`just screenshot`), timing it drawn for
real (`just bench-render`), and running the book's own examples (`cargo
run -p showcase --example book_neon`).

## Concepts

### Controls and their parts

How a kit's controls are built and how a game sets them up. Controls are
scene components with props (`@NeonTextButton { @label: "PLAY" }`);
their state usually lives on the headless part they come with, which you
patch in the same scene (`Stepper { value: 3, min: 1, max: 9 }`, `Pager
{ pages: 4 }`, `Choice { selected: 1 }`), neon's dropdown keeping its
choice on the control (`NeonDropdown { selected }`). It will cover
controlled widgets (`ValueChange<bool>` for checkboxes,
`ValueChange<i64>` for steppers, `ValueChange<usize>` for headless_ui's
`Dropdown`, and the `*_self_update` observers that accept every change),
the kits' choices and dropdowns, which choose themselves and trigger
`ChoiceChanged`, `Activate` and `PageChanged`, turning a control off
with `InteractionDisabled`, and tap-to-activate against
`ActivateOnPress`.

### Mobile-first dp layout

The units and minimums both kits keep: every size in dp (Bevy's logical
pixels) at `UiScale` 1, touch targets of at least `TARGET_MIN` (48 dp)
both ways, no text under 12 sp, the type tokens in rem scaled by the
player's `TextScale` (1.0 to 2.0), the `WindowClass` size classes
(compact, medium, expanded, as in Material 3), and the bounded fallback
scale under `MIN_LAYOUT_WIDTH` (360 dp), never below ×0.85. It
summarises the accepted [mobile-first
ADR](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/mobile-first-dp-layout.md)
for someone laying out a screen.

### Taps, drags and drag areas

How scrolls, page swipes and carousels share the finger with the
controls inside them. A control activates on a tap (when the finger
lifts on it; sliding off cancels), a drag past `DRAG_SLOP` scrolls
without pressing what it started on, and an area follows one finger at a
time, handing its drag to a finger left on it. It will explain which
controls an area holds off, why they still look enabled, what
`ActivateOnPress` does inside and outside an area, and how nested areas
pick who takes a gesture, from the [one-finger
ADR](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/follow-one-finger-per-drag-area.md).

### Popups

What a popup is in these kits: a UI root of its own, drawn over the
window, tied to the node it is for by `PopupOf`. It will cover why a
dropdown's list is a root rather than a child, how a fade or a
focus-within ring reaches a popup through `PopupOf` as it reaches
children through `ChildOf`, placement inside the safe area
(`DropdownPlacement`), and which camera a root popup is drawn by, from
the [popups
ADR](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/popups-are-roots-under-their-owner.md).

### Fades and inert subtrees

`FadeOut`: what it fades (every colour Bevy's UI draws, on the node and
everything under it, popups included), what it makes inert from its
first frame (off the pointer, out of the tab order and directional
navigation, focus let go, hidden from screen readers, as HTML's
`inert`), how fades inside fades multiply, what removing one puts back,
and `AfterFade::Stay` against `AfterFade::Despawn`. It will mark which
parts change when the [used-layer
slices](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/the-kit-owns-the-used-layer.md)
land, when a node coloured only with raw components stops fading.

### Screen readers

How the kits name controls to screen readers by what they say
(`a11y::Names`), keep from them what isn't to be read
(`HiddenFromScreenReaders`, a fade, a carousel page off the keys), and
give the headless widgets their roles and states (a dropdown is a combo
box, its popup a list box of options). It will cover what a game adds
for its own nodes and how the kits' tests check the accessibility tree.

## Guides

### Building a settings screen

A whole screen, step by step, in the shape of the `screens` crate's tea
party: a title, a card of choices, checkboxes and a stepper, a pager,
and the screen's actions, inside a scroll so it fits any window and any
text size. It goes further than the quick start: laying out with
`row_gap` and padding in dp, grouping in panels or cards, and wiring
each control's event to the game's state.

### Palettes and tints

Restyling a kit by inserting its `Palette` resource before the first
screen spawns: the roles each kit's palette has, `Tint` (a role or a
fixed colour, with an optional alpha), `theme::themed` and
`theme::tinted` for a game's own nodes, which follow a later palette
change and which keep the palette they spawned with, and the contrast
tests a palette is expected to pass.

### Writing a skin

Making a game's own `Skin`: four `Look`s (idle, hover, press, disabled)
built from the kit's looks with struct update syntax, `Skin::still` for
something that doesn't react to the pointer, `skin::skinned` to draw any
node with a skin, and `SkinEasing` for how fast looks ease. Each kit's
`Look` has its own fields: glows and a stripe in neon, patterns,
shadows, lift and tilt in pastel.

### Fonts and text size

The `Fonts` resource of each kit, the faces they embed (Rajdhani in
neon; Nunito, Dancing Script and Great Vibes in pastel), swapping them
for a game's own, loading them before the first screen so no frame shows
without text, and filling `TextScale` from the OS text size or an in-app
setting so every token follows it.

### Scrolling content

Putting content that may not fit in a `NeonScroll` or a `PastelScroll`
with `Node { flex_grow: 1., min_height: px(0) }`: touch drags, the mouse
wheel and the trackpad, flings, the overscroll glow at either end, and
why a screen root never grows with its content. It will explain the
`ScrollFeel` a fling follows, from the [fling
ADR](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/fling-as-each-platform-flings.md):
Android's on Android, desktops and the web (the release speed from a
least-squares fit of the last 100 ms of moves, and `OverScroller`'s
spline, so a hard flick goes far and stops quickly), Apple's on Apple's
platforms (`UIScrollView`'s exponential glide at its normal rate), how a
game inserts the other, and why a finger still for 40 ms before it lifts
doesn't fling.

### Carousels and page swipes

`Pager`, `PageSwipe` and `Carousel` from the headless core: turning
pages with buttons, keys or a swipe, `SWIPE_DISTANCE` and
`FLICK_VELOCITY` (a swipe's speed measured as the `ScrollFeel`
measures a scroll's), a carousel's `pan()` for a game to follow, spawning
only the pages near the pan, `CarouselFocus`, nesting carousels, and
`ReducedMotion` to have carousels cut instead of slide.

### Choices, dropdowns and Back

Picking one of a few options with a choice, or one of a list with neon's
dropdown; both trigger `ChoiceChanged`, so one swaps for the other, and
an observer may refuse a choice by setting it back. It will cover
replacing a dropdown's `DropdownOptions` while it is open, and closing
open dropdowns first from a platform Back handler with
`OpenDropdowns::close_all`.

### Fading screens in and out

Moving between screens with `FadeOut`: fading the old screen while the
new one spawns, keeping the old one inert as it goes, and what happens
to focus. It will be revised as the used-layer slices land, since from
then on a node under a fade fades only if it is coloured through the
kit.

### Window classes and narrow windows

Reading `WindowClass` to switch a screen's arrangement (a column on a
compact phone, side-by-side panes on a medium or expanded window),
capping content widths, and what the kit does below `MIN_LAYOUT_WIDTH`.

### The safe area on Android and iOS

Keeping screen roots clear of notches and rounded corners:
`SafeAreaRoot`, how the inset is read from winit's window on iOS, and on
Android the native `setSafeArea` the activity calls, exported from the
game's crate with `export_android_safe_area!`.

### Charts and displays

neon_ui's display widgets: `NeonChart` (lines, steps and glowing markers
over scaled axes, with `Scale`, `Axis`, `Ticks` and `Format`),
`NeonLegend`, `NeonBar`, `NeonMeter`, `NeonStat`, `NeonDots` and
`NeonTable`, and how each one redraws when its value or its laid-out
size changes.

### Using the kits beside bevy_feathers

Adding a kit to a game that also uses Bevy's own `bevy_feathers`:
disabling the `TabNavigationPlugin` and `CursorIconPlugin` the kit's
plugin group adds, which `FeathersPlugins` adds too, and where the two
models of colour differ (feathers' `Propagate<TextColor>` and the kit's
content painting would fight over a node that has both).

### Building a kit on headless_ui

What a third kit has to do to sit on the headless core, from
headless_ui's own contract: add `HeadlessUiPlugin`, require
`VisualState` and `ContentInk` on its looked widgets, ease its look
towards the `VisualState` in `UiPhase::Looks`, paint content through
`ContentPainter` whenever it writes a widget's ink, and keep `FocusRing`
and `OverscrollGlow` in step with its palette.

## Reference

### Plugins

Every plugin and plugin group in the workspace, what each adds, and
which a game adds: `NeonUiPlugins` and `PastelUiPlugins` (each with
`TabNavigationPlugin`, `CursorIconPlugin` and `ResponsivePlugin`),
`NeonUiPlugin` and `PastelUiPlugin` alone, `HeadlessUiPlugin` (safe to
add more than once), and the narrower plugins a test may add on their
own, such as `AnimPlugin` and `HeadlessPlugin`.

### UiPhase

The twelve variants of `UiPhase` (each kit's `schedule::UiPhase`) in the order
they run, each with its schedule, what Bevy set it is ordered against,
what the kits do in it, and what a game's system placed before or after
it can rely on. A reference companion to [The frame
schedule](../concepts/frame-schedule.md).

### Tokens

The mobile-first tokens shared by both kits, from `headless_ui::tokens`
and re-exported by each kit's `theme`: touch targets (`TARGET_MIN`,
`TARGET_COMFORT`, `TARGET_GAP`), spacing, the type scale in rem, and
`TextScale`, plus each kit's own tokens on top (corner radii, glow
radius).

### headless_ui

The modules of the headless core, one entry each: `headless`,
`interaction`, `paint`, `redraw`, `scroll`, `overscroll`, `anim`,
`popup`, `focus`, `safe_area`, `layout`, `tokens`, `a11y`, `schedule`
and `color`, with the public types a game or a kit reaches for and a
link to the API docs.

### neon_ui

The modules of the neon kit (`theme`, `skin`, `controls`, `containers`,
`scroll`, `chart`, `display`) and the shared ones it re-exports under
the same paths, with the kit's skins (`skin::ROW`, `ROW_ACCENT`,
`ROW_SELECTED`, `ROW_INERT`, `KEY`, `KEY_QUIET`, `TOGGLE_ON`,
`TOGGLE_OFF`, `DISABLED`) and the roles of `Palette::NEON`.

### pastel_ui

The modules of the pastel kit (`theme`, `pattern`, `calligraphy`,
`skin`, `controls`, `containers`, `scroll`) and the shared ones it
re-exports, with the kit's skins (`BUTTON`, `BUTTON_FORWARD`, `KEY`,
`QUIET`, `CHIP_ON`, `CHIP_OFF`, `DISABLED`), the patterns, the swashes,
and the roles of `Palette::PASTEL`.

### Supporting crates

The crates no game depends on: `screens` (whole screens in each kit,
which the showcase shows, the tests pin and the benchmarks time),
`ui_testkit` (windowless apps on a fixed clock and a scripted finger),
`benches` (frame times and memory, with nothing drawn) and `showcase`
(the screens in a window, on the web, and timed drawn for real).

## Contributing

### Working in the repository

The workspace's layout and its `just` recipes: `just ci` (format, clippy
with the kits' own Bevy features and then with the tests' and the
showcase's, and the tests), `just snapshots`, `just mutants-diff` before
pushing a change to the kits, and why the showcase is left out of the
default members.

### Measuring performance

The three layers in which the kits' cost is measured, from the
[performance
ADR](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/measure-performance-in-three-layers.md):
counts of per-frame work pinned in the tests (the only layer that can
fail a check), frame times and memory headless in `benches` (`just
bench`, `just bench-memory`), and real rendering in a scripted showcase
run (`just bench-render`), with how to compare a change against a
baseline.

### Recording a decision

How decisions are kept in `docs/adr` with
[arkouda](https://github.com/manuelmauro/arkouda): finding what was
already decided (`arkouda list -l` for every record, its type and
status; `arkouda section <name>` for one record's decision), proposing a
new ADR, accepting or superseding one, and when a change needs one at
all.

### Writing this book

How the book is built (`just book`, which needs mdBook) and how its code
stays honest: every example lives in
`crates/showcase/examples/book_*.rs` and is included into the pages with
`\{{#include}}`, so `just ci` compiles it, and `just ci` also checks
that every include, anchor and link in the book resolves (`just
book-check`). It will also give the house style: the repository's terms
(dp, skins, parts, phases, holders), second person, and present tense
for what the code does today, with each change still to land named by
its slice.

### How the kits test themselves

How the kits test themselves, without a window or a renderer:
`ui_testkit`'s headless and layout apps on a fixed 60 fps clock, and its
scripted finger, which touches, drags and lifts. It will show a test
that taps a button on a screen from the `screens` crate and checks what
changed. `ui_testkit` is a development crate, not one a game depends on.
