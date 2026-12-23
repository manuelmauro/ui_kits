---
type: Architecture Decision Record
title: The kit owns the used layer
description: 'Games colour nodes through components the kit defines (a widget''s Skin, a node''s Paint<C>), and the kit alone writes Bevy''s colour components and Outline, worked out from paint, focus ring and fade in BeforeLayout and FinalPaint. The hold model then keeps only what has to reach nodes the kit doesn''t paint, or what Bevy writes itself: keys, locks, taps, picking, the cursor and the screen readers'' hidden flag.'
tags: [architecture, colour, focus]
generated:
  by: arkouda/0.8.0
  at: 2026-12-19T19:43:06Z
status: stable
lifecycle: accepted
deciders: [manuelmauro]
---

# The kit owns the used layer

## Status

Accepted. It supersedes the colour and outline parts of
`hold-back-what-others-write`, and changes what two phases of
`order-the-kits-systems-by-phases` do (`BeforeLayout`, `FinalPaint`).
Every slice below has landed, and both say so (slice 5).

Slice 1 has landed: `Paint<BackgroundColor>`, its derivation in
`FinalPaint` (`headless_ui::used`), and neon's skins painting their fill.
What it found is written into the slice, into settled questions 2 and 7
and into the benchmarks below.

Slice 2 has landed: `Paint<Outline>`, `used::derive_outlines` in
`BeforeLayout`, the outline's colour in `FinalPaint`, and `Ringed` as a
plain marker; the outline is out of the hold model. What it found is
written into the slice, into the write detection under "The token
contract", into "Which phase works it out" and into the benchmarks.

Slice 3 has landed: `Paint<TextColor>`, `ContentPainter` giving each
text in a widget the widget's ink as a cover (`Inked`) and taking it back
as the text leaves, both kits' text helpers spawning painted text, and
neon's meter painting its text. What it found is written into the slice,
into "Who owns text inside a kit widget" and into what slice 4 is left.

Slice 4a has landed: `Paint<C>` for the eight bare components that
draw through `&mut C` (`OuterColor`, `BorderColor`, the two gradients,
`BoxShadow`, `TextShadow`, `StrikethroughColor`, `UnderlineColor`), each
drawn whole, its shape with its colours. What it found is written into
the slice, into "The rule" and into slice 4's split.

Slice 4b has landed: `Paint<TextBackgroundColor>`, its text's layout
marked; `Paint<TextCursor>`, a reflected mirror of `TextCursorStyle`;
and `Paint<ImageTint>` and `Paint<InlineImageTint>`, the tint of an
image and of an inline image alone. What it found is written into the
slice, into "The rule", into the write detection under "The token
contract" and into settled question 7.

Slice 4c has landed: the kits write paints, not colours. `themed` and
`tinted` give a colour component's paint, every kit writer of a colour
component writes a paint, and an `InkIcon`'s tint and an `InkMark`'s
border are the widget's ink as a cover over the part's own paint
(`Inked<ImageTint>`, `Inked<BorderColor>`, as a text's is
`Inked<TextColor>`). What it found is written into the slice,
into "The rule", "The token contract", "Who owns text inside a kit
widget" and "How the used value is worked out".

Slice 4d has landed, the breaking change: `ColourTracks` and the rest of
`anim/colours.rs` are gone, and the fade dims only what the kit draws
from a paint or covers. A raw colour under a fade is the game's, and a
debug build warns of it once per node and stay. Each faded node's share
of the fades around it is worked out once a frame, for every derivation
to read. What it found is written into the slice, into "The rule",
"Which phase works it out" and settled question 1.

Slice 5 has landed with 4d: `hold-back-what-others-write` says its
colour and outline parts are superseded, and the phases ADR's
`BeforeLayout` and `FinalPaint` rows are rewritten.

## Context

### What the hold model costs

Today the kit writes over components that the game also writes. It
records the game's value and puts it back later
(`hold-back-what-others-write`, `crates/headless_ui/src/hold.rs`). Two of
the things it holds that way are colours:

- **The fade** dims every colour Bevy's UI draws, on every node under a
  `FadeOut`. It keeps each colour as it would be without the fade, in a
  record of its own kind (`anim::ColourTracks`,
  `crates/headless_ui/src/anim/colours.rs`). It tells another's write from
  its own by change tick, or else by value, as it paints (`Shape`,
  `Brush`). It handles 15 components: `BackgroundColor`, `OuterColor`,
  `BorderColor`, `Outline`, `BackgroundGradient`, `BorderGradient`,
  `BoxShadow`, the `ImageNode` tint (through `ImageRedraw`), `TextColor`,
  `TextShadow`, `TextBackgroundColor`, `StrikethroughColor`,
  `UnderlineColor`, `TextCursorStyle` and `InlineImage` (the colour
  components among the fields of `Painted`, in `anim/colours.rs`). Three cases it can't tell apart are listed in
  `FadeOut`'s doc (`anim/mod.rs:30-131`) and tracked in #44.
- **The focus ring** holds a widget's `Outline` at `FocusRing` while it
  shows (`focus::Ringed`, `Holdable for Outline`, `hold_rings_back`,
  `crates/headless_ui/src/focus.rs:82-143`). The fade dims a held ring
  through that hold (`Held::write_over`, `hold.rs:1044-1074`;
  `anim::fade`, `anim/mod.rs:379-420`).

The defects these PRs fixed share one source: the kit writes over an
authored component and remembers what was there. Each fix closed one
lifecycle edge:

| PR | Edge | What it added |
|---|---|---|
| #55 (merged) | The game writes the component (a ring threw away the game's outline; a scroll never gave `ActivateOnPress` back) | `HeldAs::At(fn(&World))`; `Held::write_over`; `UiPhase::BeforeLayout`; two holds of the ring per frame |
| #57 (merged) | A node despawned by the game's code that a hold's own write runs | `hold::Gone` through every step; the record goes on before the kit writes |
| #60 (merged) | Observer re-entry: the record counted a holder that wasn't on the node yet | `hold::holder!`; counting by the holder's hooks; `Orphans`/`settle` |
| #61 (merged) | Entity cloning: a copy was held for good | A clone behaviour per record (`copy_record`, `copy_now`); `ColourTracks` made a record kind |
| #64 (open, `fix/filtered-clones`) | Filtered clones: a deny, an opt-in clone, `InsertMode::Keep`, a move | A stand-in component beside every part the kit may hold (`hold::Stand<K, P>`), on every node that has one, and one per colour on faded nodes |

#64 is the newest step, and it is the most expensive. The validation run
(base `origin/main` 5f3a4de against head c6ad067: three alternating
rounds, separate builds, mean of three Criterion medians) measured:

| Bench | Base (µs) | #64 (µs) | Change |
|---|---|---|---|
| `fading/neon/100` | 107.6 | 114.7 | +6.6% |
| `fading/pastel/100` | 133.1 | 139.6 | +4.9% |
| `screen_appears/neon` | 262.6 | 276.7 | +5.3% |
| `screen_appears/pastel` | 559.5 | 577.7 | +3.3% |
| `easing/pastel/100` | 108.1 | 107.6 | -0.5% |
| `idle/pastel/tea_party` | 32.1 | 32.4 | +1.0% |

On #64's head, `hold.rs` has 1959 non-test lines (1446 on main) and
`anim/colours.rs` has 907 (725 on main). The colour stand-ins add two
observers for each of the 15 colour components (`Stand::watch`, called
for each in `colours.rs`' `each_colour!`). Bevy 0.20.1 still leaves
cases the stand-ins can't cover (#45 item 11; the limits section of
`hold-back-what-others-write`). One of them involves colours: a move
under `Keep` onto a held node that has no colour of its own.

### How other frameworks do it

None of these frameworks lets a subtree effect rewrite what an author
wrote on the nodes under it. The effect is a separate input, and the
engine composes it into a value that only the engine writes.

- **CSS** separates the values an author writes from the values the
  engine works out. Authors write declarations, which give the specified
  value (css-cascade-4 §4.3). The engine works out the computed value
  (§4.4) and the used value (§4.5), and the author never writes those.
  The subtree effects are their own properties, set on the ancestor:
  - `opacity` composites an element and its descendants as a group. It
    leaves their `color` alone.
  - HTML's `inert` (HTML §6.3, "Inert subtrees") makes hit-testing act as
    if `pointer-events` were `none`. Inert nodes generally can't be
    focused, and they are not exposed to accessibility APIs.
  - `aria-hidden="true"` hides an element from the accessibility API
    (WAI-ARIA 1.2).
  Copying or removing a node takes its declarations with it, and needs
  no bookkeeping.
- **Flutter** expresses each effect as a wrapper widget above the
  subtree. `Opacity` makes its child partially transparent, at paint
  time. `IgnorePointer` makes the subtree invisible to hit testing.
  `ExcludeSemantics` drops the subtree's semantics.
- **SwiftUI** applies the effect as a modifier on a container.
  `.disabled(_:)` flows down the hierarchy as the `isEnabled`
  environment value. `.opacity(_:)` and `.accessibilityHidden(_:)` are
  modifiers too. (This is from Apple's documentation as remembered: its
  pages need JavaScript and were not read for this ADR.)
- **Godot** has two properties on `CanvasItem`. `modulate` affects the
  node and its `CanvasItem` children. `self_modulate` affects only the
  node itself. The engine composes both at draw time and keeps the
  author's colours.
- **Bevy** does this itself for visibility. `Visibility` is authored
  (`bevy_camera-0.20.1/src/visibility/mod.rs:83`), and
  `InheritedVisibility` is computed from it (`:164`, by
  `visibility_propagate_system`, `:638`). Bevy has nothing like it for UI
  opacity, picking, focus or screen-reader hiddenness (#45 items 1 and 6).

### bevy_feathers 0.20.1

bevy_feathers is Bevy's own widget kit. It splits authored colours from
used ones, but only part of the way.

- **Authored layer.** A game writes tokens:
  - `ThemeBackgroundColor`, `ThemeBorderColor`, `ThemeTextColor` and
    `InheritableThemeTextColor` are immutable components that each hold a
    `ThemeToken` (`bevy_feathers-0.20.1/src/theme.rs:190-225`).
  - The `UiTheme` resource (`theme.rs:170`) maps each token to a colour.
  - `ThemeContext(SurfaceLevel)` (`theme.rs:41`) gives the token a
    context, which can override that mapping.
- **Derivation.**
  - `update_theme` writes `BackgroundColor`, `BorderColor` and
    `TextColor`, but only when the theme or a `ThemeContext` changes
    (`theme.rs:233-284`). It runs in `UiSystems::Prepare`
    (`lib.rs:107`).
  - `Insert` observers derive a token's colour as the token is put on
    (`theme.rs:286-347`).
  - Inheritable text colour is propagated with Bevy's
    `Propagate<TextColor>` (`theme.rs:345`, `lib.rs:82`).
- **Where it falls short:**
  - **A game's write isn't detected.** A game that writes
    `BackgroundColor` on a themed node keeps its colour until the theme or
    the context changes. At that point the theme silently wins.
  - **The widget overwrites the game's token.** A button's visual state
    changes the authored token itself: `set_button_styles` inserts
    `ThemeBackgroundColor(bg_token)` on hover, press and disable
    (`controls/button.rs:235-274`). The same function writes
    `EntityCursor` every time (`button.rs:276-279`). A game's token on a
    button is gone at the first hover.
  - **The focus ring clobbers the game's outline.**
    `manage_focus_indicators` inserts an `Outline` on each lit indicator
    and removes `Outline` from every other one (`focus.rs:62-66, 77-81,
    87-91`). So a game's outline on any indicator is gone at the first
    focus change, even on an indicator that is never focused. This repo
    had the same defect, and #55 fixed it with a hold.

### How the kits colour widgets today

- **Palettes and tints.** Each kit has a `Palette` resource of roles and
  a `Tint` (a role or a fixed colour, optionally with a new alpha):
  `neon_ui/src/theme/palette.rs:107, 213` and
  `pastel_ui/src/theme/palette.rs:94, 174`. `themed` and `tinted` resolve
  them into a raw Bevy component as the scene spawns
  (`neon_ui/src/theme/palette.rs:318-331`). After that, only skins and
  the kit's own updates follow a palette change
  (`neon_ui/src/theme/mod.rs:10-15`).
- **Skins.** A `Skin` gives a widget one `Look` per visual state, in
  tints (`neon_ui/src/skin/mod.rs`, `skin/look.rs`). `animate_skins`
  eases between the looks. It runs in `UiPhase::Looks` and writes the
  widget's `BackgroundColor`, `BackgroundGradient`, `BorderColor`,
  `BoxShadow` and `UiTransform` directly
  (`neon_ui/src/skin/animate.rs:128-210`). pastel's skins also write
  their pattern layers' tint through `ImageRedraw`
  (`pastel_ui/src/skin/animate.rs:123, 200`).
- **Content.** `ContentPainter` colours the text, `InkIcon`s and
  `InkMark`s under a widget with its `ContentInk`. It stops at
  `OwnTextColor` and at nested widgets (`headless_ui/src/paint.rs:64-110`).
  So the kit already works out an inherited text colour, then writes
  `TextColor` on every text entity and span under the widget.
- **Other writers.** Several more systems write colour components
  directly:
  - the overscroll glow's `BackgroundGradient` (`overscroll.rs:234-238`);
  - neon's checkbox (`controls/checkbox.rs:118-119`);
  - neon's meter, dots and bar (`display/meter.rs:97`, `display/dots.rs:93`,
    `display/bar.rs:77-78`);
  - pastel's pattern layers (`pattern.rs:322`).

So on kit widgets, the skin and the painter already decide the used
colour, and a game's write to those components is overwritten whenever
the look next eases. The kit's real authored layer for its own widgets
already exists: `Skin`, `Look` and `Tint`. It is missing in two places:
the fade and the ring, which are the two places that hold colours.

## Decision

### The rule

There are three layers, named as in CSS:

| Layer | Who writes it | What it is |
|---|---|---|
| **Specified** | The game | On a kit widget: its `Skin` and props, and the resources `Palette`, `FocusRing`, `SkinEasing` and `OverscrollGlow`. On any node: `Paint<C>` for each colour component `C` it wants drawn |
| **Computed** | The kit's look systems | `Paint<C>` on the parts the kit draws (a skinned widget's fill, frame and glow, a pattern layer's ink, a checkbox's box, a bar's fill, the overscroll glow, every node a kit spawns in a palette colour), and a cover over the paint of the text, icons and marks under a `ContentInk` widget, from the widget's ink (`Inked<C>`, for each part's `C`), resolved from the palette and eased between looks |
| **Used** | The kit's derivation, and nothing else | Bevy's `C`, worked out from `Paint<C>` and the focus ring, then dimmed by the fade |

`Paint<C>` is one generic component in `headless_ui::paint`, the module
that already holds `ContentInk`. It holds the value of the Bevy component
that a node is drawn in, before the fade and the ring: one of the 15
components the fade handles today, which are the colour components
among the fields of `Painted`, in `anim/colours.rs`. That component is
`C` itself, but for three (slice 4b): an image's and an inline image's
tint, which are the paint's alone (`ImageTint`, `InlineImageTint`,
below), and a text cursor's style, which Bevy doesn't reflect
(`TextCursor`, a mirror of it). The component a paint is drawn into is
its `Paints::Target`.

- **`Paint<C>` brings `C`.** It requires its target through its type
  parameter, as `#[require(C)]` would (settled question 7). A tint
  brings nothing.
- **Only what is derived can be painted.** `C` is bound by a sealed
  trait, `paint::Paintable`, implemented for each component as its slice
  derives it: after slice 4b, `BackgroundColor`, `OuterColor`,
  `BorderColor`, `Outline`, the two gradients, `BoxShadow`, `TextColor`,
  `TextShadow`, `TextBackgroundColor`, `StrikethroughColor`,
  `UnderlineColor`, `TextCursor`, `ImageTint` and `InlineImageTint`. A
  `Paint<ImageNode>` or a `Paint<TextCursorStyle>` doesn't compile,
  rather than being accepted and ignored.
- **A paint is drawn whole.** Its colours are dimmed, and the shape they
  are in (a shadow's offset and blur, a gradient's angle and its stops'
  places, how many shadows or stops there are) is drawn as the paint has
  it: what `used::Derived::REST` says (`Rest::Drawn`). An outline's
  width and offset are the exception, laid out by `derive_outlines`
  (`Rest::LaidOut`).
- **The image tint.** For the `ImageNode` tint, the paint is the tint
  alone. A whole `ImageNode` would copy the handle, and a write to it makes
  Bevy measure the image again (#45 item 5). Slice 4b decided the type:
  `paint::ImageTint(Color)`, a type of the kit's that is no component,
  painted as `Paint<ImageTint>`, drawn through `ImageRedraw` into the
  image's `color`. Not `Paint<ImageNode>` with its colour alone drawn:
  the game would have to give a whole image to say a colour, the
  paint's image would be one more thing on the node that means nothing,
  and the paint would bring a default `ImageNode`, which requires a
  `Node` and makes a UI node of what it is put on. An `InlineImage` is
  painted the same way, as `Paint<InlineImageTint>`: Bevy reads its image
  and size before layout (`update_inline_image_boxes`), so a paint of
  them, drawn in `FinalPaint`, would lay a new size out a frame late. A
  tint is the one paint that is part of a component the game writes
  the rest of: its image, crop, flip and size are the game's, written
  as it likes; the tint brings no image, and an image taken away is not
  given back.

The kit owns `C` on a node in two cases:

- the node has `Paint<C>`;
- `C` is `Outline` and the node is a `FocusIndicator` or a
  `FocusWithinIndicator`.

The kit writes a colour component nowhere else. A colour component a
node has without its paint, where the kit doesn't own it, is the
game's, and no fade dims it: a debug build warns once of each node under
a fade with one in a colour that shows, naming the paints to give it
(slice 4d).

### The token contract

**What a game writes:**

- **To restyle a kit widget,** its `Skin` (looks in the kit's `Tint`s,
  which follow the palette) or its props. This is the same as today.
- **To give text inside a kit widget its own colour,** `OwnTextColor` and
  `Paint<TextColor>` on that text. This replaces `OwnTextColor` with a raw
  `TextColor`.
- **To colour any other node that a fade or a ring may reach,**
  `Paint<C>`. It can use a fixed colour, or the kit's `themed`/`tinted`
  helpers. Those helpers then produce `Paint<C>` for a colour component,
  resolved from the palette as the node spawns, as today.
- **To give a focus indicator an outline of its own,** `Paint<Outline>`.

**What a game must not write:**

- a colour component `C` on a node that has `Paint<C>`, or that the kit
  covers (an inked text's `TextColor`, an inked mark's `BorderColor`, an
  inked icon's tint); of an image with a
  `Paint<ImageTint>` or an `InlineImageTint`, the tint, and nothing else
  of it (a whole image inserted over a painted one writes its tint);
- `Outline` on a focus indicator;
- `Paint<C>` on a part the kit paints: a skinned widget's own node for
  the components its skin draws;
- a text's, an icon's or a mark's `Inked<C>` (`C` its `TextColor`,
  `ImageTint` or `BorderColor`), which the kit gives and takes back.

A `Paint<TextColor>` on text inside a widget is not on this list: the
kit never writes it, and draws the widget's ink over it while the text
is there (below).

**What happens if it does:** the kit wins, in the same frame, and a
debug build says so.

- **Before `FinalPaint`.** The derivation finds `C` changed (Bevy's
  `Changed<C>`, which ignores the derivation's own writes from its last
  run). It works out the used value again from the inputs. If the value
  found differs, it writes the derived one over it. So a write made
  before `FinalPaint` never reaches extraction. A write to an outline's
  width or offset made before layout is undone in `BeforeLayout`. Taking
  `C` away is a write too: the derivation gives it back, drawn, through
  its commands, which land before extraction; `derive_outlines` gives an
  outline back before layout.
- **After `FinalPaint`.** A write in `Last` after `FinalPaint` is drawn
  for one frame, then overwritten.
- **In a debug build,** the first such write on each entity and component
  logs a warning. It names the entity, the component and the `Paint<C>`
  to write instead. Release builds overwrite silently. What counts as
  another's write is a fact, not a guess. Which nodes the kit draws `C`
  on is said once, `used::Owner<C>`: the paint, what covers it (the
  ring) and the component's marks (an outline's indicator markers), and
  the derivation, the outline's layout, the fade and the paint's removal
  observer all ask it. Every kit system that writes a node's `C` where
  the kit owns it stamps the tick it drew at (`used::Drawn<C>`, one stamp
  per writer): `derive_colours::<C>`, in `used::Derive`, and, for the
  outline, `derive_outlines` in `BeforeLayout`. One check,
  `Drawn::written`, serves both. A `C` was written by someone else if it
  changed after the writer's own stamp, and after the kit came to draw
  the node, which it has since the *first* of what makes it so came; not
  at another writer's stamp; and not as the paint or the cover brought it
  (their requirement, or a spawn with them). So `derive_outlines`'
  writes in `BeforeLayout` are the kit's to `derive_colours`, and its
  writes in `FinalPaint` are the kit's to `derive_outlines`. A raw
  colour the fade dimmed before a paint was put on is the paint's to
  draw over. A write made just before the ring came, to an indicator the
  kit already drew, is still a write. `derive_outlines` marks an outline
  only as it lays it out anew, warning then of a write it lays over; a
  write that changed no width or offset keeps its own tick, so the
  colours judge it.
  A node warned of is not warned of again until it loses its paint or
  stops being an indicator: both systems share one list of the nodes
  warned of.
  A tint is the exception (slice 4b): the game writes the rest of its
  image, and Bevy marks an image as its texture loads, so the image's
  tick says only that some of it was written. A debug build keeps the
  tint `derive_colours` last drew on each node instead, and a tint
  found other than that was written by someone else (`Found::Tint`, in
  `used`); one the kit has drawn nothing on yet, as a paint or an image
  comes, is the kit's to draw over. The derivation goes over a painted
  image for a change to its `ImageNodeSize` too, the mark `ImageRedraw`
  leaves, so a tint written through `ImageRedraw`, which moves no tick
  of the image's, is undone in its frame.
- **A write to a skin's `Paint<C>`** (the third case above) is not
  detected. The skin writes over it the next time the look eases. This
  is documented on `Skin`.

Why the kit wins, and not something else:

- **Last-writer-wins would depend on timing.** The kit writes only on a
  real change (the phases ADR's rule). So a game's write would stand on
  some frames and be lost on others, depending on executor order and on
  whether the node's look, ring or fade happened to change. That is the
  ambiguity the hold model existed to remove, and the same thing
  bevy_feathers does (above).
- **A debug assert would panic on other code than the game's.** Code
  that the game didn't write, and that is correct in its own terms, would
  bring the app down. bevy_feathers in the same tree is one example: it
  propagates `TextColor` (`bevy_feathers-0.20.1/src/lib.rs:82`) and
  writes `BackgroundColor` (`theme.rs:244-262`). A colour drawn wrong for
  one frame doesn't justify a panic.
- **Detecting the write costs a change-tick check per painted component
  per frame.** Slice 1 measures that cost (see the benchmarks below). If
  idle frames get measurably slower, the fallback is to detect only in
  debug builds. That would make release builds last-writer-wins again;
  it is accepted as the fallback (see "Settled questions").

**How specified values resolve:**

- **headless_ui has no palette.** `Paint<C>` holds Bevy colours.
- **Each kit resolves its own tints.** neon's or pastel's `Palette`
  resolves a `Tint` into `Paint<C>`:
  - at spawn, through `themed`/`tinted`, for static nodes;
  - every frame the look eases, through the skin, for skinned parts.
- **A palette change** recolours skinned widgets and the shared parts
  (`light_shared_parts`, `neon_ui/src/theme/palette.rs:336`), and not
  static themed nodes. That is the same as today
  (`neon_ui/src/theme/mod.rs:13-15`).
- **No surface context.** There is no equivalent of feathers'
  `ThemeContext` or `SurfaceLevel`. No kit colours a widget by the
  surface it sits on, so that is a feature for later, not part of this
  contract.

### Who owns text inside a kit widget

A text or span inside a widget is drawn in the widget's ink, and the
ink is the kit's alone to give and take back. The game's paint is never
written.

- **The ink is a cover, not a paint.** `ContentPainter` gives each text
  and span under a widget, down to nested widgets and `OwnTextColor`,
  the widget's ink as `paint::Inked<TextColor>`: written as the ink
  changes, and inserted by command where the text has none. Since slice
  4c an `InkIcon` and an `InkMark` are inked the same way, each with a
  cover of its own (`Inked<ImageTint>` over a `Paint<ImageTint>`,
  `Inked<BorderColor>` over a `Paint<BorderColor>`, each side alike), and
  taken back the same way, or as the part loses its `InkIcon` or
  `InkMark`. The derivation draws
  `TextColor` from it over the text's `Paint<TextColor>`, if it has one
  (`impl Derived for TextColor`, covered by `Inked<TextColor>`), as the ring covers
  an outline's paint. Only `Text` and `TextSpan` nodes are inked: a node
  that merely carries a `TextColor` (one Bevy's `Propagate` colours from)
  stays the game's.
- **The kit takes the ink back as the text leaves.** A text leaves the
  widget by being moved out of it, or by being put under `OwnTextColor`
  (on itself or above); it comes back by being moved in, or by losing
  that `OwnTextColor`. `paint_newcomers` settles each of these in
  `UiPhase::Looks` as the widget is now, whatever the widget's look
  does: inked, with the ink of the nearest widget above, or not. A node
  that stops being a text or a span, its `Text` or `TextSpan` taken
  away, has the ink taken back off in that frame too, by an observer of
  each (`no_longer::<Text, TextColor>`, `no_longer::<TextSpan,
  TextColor>`, as for an icon or a mark; slice 3 left the cover on until
  4c's follow-up): it keeps the `TextColor` Bevy leaves on it and is
  then a node that merely carries one, the game's, as above. A node both
  a text and a span, which Bevy warns of, isn't provided for. A part
  made a widget itself, given `ContentInk` (a kit's widget put on a
  label or a chevron brings it), leaves the widget around it as it
  comes, by an observer (`made_a_widget`): its covers are taken back,
  and what is under it, down to nested widgets and `OwnTextColor`, is
  settled in the new widget's ink as it comes, none until its look is
  first drawn, as text moved into it would be; its look draws it from
  then on. A part made a widget before `UiPhase::Looks` is drawn by its
  look in that frame; one made after shows, for that frame, in its own
  paint, or the ink left as its own, and what is under it the same,
  until its look is first drawn in the next. That frame is the accepted
  cost of taking the ink back as the widget comes, whatever the phase,
  so that no widget ever carries the cover of the widget around it. A
  widget that stops being one, its `ContentInk` taken away,
  is settled with what it inked by `paint_newcomers`, in the ink of the
  widget around it or none, a root's too. The painter's commands land
  as the part is then: a cover is inserted, or one taken back left, only
  on a part still a text, a span, an icon or a mark, itself neither a
  widget nor kept, in a widget that has an ink with no `OwnTextColor`
  between, and in that widget's ink as the command lands (a look that
  gave its widget its first ink in that frame, after the kit settled
  the part, wrote it). So a game's command that takes a part out as the
  painter inks it, landing first, leaves no cover behind, and one that
  moves it into another widget leaves it in that widget's ink. A look
  writes its widget's ink in the world before its painter's commands
  land (`ContentPainter::paint`): a part given its first cover is given
  the ink its widget has then. Taken
  back, a text with a paint is drawn from its paint in that frame; one
  without is left the ink, undimmed, as a raw colour of its own
  (`used::uncover::<C>`, which does the same for an icon's tint and a
  mark's border), which the fade dims from there and the game writes
  as it likes. A copy of a text doesn't copy `Inked`: it is inked where
  it lands.
- **A write the game makes is never undone in silence by the ink.** A
  raw `TextColor` written on an inked text is undone in its frame, as on
  any node the kit draws, and a debug build warns once for each stay in
  a widget (since 4c's review: a text that leaves and comes back is
  warned of again, as a node painted again is). The warning
  says what to write instead: `OwnTextColor` and a `Paint<TextColor>`,
  since a paint alone would be covered (`Derived::COVERED`). A paint the
  game writes on an inked text is kept, covered, and drawn the moment the
  text leaves; no later look change writes over it.

Why this, and not the paint the kit writes over:

- **No timing dependence.** When the painter wrote the text's paint,
  a game's paint on a text in a widget stood until the next look change
  and was then lost, in every build, and a text that left a widget kept
  the kit's last ink as a paint no one could tell from a game's: the
  game's raw writes to it were undone from then on. Removing
  `OwnTextColor` repainted nothing until the look next changed. With the
  cover, every outcome depends only on where the text is: in a widget
  and not kept, it is drawn in the ink; otherwise in its own paint or
  colour. The frame a change shows in is that of `UiPhase::Looks` after
  it, as for every kit system (`order-the-kits-systems-by-phases`).
- **Marking the paints the kit gave was weighed and rejected.** A marker
  on a paint the painter inserted would let the kit take back only its
  own paints, but the painter would still write over the game's paint
  on a text in a widget, and a game's insert of a paint onto a marked
  text can't be told from the kit's without a second change tick per
  text. The cover keeps the two apart by type.
- **The cost.** A kit text spawned painted inside a widget still moves
  archetype once, as `Inked` is inserted; a raw text did before too. The
  benchmarks below measure `screen_appears/neon` for it.

### How the used value is worked out

For a node `n` and a colour component `C` the kit owns there:

1. **Computed:** `n`'s `Paint<C>`, or nothing.
   - The game writes it.
   - Or the skin writes it in `Looks`, from the look for the widget's
     `VisualState`, eased (`animate_skins`). The disabled look is one of
     those looks, not a modifier on top of them.
2. **Cover:**
   - For `TextColor` on a text under a widget (no `OwnTextColor` or
     nested widget between), the widget's ink, which `ContentPainter`
     gives the text in `Looks` as its `Inked`. It covers the text's paint
     without touching it, so the paint is drawn again in the frame the
     ink is taken back. The same for an `InkIcon`'s tint
     (`Inked<ImageTint>`, the text ink) and an `InkMark`'s `BorderColor`
     (`Inked<BorderColor>`, the mark ink).
   - For `Outline` on an indicator that shows its ring (the plain marker
     `Ringed`, put on and taken off in `FocusRings` by
     `update_focus_rings`), the outline is `FocusRing`'s width, offset and
     colour. The ring covers the paint without touching it, so the paint
     is the outline again in the frame the ring goes.
   - Otherwise it is `Paint<Outline>`.
   - On an indicator with no `Paint<Outline>`, the node has no
     `Outline`. A node that is neither painted nor an indicator is not
     the kit's, and keeps any outline it has.
3. **Fade:** `left` is the product of `FadeOut::left` over every fade
   above `n` in the `UiTree`, `n`'s own included, read from its
   `anim::Faded` (`Faded::left`). `anim::share_fades` works it out once
   a frame, before the derivation, and `anim::mark_faded` as a node is
   marked, so a node marked after `share_fades` (a fade put on, or a
   node spawned or moved under one, by a game's system in `Last`) has
   its share in that frame too.
4. **Used:** each colour of the value from steps 1 and 2 keeps `left` of
   its alpha (`paint::sealed::dim`), and every other field is
   copied as it is (an outline's width and offset in `BeforeLayout`).
   It is written only if it differs from what the node has.

No step reads what the node had before. A copy, a move, a despawn, a
deny or `InsertMode::Keep` therefore leaves the kit nothing to reconcile.
At the next derivation, the node is drawn from whatever authored
components it ended up with.

### Which phase works it out

The derivation is one module in headless_ui, `used` (crate-private). It
has two systems, one owner per field:

| System | Phase | Owns | Why there |
|---|---|---|---|
| `derive_outlines` | `UiPhase::BeforeLayout` | An `Outline`'s presence, `width` and `offset`, on indicators and on nodes with `Paint<Outline>`. A new `Outline` is inserted with `Color::NONE` | Layout reads the outline's width and offset (`ui_layout_system`). `BeforeLayout` runs after every system ordered before layout (`order-the-kits-systems-by-phases`, the `BeforeLayout` bullet), so a `Paint<Outline>` written before layout is laid out in that frame |
| `derive_colours::<C>`, one system per paintable `C`, in `used::Derive` | `UiPhase::FinalPaint` | Every colour field of the 15 components, including `Outline::color`. Each writes only `C`'s colours, in place, so the systems share no component and run side by side | Bevy reads colours only to draw them. `FinalPaint` comes after everything that spawns, moves or colours nodes in `Update` and `PostUpdate`, as `UiPhase::FinalPaint`'s doc says (`crates/headless_ui/src/schedule.rs`) |

Two Bevy facts the split rests on, in 0.20.1. Layout reads an
outline's width and offset every frame (`ui_layout_system`,
`bevy_ui-0.20.1/src/layout/mod.rs`), into the `ComputedNode`. The UI
extraction draws a node again only for a change, among them
`Changed<Outline>` and `Changed<ComputedNode>`
(`extract_uinode_changes`, `bevy_ui_render-0.20.1/src/lib.rs:439-475`),
so a derived colour is marked as changed when it changes, and only then.
Look at both again when Bevy is upgraded.

**What each system goes over in a frame:**

- every node under a fade (`anim::Faded`);
- nodes whose `Paint<C>` or `C` changed;
- nodes that came out from under a fade;
- the indicators, when the ring or `FocusRing` changed.

As slice 2 built it, `derive_outlines` goes over the nodes whose paint
or `Outline` changed or that just became painted, ringed or an
indicator; those that lost a paint, the ring, the indicator marker or
their `Outline`; and every ringed node when `FocusRing` changed. It
marks an `Outline` changed only as it lays it out anew. A component's
`used::Derived` says what covers its paint (a resource, `FocusRing` for
the outline, read for each covered node) and what marks make the kit
draw it, so one generic `derive_colours` draws both components. It
follows the cover itself: it goes over the nodes covered or uncovered
since it last ran, and every covered node when the cover changed. So a
ring that comes, goes or is restyled is drawn in that frame's
`FinalPaint`, whether or not its width changed, and a `FocusRing`
restyled after layout shows its colour in that frame on every ring, and
its width and offset from the next, when layout first sees them. A
`FocusRing` written with the value it had marks no outline.

Each faded node's share of the fades around it is worked out once a
frame, before the derivation, by `anim::share_fades`: it clears every
`Faded`'s share, then walks down from each fade through what is under
it (popups too), multiplying the fade's share into each node's, past
change detection. A node is marked with its share as it is marked,
walking up from it, so one marked after `share_fades`, at a sync point
later in `Last`, is drawn and kept as the fades around it have it, and
not taken for one no fade covers. Every `derive_colours::<C>` reads the share from the
node's `Faded` (`Faded::left`), one lookup, where each looked it up
apart by walking up the tree before slice 4d. A node no fade covers
any more is still marked `Faded` then, with no share, since the fade
lets go of it only after the derivation (`anim::let_go_of_the_unfaded`).
So the derivation goes over it with the other faded nodes, finds no
share, and draws it in full, in the frame the fade is taken away or the
node moved out. It needs no list of the nodes that came out. A settled
fade writes no `Faded`'s change tick, and the derivation writes a
colour only where it changes.

**Moved out of the derivation:**

- `update_focus_rings` stays in `FocusRings`. It now puts a marker on and
  off instead of a holder.
- The fade keeps ticking (`tick_fades`, `Behaviour`), along with what it
  holds for inertness (`hold_back::<Pickable>` in `FinalPaint`), works
  out each node's share before the derivation (`share_fades`), and lets
  go of `Faded` where no fade is left, after it.
- The skins and the painter stay in `Looks` and write `Paint<C>`
  instead of `C`.

The phases ADR's rule, "nothing layout reads is written after
`FocusRings`, except … to hold back what others wrote in
`BeforeLayout`", becomes "… or to derive the outline in `BeforeLayout`".
A system that reads a used colour after `Update` gets what the last
`FinalPaint` wrote. This is the same caveat `FinalPaint` carries today
(`schedule.rs:128-131`).

### What stays held, and why

The kit can own the used value of a component only if two things are
true:

- what the kit does to it never has to reach a node the kit doesn't
  paint;
- nothing outside the kit writes it as part of its own job.

Colours and the outline pass both tests. A node the game didn't paint
isn't faded. That is a visible flaw, but nothing breaks. Everything that
stays held fails at least one of the tests:

- **Inertness must reach every node under the subtree, and Bevy reads
  each node's own component.** A fade, or a carousel page off the keys,
  must make every node under it inert, the game's own nodes included. A
  node that stayed focusable, pickable or visible to screen readers
  would be a functional and accessibility defect. Bevy reads these per
  node:
  - picking reads each node's own `Pickable`
    (`bevy_ui-0.20.1/src/picking_backend.rs:91`, #45 item 6);
  - tab navigation reads each node's `TabIndex` (`gather_focusable`,
    `bevy_input_focus-0.20.1/src/tab_navigation.rs:331`);
  - Bevy's own UI accessibility systems write `AccessibilityNode`
    (`sync_bounds_and_transforms`, `button_changed`, `image_changed` and `label_changed`, `bevy_ui-0.20.1/src/accessibility.rs:53-170`).
- **Drag areas hold controls the kit doesn't own.** A drag area holds off
  any control on its path, including the game's own Bevy `Button`s:
  `InteractionDisabled` through `grip::HeldByDragArea` and
  `grip::UnderAnotherButton`, and `ActivateOnPress` through
  `grip::TapsInDragArea` (`crates/headless_ui/src/grip.rs:524, 611, 693`).
- **Bevy and other crates write these components themselves:**
  - `Tab` requires `TabIndex(-1)`, and `update_tablist_derived_state`
    inserts `TabIndex` (`bevy_ui_widgets-0.20.1/src/tabs.rs:84-88, 337`);
  - bevy_feathers inserts and removes `InteractionDisabled`
    (`controls/color_swatch_grid.rs:387-389`) and writes `EntityCursor`
    (`controls/button.rs:276-279`).

The exact table:

| Component | Held today by | After this decision |
|---|---|---|
| `BackgroundColor`, `OuterColor`, `BorderColor`, `BackgroundGradient`, `BorderGradient`, `BoxShadow`, `ImageNode` tint, `TextColor`, `TextShadow`, `TextBackgroundColor`, `StrikethroughColor`, `UnderlineColor`, `TextCursorStyle`, `InlineImage` | `anim::Faded`, as `ColourTracks` (dimmed) | **Derived** from `Paint<C>` and the fade. Not held |
| `Outline` | `focus::Ringed`, held at `FocusRing`; and `Faded`'s `ColourTracks`, for its colour | **Derived** from the ring or `Paint<Outline>`, and the fade. Not held |
| `Pickable` | `anim::Faded`, at `IGNORE` | Held |
| `TabIndex`, `AutoDirectionalNavigation` (`hold::Keys`) | `anim::Faded` and `carousel::OnParkedPage`, off | Held |
| `AccessibilityNode`'s hidden flag (`a11y::HiddenFlag`) | `anim::Faded`, `carousel::OnParkedPage` and `a11y::HiddenFromScreenReaders` | Held |
| `InteractionDisabled` | `grip::HeldByDragArea`, `grip::UnderAnotherButton`, `stepper::AtItsEnd`, `pager::NowhereToTurn`, `choice::OfALockedChoice`, `dropdown::LockedDropdown` | Held |
| `ActivateOnPress` (off) and `TapToActivate` (on) | `grip::TapsInDragArea` | Held |
| `EntityCursor` | `interaction::LooksDisabled`, at "not allowed" | Held for now; moves out in a later slice (see "Settled questions") |

The cursor is the one held component that might not need to be. It goes
only on widgets built with the kit's `interactive()`
(`interaction.rs:249`), and no Bevy system writes it. It stays held here
so that this decision is about colours and the outline only. Moving it to
the derived layer is left open.

The rest of the hold model, the keys, locks, taps, picking and hidden
flag, waits on Bevy:

- inherited opacity and an inert subtree switch (#45 item 1);
- inherited picking (item 6);
- clone hooks that are told what a filter left out (item 11).

### What this removes

Counted on `origin/main` (5f3a4de), with `wc -l` and `grep`:

| Where | Goes | Stays |
|---|---|---|
| `anim/colours.rs` (725 lines, no tests) | About 610 lines: `ColourTracks` and its `Thing`/`Kind` impls; the `Painting` resource; `Track`, `Shape`, `Stroke`, `Brush`, the `Canvas` trait and its two impls; the `Painted` query and its `paint`; the component numbers and `changed_since` | About 115 lines move to the derivation: `dim`, the `Colours` trait without `SHAPE`, and its 14 impls. Slice 1 moved them to `paint::sealed`; the fade keeps `SHAPE` as `Shaped` |
| `anim/mod.rs` (422 non-test lines) | `fade` and `paint` (lines 334-421, 88 lines), which the derivation replaces; the `Dimmed` alias; `ColourTracks` in `Faded`'s holds (`anim/mod.rs:176`) | The fade's clock, its observers, and inertness |
| `focus.rs` (210 non-test lines) | About 30 lines: `Holdable for Outline` (88-96), `hold_rings_back` (132-143), `hold::watch::<Ringed>` (109), `hold_back::<Outline>` in `FinalPaint` (125-128). `Ringed` becomes a plain marker, not a holder (82-86) | `update_focus_rings`, `FocusRing`, the indicators |
| `hold.rs` (1446 non-test lines) | `Held::hold_at` and `Held::write_over` (1029-1074, 46 lines), which only the ring and the fade's ring path call | The rest. The remaining kinds still need records, stages, copies, orphans and `settle`. `HeldAs::At`'s read from the world served only the ring (`focus.rs:95`), so it could become a constant again, as slice 2 made it |
| Holders, records and hooks | `Ringed`'s two hooks; `Held<Outline>`'s record and hooks; `Record<ColourTracks>` on every faded node | |
| Observers | On main: `taken::<Outline>` (from `Whole::watch`, `hold.rs:1147`). The colours have none on main, because the fade sees writes as it paints. On #64's head: the 30 colour stand-in observers and the two for `Own<Outline>` | |
| Tests | In `anim/mod.rs` (57 tests), 15 pin how the fade tells another's write to a used colour from its own, and go (listed below). In `focus.rs` (10 tests), 9 pin the game's outline under the ring, and are rewritten against `Paint<Outline>` | The 14 "*fades and comes back*" tests, each rewritten through `Paint<C>` |

These 15 `anim/mod.rs` tests go:

- `a_write_to_one_shadow_leaves_the_others_dimmed_once`
- `a_write_to_one_gradient_stop_leaves_the_others_dimmed_once`
- `a_write_to_one_border_side_leaves_the_others_dimmed_once`
- `a_shadow_taken_away_under_a_fade_leaves_the_rest_dimmed_once`
- `a_component_taken_away_under_a_fade_leaves_the_rest_dimmed_once`
- `colours_alike_but_for_alpha_come_back_each_as_it_was`
- `a_colour_copied_from_another_as_shown_is_the_writers`
- `a_side_copied_from_another_as_shown_is_the_writers`
- `a_side_cleared_beside_one_the_fade_shows_so_stays_clear`
- `a_stop_taken_away_under_a_fade_leaves_the_rest_dimmed_once`
- `a_write_to_one_of_colours_alike_but_for_alpha_leaves_the_others_as_they_were`
- `a_colour_written_as_the_fade_shows_it_is_the_writers`
- `a_write_beside_a_colour_leaves_the_colour_as_the_fade_has_it`
- `an_outline_written_just_before_the_fade_is_held_back_and_kept`
- `a_colour_written_just_before_a_faded_node_is_copied_is_the_copys`

Three of the nine focus tests write the used `Outline` directly:

- `an_outline_written_as_the_ring_goes_is_the_widgets`
- `a_ring_written_each_frame_before_layout_is_laid_out_as_the_ring`
- `a_field_of_a_ring_written_under_a_fade_is_written_undimmed`

They become tests that such a write is overwritten in its frame.

The derivation and `Paint<C>` add code that isn't counted here. Each
slice's PR reports what it adds and removes.

### What happens to #64

**Narrow it; don't close it.** Its fixes for held components are still
needed, because those components stay held and this decision fixes
nothing about them:

- a deny, or an opt-in clone, of a part held off (keys);
- `Keep` over a held node, and `Keep` from a free node onto a held one
  (locks, `Pickable`, the cursor, the hidden flag);
- a move under `Keep`, and a move that leaves a held-off part behind;
- an opt-in copy of a game's holder and its part (the mark);
- a record taken off with what it holds;
- the stand-ins' lifecycle for those parts.

Once this decision is accepted, these parts no longer apply:

- the colour stand-ins (`Stand<ColourTracks, C>` for the 15 colour
  components) and their observers;
- `Own<Outline>`, which goes once `Outline` is no longer `Holdable`
  (slice 2);
- six colour tests, which become the red tests of slices 1 and 4,
  rewritten through `Paint<C>`:
  - `anim::a_faded_node_that_loses_a_colour_loses_its_stand_in`
  - `anim::a_faded_node_whose_record_a_move_took_is_copied_as_the_game_had_it`
  - `anim::a_colour_the_clone_left_out_is_the_faded_nodes_own`
  - `anim::a_keep_clone_over_a_faded_node_gives_it_the_colours_it_lacks`
  - `anim::a_keep_clone_takes_only_the_colours_it_wrote`
  - `anim::a_copy_dims_each_colour_it_wrote_as_the_fade_it_lands_under`

The narrowed #64 is benchmarked again before it merges. This ADR doesn't
claim it costs less: the per-part stand-ins for keys, locks, taps,
picking and the cursor stay.

The colour defects #64 fixed stayed on main, #64 narrowed, until slice
4d removed `ColourTracks`, and with it the colours' record a clone
could get wrong.

### Settled questions

Questions this decision raised, and how they were settled when it was
accepted:

1. **A node under a fade that has raw colours and no `Paint<C>` stops
   fading from slice 4 on.** The other two options each bring back what
   this decision removes. Adopting the raw colours into a paint as the
   fade starts records what the node had, which is the hold, and brings
   back #61's copy defect. Keeping `ColourTracks` for those nodes keeps
   the whole mechanism. Debug builds warn once per such node, naming
   `Paint<C>`. Slice 4d settled what "once" and "such" mean: once per
   stay under a fade, and again once it has come out and gone under one
   again; for a colour component the kit doesn't own there (no paint, no
   cover, not an indicator's outline) in a colour that shows, so not the
   clear background and border Bevy's `Node` brings. Only subtree
   opacity in Bevy (#45, item 1) would fade such nodes without the kit
   recording their colours.
2. **Detecting a game's write to a used component falls back to debug
   builds only**, if slice 1's benchmarks show an idle cost. Release
   builds are then last-writer-wins. Slice 1 measured
   an idle cost of about 1% for the detection on fully painted lists,
   and kept it in release builds (see "Benchmarks").
3. **The cursor moves out of the hold model in a later slice.** It
   passes this decision's test for leaving the hold. It stays held now
   only to keep the first slices narrow.
4. **#64 is narrowed first.** The colour defects with filtered clones
   that it fixes stayed on main until slice 4d removed them by design.
5. **One generic `Paint<C>`, no role tokens and no surface context.**
   Static themed nodes still don't follow a palette change, as today.
6. **A clone that denies `Paint<C>` but copies `C` copies the drawn
   colour**, dimmed or ringed, as a raw colour. This is documented
   behaviour, not a defect: the clone was told to copy the used value
   and not the specified one.
7. **`Paint<C>` requires `C` through its type parameter**, as slice 1
   checked in bevy_ecs 0.20.1's source and pinned in tests. The derive
   emits `required_components.register_required::<C>(<C as
   Default>::default)` for `#[require(C)]`
   (`bevy_ecs_macro_logic-0.20.1/src/component.rs:276-289`), inside the
   generic `impl<C: …> Component for Paint<C>` (`:360-369`), so each
   `Paint<C>` registers its own `C`. No hook is needed. Since slice 4b
   that impl is written by hand, and the same call is made by each
   paint's type (`Paints::bring`), as it requires its target: the
   derive's `#[require]` takes only a type it names (`syn::Path`,
   `:629-631`), and a tint brings nothing and a `TextCursor` brings
   Bevy's `TextCursorStyle`. `used`'s `drawn_as_itself!` writes `bring`
   for each component that is its own paint, from `derived!`'s lists;
   the four other paints write theirs beside how they are drawn. The
   impl's clone behaviour is the derive's for a `Clone` component,
   `ComponentCloneBehavior::clone`, not the cloner's default, which a
   game may set (`used::tests::a_clone_copies_a_paint_whatever_its_default`).
   So a clone that denies the target
   denies the paint too, as `deny` adds what requires a denied
   component (`filter_deny`, `entity/clone_entities.rs:1157-1163`). That
   is the default (`attach_required_by_components`, `:1121`). A clone
   made `without_required_by_components` (`:910-915`) copies the paint,
   and the target comes back by the requirement, so the copy is drawn
   from its paint. Pinned
   by `used::tests::a_paint_brings_its_colour` and
   `a_clone_that_denies_the_colour_copies_no_paint`. One more thing the
   source shows: Bevy's `Node` requires `BackgroundColor` and
   `BorderColor` (`bevy_ui-0.20.1/src/ui_node.rs:463-477`), so on a UI
   node, denying either denies the `Node` as well. For those two, the
   paint's requirement matters only on an entity that is not a node.

### Migration, in vertical slices

Each slice works end to end, is test-first, and passes `just ci`. The
benchmarks below are run before and after on one machine. Until slice
4d, the fade kept tracking any colour component that a node had without
its `Paint<C>`, so no slice before it changed what a game that writes
raw colours sees.

1. **`Paint<BackgroundColor>`, the fade and the neon skin's fill.**
   - What it delivers: `Paint<C>`; `derive_colours` in `FinalPaint` for
     `BackgroundColor` only; neon's `animate_skins` writes
     `Paint<BackgroundColor>`; and `ColourTracks` skips a component that
     has its paint.
   - Why first: it retires the unknown that most needs answering, which
     is the cost of a per-frame derivation and of one more component per
     coloured node, over a fading list and a screen as it appears.
   - Red tests:
     - a painted node fades from its paint and comes back. Nearest wrong
       answer: a derivation that runs only on `Changed<Paint<C>>`. Ruled
       out because the frame the fade ends has no paint change;
     - a paint written under a fade fades from the new value;
     - a copy of a faded painted node, outside the fade, is drawn in full;
     - a clone that denies `BackgroundColor` copies no paint, if
       `Paint<C>` requires `C` (Bevy's `deny` also denies what requires
       the denied component). With the hook fallback, the copy is painted
       again. The slice pins whichever holds, and the ADR is updated to
       match;
     - a game's write to `BackgroundColor` on a painted node is undone in
       its frame, with a paired node that has no paint and keeps the
       write;
     - the settled-screen count test (`measure-performance-in-three-layers`)
       still finds no change.
   - What a game sees: nothing, unless it writes `BackgroundColor` on a
     skinned widget, which the skin already overwrote.
   - **What landed.**
     - `paint::Paint<C>`, reflected, and the sealed `paint::Paintable`,
       for `BackgroundColor`; `used::derive_colours::<BackgroundColor>`,
       in the crate-private `used::Derive` set, before `anim::fade` in
       `FinalPaint`; the fade's `Painted` leaves a background out where
       the node has its paint (`unpainted`); neon's `skinned` spawns
       `Paint<BackgroundColor>` and `animate_skins` writes it.
     - The shape the later slices build on. A component's colours have
       one description, `paint::sealed::Colours`, which the fade dims and
       the derivation draws a paint's into: in place, the colours only,
       and `C` marked as changed only if one changes. So
       `derive_colours::<Outline>` will leave width and offset to
       `derive_outlines`, and an image's tint can be drawn beside its
       handle. A component is made paintable by naming it once, in
       `used`'s `derived!`, which implements `Paintable` and registers
       its system, its paint's reflection and its removal observer.
       `used::UsedPlugin` is added by `HeadlessUiPlugin` and
       `AnimPlugin`.
     - The red tests, in `headless_ui/src/used.rs` unless named:
       `a_paint_brings_its_colour`,
       `a_painted_node_fades_from_its_paint_and_comes_back`,
       `a_paint_written_under_a_fade_fades_from_the_new_value`,
       `a_raw_coloured_node_still_fades_beside_a_painted_one`,
       `a_write_to_a_painted_colour_is_undone_in_its_frame` (its debug
       warning too), `a_clone_copies_the_paint_and_draws_its_own_colour`
       (the copy of a faded painted node, outside the fade, drawn in
       full), `a_clone_that_denies_the_colour_copies_no_paint`, and
       neon's `skin_motion::a_skin_paints_its_fill_and_the_kit_draws_it`
       (one writer of a skinned fill's `BackgroundColor`).
       `phases::every_kit_system_is_in_one_phase` now also looks for
       `derive_colours`, and `a_settled_screen_writes_nothing` still
       finds no change.
     - From the review: `a_paint_taken_away_under_a_fade_fades_once_and_comes_back_in_full`,
       `a_paint_put_on_a_colour_the_fade_wrote_is_drawn_without_a_warning`,
       `a_write_after_the_paint_came_in_its_frame_is_warned_of`,
       `a_write_after_the_paint_is_drawn_is_undone_in_the_next_frame`,
       `a_painted_node_under_two_fades_takes_both_shares`,
       `a_node_painted_again_is_warned_of_again` and
       `a_paint_is_reflected`.
     - One count changed: as a neon button eases, each frame writes its
       `Paint<BackgroundColor>` as well as its `BackgroundColor`
       (`counts::a_press_repaints_only_its_button_from_the_frame_it_lands`).
     - Two details the slice settled. A `C` that comes with the node, as
       the paint's requirement brings it or as a spawn gives it with the
       paint, is drawn over without a warning: no one wrote it over the
       paint. Taking the paint away leaves the node the paint's colours,
       undimmed, as its own from then on (an observer on
       `Remove<Paint<C>>`), which a fade then dims from there and puts
       back in full. Leaving `C` as it was last drawn would have the
       fade take the dimmed colour for the node's own, dim it again and
       put it back dimmed for good: #61's defect, which "Alternatives
       considered" rejects. Pinned by
       `a_paint_taken_away_under_a_fade_fades_once_and_comes_back_in_full`.
2. **The outline and the ring.**
   - What it delivers: `Paint<Outline>`, `derive_outlines` in
     `BeforeLayout`, and the outline's colour in `derive_colours`. It
     deletes `Ringed` as a holder, `Holdable for Outline`,
     `hold_rings_back`, `hold_back::<Outline>`, `Held::hold_at`,
     `Held::write_over` and the fade's ring path.
   - Red tests: the 9 focus tests above, ported. Nearest wrong answer: a
     ring that removes `Outline` from every unlit indicator, as feathers'
     does. Ruled out by an unfocused indicator that keeps its
     `Paint<Outline>`.
   - What a game sees: an outline on an indicator is given as
     `Paint<Outline>`. A raw `Outline` there is replaced, with a warning.
   - **What landed.**
     - `Outline` is paintable (`derived!(BackgroundColor, Outline)`).
       `used::derive_outlines`, in `BeforeLayout`, lays out each
       outline the kit owns: its presence, width and offset, the ring's
       on a `Ringed` indicator, else the paint's, and none on an
       indicator with neither; a new one goes in clear.
       `derive_colours::<Outline>`, in `used::Derive`, draws its colour.
       `used::UsedPlugin` is now added by `FocusPlugin` too, and sets up
       `FocusRing`.
     - `focus::Ringed` is a sparse marker that requires a clear outline
       (`Outline::new(Val::ZERO, Val::ZERO, Color::NONE)`), so an
       indicator ringed with no outline gets one as the marker goes on,
       not a frame of Bevy's default white one. Its clone behaviour is
       `Ignore`: a copy is ringed by `update_focus_rings`, as one spawned
       there would be.
     - Gone: `Holdable for Outline`, `holder!` for `Ringed`,
       `hold_rings_back`, `hold::watch::<Ringed>`,
       `hold_back::<Outline>` in `FinalPaint`, `Held::hold_at`,
       `Held::write_over`, the fade's ring path (`fade`'s rings query,
       `ColourTracks::see_through`, `PaintedItem::outline`), and so
       `Own<Outline>`. `HeldAs::At` holds a constant
       (`HeldAs::at(T)`), and a record keeps no copy of it. The fade's
       `Painted` leaves an outline out where the node has its paint or
       its ring.
     - The red tests, in `headless_ui/src/used.rs`:
       `a_painted_outline_is_laid_out_and_drawn_from_its_paint` (a
       game's `Paint<Outline>`, laid out, dimmed under a fade at its
       width and offset, and back in full), `an_outlines_width_is_laid_out_before_layout_and_its_colour_drawn_last`
       (the phase split, read between the phases),
       `a_paint_taken_away_under_a_fade_leaves_a_plain_node_its_outline_and_an_indicator_none`,
       `a_raw_outline_where_the_kit_draws_one_is_undone_and_warned_of`,
       `a_write_to_one_field_of_a_painted_outline_is_warned_of`,
       `a_clone_that_denies_a_paint_copies_its_outline_as_drawn` and
       `a_keep_clone_leaves_a_node_its_own_paint_and_draws_the_one_it_gives`.
       In `focus.rs`, the nine tests ported to `Paint<Outline>`; the
       three that wrote the used outline became
       `an_outline_written_as_the_ring_goes_is_overwritten_in_its_frame`,
       `a_ring_written_each_frame_before_layout_is_laid_out_as_the_ring`
       (warned of once) and
       `a_field_of_a_ring_written_under_a_fade_is_overwritten_in_its_frame`.
       New there: `a_copy_that_leaves_the_indicator_out_keeps_the_ring_as_drawn`
       (settled question 6, for the ring) and
       `the_kits_own_writes_to_an_outline_warn_of_nothing` (a ring over a
       painted outline and over none, coming and going, restyled and
       under a fade). In `anim/mod.rs`,
       `an_outline_written_just_before_the_fade_is_held_back_and_kept`
       goes, as listed above, and the ring under a fade is
       `an_outline_put_on_under_a_fade_is_as_faint_as_its_node`.
       `phases::every_kit_system_is_in_one_phase` now also looks for
       `derive_outlines`.
     - Two details the ADR was silent on. Taking the paint away from an
       indicator leaves its outline to `derive_outlines` (the ring, or
       none), not the paint's colours as on any other node: the kit
       still owns it. And the warnings of slice 1's tests caught too few
       about one run in fifteen, once outlines warn from two phases:
       tracing's callsite interest is one cache for every thread, so a
       subscriber of the test's thread alone could be left out of it.
       The tests now listen through one subscriber for the whole run.
     - From the review (#71): who owns a node's `C` is said once,
       `used::Owner<C>`, which the fade asks too (it had left out the
       outline of a bare indicator); the write check is one,
       `Drawn::written` (it had excused a colour written as the ring was
       restyled, or as the ring came, and anything written just before
       focus came); `derive_colours` follows the cover itself, so
       `derive_outlines` marks an outline only as it lays it out anew; a
       paint taken off with the indicator marker in one removal leaves a
       plain node the paint (`unpaint` reads the archetype the node ends
       up in); and a colour component taken off a painted node is given
       back in its frame. Pinned by
       `a_raw_write_as_the_ring_comes_or_is_recoloured_is_warned_of`,
       `a_ring_of_the_paints_size_changes_its_colour_as_it_comes_and_goes`,
       `a_ring_restyled_after_layout_takes_its_colour_in_that_frame`,
       `a_ring_inserted_again_unchanged_writes_no_outline` (in
       `focus.rs`), `a_paint_taken_away_with_its_indicator_leaves_the_node_its_paint`,
       `the_fade_leaves_a_bare_indicators_outline_to_the_kit` and
       `a_colour_taken_off_a_painted_node_is_given_back_in_its_frame`.
3. **Text.**
   - What it delivers: `ContentPainter` gives each text and span under a
     widget the widget's ink, including newcomers (`paint_newcomers`),
     as a cover over its paint (`Inked`), and takes it back as the text
     leaves. The kits' text helpers spawn text with its paint already on.
   - Red tests:
     - a span added to a kit label under a fade fades in its frame;
     - text under `OwnTextColor` keeps its own paint, with a sibling
       without `OwnTextColor` as the control.
   - What a game sees: text of its own inside a widget is given
     `OwnTextColor` and `Paint<TextColor>`.
   - **What landed.**
     - `TextColor` is paintable and covered (`derived!(bare:
       BackgroundColor; covered: Outline, TextColor)`, with `Inked` as its
       cover): a text or a span with a `Paint<TextColor>` or an `Inked`
       is drawn by `derive_colours::<TextColor>`, and the fade's `Painted`
       leaves its colour out (`Owner<TextColor>`).
     - `ContentPainter` gives each text and span under a widget its
       `Inked`, written only where the ink changes it, and inserted by
       command where there is none. The command lands before
       `FinalPaint` when the painter runs in `Update` or `PostUpdate`, as
       the kits' looks do, so the text is drawn in the ink in that frame.
       `paint_newcomers` settles text that comes in, leaves, or gains or
       loses `OwnTextColor` (see "Who owns text inside a kit widget").
       The painter still writes an `InkIcon`'s tint and an `InkMark`'s
       `BorderColor` as Bevy's components: the tint and the border are
       slice 4's.
     - neon's and pastel's `styled_text` (behind `theme::text`,
       `display`, `caption`, `hand`, `flourish`, `in_face`) spawn text
       with `tinted(color, |c| Paint(TextColor(c)))`. neon's meter writes
       its text's paint (`update_meters`).
     - The red tests, in `headless_ui/src/used.rs` unless named:
       `a_painted_text_and_span_are_drawn_from_their_paints_under_fades`
       (a game's paint on a text and on a span, under two fades, beside
       a raw span) and
       `the_fade_draws_a_painted_texts_background_again_without_a_warning`;
       the tests that hold for every component the kit draws from a paint
       are written once, generic over a `Fixture` (the node it is on, and
       its colour), and run for `BackgroundColor` and `TextColor`:
       `a_paint_taken_away_under_a_fade_fades_once_and_comes_back_in_full`,
       `a_write_to_a_painted_colour_is_undone_in_its_frame` (in `Update`
       and in `Last`), `a_clone_copies_the_paint_and_draws_its_own_colour`,
       `a_clone_that_denies_the_paint_copies_its_colour_as_drawn`,
       `a_clone_that_denies_the_colour_copies_no_paint` and
       `a_keep_clone_leaves_a_node_its_own_colours_paint_and_draws_the_one_it_gives`.
       Slice 4 adds a `Fixture` and a line to each for a component.
       In `paint.rs`, `a_widgets_ink_covers_the_text_under_it_unless_it_keeps_its_own`
       (raw and painted text under a widget, and both under
       `OwnTextColor`, as the ink changes and under a fade, with the
       game's paint kept and no warning); in neon's `widgets.rs`,
       `a_span_added_to_a_label_under_a_fade_is_inked_and_dimmed_once_in_its_frame`
       (the span's share of the ink exactly),
       `text_deep_in_a_button_follows_its_skin_unless_it_keeps_its_own`
       (ported to a paint of its own, with a raw text under
       `OwnTextColor` given nothing, in the scene as the skin first
       paints and coming later, and again as the ink changes),
       `what_comes_into_a_settled_skin_is_painted`
       (a raw and a painted newcomer), `the_text_helpers_spawn_text_painted`
       (in pastel's too) and the meter's paint in
       `a_meter_fills_to_its_value_and_follows_it`. In `anim/mod.rs`,
       `a_clear_texts_background_fades_as_bevy_draws_it` now pins the
       mark on the layout.
     - Two counts changed: as a neon button eases, its label's
       `Inked` is written as well as its `TextColor`; as a
       pastel button is pressed, whose label keeps its ink, neither is
       (`counts::a_press_repaints_only_its_button_from_the_frame_it_lands`).
     - Three things the slice found that this ADR had wrong or left out.
       The fade drew a text's faded `TextBackgroundColor` again by
       marking the text's `TextColor`, which the kit owns once the text
       is painted, so the derivation took the mark for a game's write
       and warned of it. Bevy 0.20 also draws a text again for a change
       to its `TextLayoutInfo` (`extract_uinode_changes`), whose change
       no UI system of Bevy 0.20 reads but the extraction (a game's
       `Changed<TextLayoutInfo>` does see the fade's mark), so the fade
       marks that instead, and no write check needs to excuse it. neon's meter was listed with the
       displays in slice 4, but its text comes from the text helpers, so
       once they paint, its raw write would be undone: it paints its
       text here, and its bar stays slice 4's. And a text the painter
       reaches is given its `Inked` by command, which moves its
       archetype once.
     - From the review (#73): who owns text inside a widget, as decided
       above. As first built, the painter wrote the text's paint and
       inserted one on a raw text, so a game's paint there was written
       over at the next look change; a text that left a widget kept the
       kit's paint, and a game's raw writes to it were undone; removing
       `OwnTextColor` repainted nothing until the look changed; and the
       warning on a raw write to such a text advised writing the paint,
       which the next look change would undo. The ink became a cover
       (`Inked`) the kit gives and takes back, and the warning on an
       inked text names `OwnTextColor`. The painter inks only `Text`
       and `TextSpan` nodes. Pinned in `paint.rs` by
       `a_text_leaving_its_widget_takes_the_ink_back_off`,
       `own_text_colour_given_or_taken_away_settles_the_text_under_it`,
       `a_write_to_an_inked_texts_colour_says_to_keep_its_own`,
       `a_text_spawned_into_a_widget_as_it_moves_is_inked`,
       `a_box_kept_as_it_moves_takes_the_ink_off_its_text` and
       `only_text_and_spans_take_the_ink`.
4. **Every other colour component, and every other kit writer.**
   - What it delivers: borders, gradients, shadows, the image tint (a
     tint-only paint, written through `ImageRedraw`), the text extras,
     `InlineImage`, and `TextCursorStyle`, plus pastel's skins and pattern
     layers, the glow, neon's checkbox and displays (the meter's text is
     slice 3's), `ContentPainter`'s icons and marks, and `themed`/`tinted`
     producing paints. It deletes `ColourTracks` and the rest of
     `anim/colours.rs` (above), and the 15 tests listed.
   - What a game sees: **this is the breaking slice.** A node under a
     fade that is coloured only with raw components is no longer faded.
     A debug build warns once per node.
   - **In four sub-slices**, each end to end, test-first and passing
     `just ci`; only the last changes what a game that writes raw
     colours sees:
     - *4a, the bare components `derive_colours` draws as it stands:*
       `OuterColor`, `BorderColor`, the two gradients, `BoxShadow`,
       `TextShadow`, `StrikethroughColor` and `UnderlineColor`, each
       named in `derived!`'s bare list, given an owner in the fade's
       `Painted`, and given a `Fixture` for the generic tests. Raw
       components keep fading through `ColourTracks`.
     - *4b, the components that need a write, a mark or a type of their
       own:* the `ImageNode` tint (through `ImageRedraw`, a tint-only
       paint), `TextBackgroundColor` (its text's `TextLayoutInfo`
       marked), and, as 4a found, `TextCursorStyle` and `InlineImage`
       (below).
     - *4c, the kit's writers move to paints:* pastel's skins and
       pattern layers, the glow, neon's checkbox and displays,
       `ContentPainter`'s icons and marks (as covers, like `Inked`), and
       `themed`/`tinted` producing paints.
     - *4d, the breaking change:* `ColourTracks` and the rest of
       `anim/colours.rs` go, with the 15 tests listed, and a raw colour
       under a fade is warned of once per node; with it, slice 5's
       records. `uncover`'s and `unpaint`'s docs say the fade dims what
       they leave as a node's own: that goes with the fade, and they are
       reworded with it.
   - **What `used::Derived` leaves to this slice, and why.** Slice 2's
     review asked whether `Derived` carries these components as it
     stands. Three things it doesn't, each left here on purpose:
     - *How `C` is written and marked.* `derive_colours` takes `&mut C`,
       reads `Changed<C>` and marks `C`. The image tint writes through
       `ImageRedraw`, past `ImageNode`'s change detection, and marks
       `ImageNodeSize`; a `TextBackgroundColor` needs its text marked for
       Bevy 0.20 to draw it again: since slice 3 the fade marks the
       text's `TextLayoutInfo` for that, not its `TextColor`, which the
       kit owns on a painted text, and the derivation can do the same,
       which no write check judges. The tint's paint type is not decided
       yet (settled under "The rule"), and the shape of that hook (a
       `QueryData` for the used value, with its own write, mark and
       last-change tick) follows from it, so it is added with the tint,
       not guessed now. It is local to `derive_colours` and the removal
       observer: no other code changes with it. The write check,
       `Drawn::written`, already takes the tick and not the component,
       so an `ImageRedraw` writer passes it `ImageNode`'s tick, which
       its own writes never move.
     - *A cover per node.* `Derived::cover` is given the node's covered
       component, so a cover that varies by node can read it there.
       Slice 3's `Inked` is the first: a text's ink is per widget. The
       derivation goes over a node whose cover came or changed
       (`Changed<Covered>`). An icon's tint and a mark's border, which
       `ContentPainter` writes today, follow the text: the widget's ink
       as a cover over the part's own paint, of a covered component of
       their own (an `Inked` on a text says nothing of its border), given
       through the painter's `give` (written only on a change, inserted by
       command where missing) and taken back as the part leaves.
     - *Bare components.* `derived!` writes a bare component's
       `Derived`, so each of the 12 is one name in its list. (Slice 4a
       found that is not all it takes until 4d, and that two of them
       need more: see its "What landed"; slice 4b, what a paint drawn its
       own way takes: see its.)
   - **What landed in 4a.**
     - Eight components are paintable: `OuterColor`, `BorderColor`,
       `BackgroundGradient`, `BorderGradient`, `BoxShadow`,
       `TextShadow`, `StrikethroughColor` and `UnderlineColor`. Each
       took three edits, not one name: its name in `derived!`'s bare
       list; an `Owner<C>` field beside it in the fade's `Painted`, which
       `PaintedItem::paint` hands to `unpainted` with the component (of
       the same `C`, so the two can't be mispaired) to leave it out
       where the kit draws it, until 4d deletes the fade's colour work;
       and a `Fixture`, without which the tests don't compile, since
       `each_fixture!` runs over the components `derived!` names. Bevy 0.20 draws each again for a change to it
       (`extract_uinode_changes`, `bevy_ui_render-0.20.1/src/lib.rs:439-500`,
       on the node or, for the two text decorations, on a span too), so
       `derive_colours`' own mark is enough, as the ADR expected. No kit
       writer moved, and nothing a game that writes raw colours sees
       changed.
     - A paint is drawn whole (see "The rule"): `used::Derived::REST`
       says who draws what of a component is not a colour, and
       `used::draw_into` draws it as the paint has it, from the
       derivation and from `unpaint`, for every component but the
       outline (`Rest::Drawn`); the outline's colour alone is drawn
       there (`Rest::LaidOut`), its width and offset being
       `derive_outlines`'. Only derived components say: the four not
       yet paintable decide in 4b, `InlineImage`'s image and size being
       read before layout. A component of colours alone is drawn whole
       too, which comes to the same, so there is no third answer to get
       wrong.
     - The red tests, in `headless_ui/src/used.rs`: first, the
       `Fixture`s, which didn't compile (`BorderColor: Derived` not
       satisfied, as "The rule" has it); then, with the components
       named in `derived!`, every generic test failed on behaviour, for
       two reasons in turn: each painted component dimmed twice, by the
       derivation and by the fade, until `Painted` asked its `Owner`;
       and a `Paint<BackgroundGradient>` drawn as an empty gradient,
       until the shape was drawn. The generic tests now run for every
       paintable bare component and `TextColor` (`each_fixture!`), each
       `Fixture` the whole component made from one colour: its colours
       unlike in hue and alpha (a border's four sides, two shadows, five
       stops), everything else off its default, and a reshaped variant
       where it has a shape (`Fixture::reshaped`, `None` for colours
       alone, which each fixture must say).
       Newly generic: `a_paint_brings_its_colour`,
       `a_painted_node_fades_from_its_paint_and_comes_back`,
       `a_paint_written_under_a_fade_fades_from_the_new_value` (the new
       paint reshaped), `a_raw_coloured_node_still_fades_beside_a_painted_one`,
       `a_paint_is_reflected` (with `Paint<Outline>`),
       `a_paint_taken_away_marks_its_colour_only_if_it_changes`,
       `a_write_after_the_paint_is_drawn_is_undone_in_the_next_frame`
       and `a_colour_taken_off_a_painted_node_is_given_back_in_its_frame`
       (under a fade too; the outline's is
       `an_outline_taken_off_a_painted_node_is_given_back_in_its_frame`).
       New: `a_write_to_the_rest_of_a_painted_component_is_undone_in_its_frame`
       (a shadow's offset, a stop's place, a gradient's kind, with the
       colours as the paint's, undone and warned of), and
       `a_paint_under_a_settled_fade_is_not_marked_again` (a component
       drawn whole is marked only as something of it changes, so a still
       screen is not drawn again each frame).
       `a_write_to_one_field_of_a_painted_outline_is_warned_of` now
       checks that a width written after layout stands until it is next
       laid out, the colours' draw leaving it alone.
     - Three things the slice found that this ADR had wrong or left out.
       Slice 1 drew a paint into `C` in place, the colours only, though
       step 4 above says every other field is copied: a
       `Paint<BoxShadow>` on a node with no shadow was drawn as none (the
       requirement brings an empty one), and a write to a shadow's
       offset stood. `TextCursorStyle` does not derive `Reflect` in Bevy
       0.20.1 (`bevy_text-0.20.1/src/cursor.rs:13`), so its paint can't
       be reflected as every paint is, and `Paintable` requires it: its
       paint needs a type of its own, so it moves to 4b. And an
       `InlineImage`'s paint would hold its image, width and height,
       which Bevy reads before layout (`update_inline_image_boxes`, in
       `UiSystems::Content`, `bevy_ui-0.20.1/src/lib.rs:245`, into its
       `InlineBox`): drawn in `FinalPaint`, a paint's new size would be
       laid out a frame late. It is an image with a tint, as the
       `ImageNode` is, so it moves to 4b, to be decided with the image
       tint's paint. One more for 4c: `ContentPainter` writes an
       `InkMark`'s raw `BorderColor`, so on a mark given a
       `Paint<BorderColor>` the ink is undone and warned of until the
       mark's border is a cover.
     - No count changed: no kit writer moved.
     - **4a's validation run**, base b9bc934 (`origin/main`) against
       the reviewed head (69c1b08), four benchmarks the slice's paths
       touch, two alternating rounds from separate builds, binaries
       checked to differ (shasum `8129413` against `b47a0bb`), started
       with no `rustc` running (load falling from 5 to 4). Criterion
       medians in µs, least of two; every pair of rounds agreed within
       0.5%:

       | Bench | Base | Head | Change | Base rounds | Head rounds |
       |---|---|---|---|---|---|
       | `fading/neon/100` | 119.0 | 123.3 | +3.6% | 119.1, 119.0 | 123.8, 123.3 |
       | `fading/pastel/100` | 142.3 | 147.4 | +3.6% | 142.9, 142.3 | 147.4, 147.7 |
       | `idle/neon/1000` | 582.9 | 581.2 | -0.3% | 583.5, 582.9 | 581.7, 581.2 |
       | `idle/plain/1000` | 514.7 | 510.7 | -0.8% | 515.9, 514.7 | 510.7, 513.0 |

       The fade is dearer in both kits, pastel painting nothing: its
       loop asks eight more `Owner`s per node, which 4d takes away with
       the loop. A first run had it 20% dearer (`fading/neon/100` 144.4
       µs): the review had `unpainted` ask the owner in a `filter`
       closure, and the loop lost its inlining, as in slice 1. A `match`
       brought it back to the PR's head before the review (122.6 and
       147.4 µs). Drawing `BackgroundColor` and `TextColor` whole, as
       every component but the outline now is, cost nothing measured.
       Idle frames did not move, so nothing was profiled.
   - **What landed in 4b.**
     - Four more paints, each named in `derived!`'s new `own` list (a
       component nothing covers, drawn its own way). Making a component
       paintable now takes, until 4d deletes the fade's colour work:
       - *bare or covered* (its own paint): its name in `derived!`'s
         list, which writes its `Paints` and `UsedValue`
         (`drawn_as_itself!`), and for a bare one its `Derived`; a
         covered one writes its `Derived` by hand; its `Colours`, beside
         the others in `paint::sealed`, if the fade didn't already know
         it; an `Owner<C>` field in the fade's `Painted`, handed to
         `unpainted` with its component; and a `Fixture`;
       - *own* (drawn its own way, or into another component): its name
         in the `own` list, which writes its `Derived`; a `Paints` and a
         `UsedValue` by hand, beside each other in `used` (for a paint
         of a type of the kit's, the type, with its `Default` and its
         reflection); the target's `Colours`; the `Owner` in `Painted`,
         handed to `unpainted` with the target (or, for an image, to
         `untinted`, as `ImageRedraw` is no component); and a `Fixture`.

       The four, each with all of the second list:
       - `Paint<TextBackgroundColor>`, drawn whole, as a component of one
         colour, and marked on its text's `TextLayoutInfo` as well as on
         itself, as the fade marks a raw one since slice 3; no write
         check reads the layout's tick.
       - `Paint<TextCursor>`. *Decided:* a reflected mirror of
         `TextCursorStyle`, field for field (its four colours and the
         selection's corner radius), with conversions both ways, drawn
         whole into the node's `TextCursorStyle`, which it brings. Not
         its colours alone: the radius would then be the one field of a
         paint's component the paint leaves to the game, a third answer
         beside `Rest::Drawn` and `Rest::LaidOut` with nothing gained,
         and a write to it would stand.
       - `Paint<ImageTint>` (see "The image tint" for the type and
         why), drawn through `ImageRedraw`, which marks the image's
         `ImageNodeSize` and never moves `ImageNode`'s tick.
       - `Paint<InlineImageTint>`. *Decided:* the tint alone, like the
         image's, as 4a expected: the image, width and height are read
         before layout, and stay the game's, laid out in their frame. The
         tint is drawn into the image's `color` and marked there, which
         Bevy draws an inline image again by; the mark has Bevy measure
         it again before the next layout (`Changed<InlineImage>`), which
         finds the size it had and changes nothing.
     - The hook for how a paint is written and marked, as "What
       `used::Derived` leaves to this slice" foresaw, and its shape: a
       paint's type is apart from the component it is drawn into
       (`paint::sealed::Paints`, its `Target`, and `bring`, what the
       paint brings), and `used::UsedValue` says how the derivation
       draws it: `Used`, the query for the used value; `Written`, the
       filter for a node someone else may have written (its target
       changed, and for an image its `ImageNodeSize` too); `found`, what
       such a write would show; `draw`, which writes and marks; and
       `given`, what to give back where the target was taken away (none
       for a tint). `used`'s `drawn_as_itself!` writes both, the
       `Paints` and the `UsedValue`, for every bare or covered component,
       from `derived!`'s lists, so the components that are their own
       paint are listed once; a text's background writes its own, to
       mark its layout, and so does each paint of another type. Besides
       `derive_colours` and `unpaint`, it reached the fade's
       `unpainted`, which takes the target now, and `derive_outlines`'
       write check, which passes `Found::Changed`.
     - The red tests, in `headless_ui/src/used.rs`: first, each
       `Fixture`, which didn't compile (`Derived` not satisfied, or no
       such type); then, named in `derived!`, every generic test under
       a fade found each of the four dimmed twice, by the derivation and
       the fade, until `Painted` asked its owner. Then, for each:
       `a_painted_text_background_is_drawn_again_by_its_layout` (a text
       and a span, their glyphs clear and raw) found the text's layout
       unmarked as the fade began, the background drawn as any bare
       component; `a_painted_tint_is_drawn_without_laying_its_image_out`
       found the image's tick moved, drawn through `&mut ImageNode`, and
       then, through `ImageRedraw` with the write check this ADR named
       (the image's tick), the game's crop under the fade warned of;
       `a_tint_written_through_image_redraw_over_a_paint_is_undone_in_its_frame`
       found the game's tint standing, the derivation going over a
       painted image only for a change to its `ImageNode`; and
       `an_inline_images_size_beside_a_painted_tint_is_laid_out_in_its_frame`
       (its box at the game's new width in that frame, under a fade)
       found the game's width warned of, by the image's tick. The
       generic tests now run for the four too, and three say what a
       tint does otherwise (`Fixture::WHOLE`):
       `a_paint_brings_its_colour` (a tint brings no image, and makes no
       UI node), `a_clone_that_denies_the_colour_copies_no_paint` (a
       copy that denies the image keeps the tint) and
       `a_colour_taken_off_a_painted_node_is_given_back_in_its_frame` (an
       image is not given back, and nothing is warned of).
     - Three things the slice found that this ADR had wrong or left out.
       The write check for the tint can't be the image's tick, as this
       ADR had it: the game writes the rest of the image (a crop, a
       texture, an atlas index), and Bevy marks an image as its texture
       loads, so under a fade, which draws the tint anew each frame, a
       crop was warned of as a write over the paint. The tint is judged
       by value instead, against what the kit last drew on the node, kept
       in a debug build only, where the warnings are (see "The token
       contract"). A tint written through `ImageRedraw`, the kit's public
       way to tint without layout, moves no tick of the image's, so the
       derivation follows `ImageNodeSize` too. And `Paint`'s
       `#[require(C)]` could not stay: a tint brings nothing, and Bevy's
       derive requires only a type it names, so the `Component` impl is
       written by hand (settled question 7). The warning now names the
       component written and the paint to write, which differ for these
       three (`its ImageNode was written, but the kit draws it from its
       Paint<ImageTint>`). One more for 4c, as with an `InkMark`'s
       border: `ContentPainter` tints an `InkIcon` through `ImageRedraw`,
       so on an icon given a `Paint<ImageTint>` the ink is undone and
       warned of until the icon's tint is a cover.
     - Its review found one more: an image taken off a painted node and
       another put in its place in the same frame was warned of, judged
       against the tint last drawn on the old one, which was forgotten
       only after the frame's draws; it is forgotten first now
       (`an_image_put_in_place_of_a_painted_ones_is_drawn_over_without_a_warning`,
       and, for the forgetting as the paint goes,
       `a_tint_written_while_the_paint_was_away_is_drawn_over_without_a_warning`).
       A whole image inserted over a painted one is warned of: it writes
       the tint, and no tick tells an insertion from a write, so
       `Paint`'s doc says to change an image in place, or through
       `ImageRedraw`. The cursor's mirror is now checked field by field
       against Bevy's style (`a_text_cursors_paint_is_drawn_into_bevys_style_field_for_field`):
       the generic tests read it back through the same mirror, which a
       swap of two colours both ways passed. And what feeds the warnings
       alone is noted only in a debug build, gated where it is noted
       (`used::WARNS`), not field by field.
     - No count changed: no kit writer moved, and nothing a game that
       writes raw colours sees changed. `screens`' counts, among them
       `a_settled_screen_writes_nothing`, still pass as they were.
     - **4b's validation run**, base e50de1e (`origin/main`) against
       the reviewed head (8e4f4db), four benchmarks the slice's paths
       touch, two alternating rounds from separate builds, binaries
       checked to differ (shasum `b47a0bb` against `ed291cc`), started
       with no `rustc` running (load falling from 5 to 4). Criterion
       medians in µs, least of two; every pair of rounds agreed within
       2.1%:

       | Bench | Base | Head | Change | Base rounds | Head rounds |
       |---|---|---|---|---|---|
       | `fading/neon/100` | 124.0 | 124.5 | +0.4% | 124.3, 124.0 | 125.2, 124.5 |
       | `fading/pastel/100` | 146.9 | 149.5 | +1.8% | 148.6, 146.9 | 151.4, 149.5 |
       | `idle/neon/1000` | 583.6 | 582.0 | -0.3% | 583.6, 584.4 | 582.0, 584.1 |
       | `idle/plain/1000` | 505.4 | 514.8 | +1.8% | 515.8, 505.4 | 514.8, 517.7 |

       The fade asks four more `Owner`s per node, as 4a's eight did,
       which 4d takes away with its loop; `idle/plain`'s change is
       within its base's own spread (2.1%). Nothing reached 5%, so
       nothing was profiled.
   - **What landed in 4c.**
     - *The kits write paints.* neon's and pastel's `themed` and
       `tinted` take a `C: Paintable` and give `Paint<C>`:
       `tinted(Tint::EDGE, BorderColor::all)` is a `Paint<BorderColor>`.
       Every writer moved with them (the inventory below). A game's own
       node coloured through them is painted too.
     - *Icons and marks are covered.* `BorderColor` and `ImageTint` are
       covered components, by `paint::Inked<BorderColor>` and
       `paint::Inked<ImageTint>`, as `TextColor` is by `Inked<TextColor>`
       (one generic cover since the review, below): `ContentPainter`
       gives each through `give` (written only on a change, inserted by
       command where missing), and takes it back as the part leaves its
       widget or is put under `OwnTextColor` (`paint_newcomers`, as for
       text), and as it loses its `InkIcon` or `InkMark` (an observer of
       each, `no_longer::<InkIcon, ImageTint>` and
       `no_longer::<InkMark, BorderColor>`). A part taken back
       with no paint is left the ink, undimmed, as its own: slice 3's
       `paint::uninked` became `used::uncover::<C>`, registered for each
       component whose cover is an ink (`Derived::LEAVES_ITS_COVER`;
       not the outline, whose ring leaves the indicator to
       `derive_outlines`). The derivation forgets a node uncovered
       (`Drawn::forget`, since the review, below), so a tint left as the
       node's own is not taken for a write if the node is inked again.
     - *`derived!` restructured,* as 4b's review asked: its lists
       conflated "covered" with "drawn as itself", and a tint is drawn
       its own way and now covered. Each component is named on two
       counts, how it is drawn (`itself` or `own`) and what covers it
       (`bare` or `covered`), and the outline is `laid_out` on its own,
       so `each_drawn` hands every other component to the generic tests
       (`each_fixture!`) from the macro's lists, `TextColor` no longer
       named by hand:
       `derived!(itself: { bare: …; covered: TextColor, BorderColor;
       laid_out: Outline; } own: { bare: TextBackgroundColor,
       TextCursor, InlineImageTint; covered: ImageTint; })`.
     - *Making a component paintable,* restating 4b's list for
       `derived!`'s four slots (its doc comment says the same), until 4d
       deletes the fade's colour work. Every component takes its name in
       one slot; its `Colours`, beside the others in `paint::sealed`, if
       the fade didn't already know it; an `Owner<C>` field in the fade's
       `Painted`, handed to `unpainted` with its target (or `untinted`);
       and a `Fixture`, which every slot but `laid_out` runs the generic
       tests on (`each_drawn`). Then, by slot:
       - *`itself`, `bare`:* nothing more. The macro writes its
         `Paintable`, `Paints` and `UsedValue` (`drawn_as_itself!`), and
         its `Derived` (`uncovered!`).
       - *`itself`, `covered`:* its `Derived` by hand, naming its cover
         (`Covered`, `Cover`), `COVERED`'s advice and
         `LEAVES_ITS_COVER`; the macro writes the rest, as for a bare
         one. A cover that is a widget's ink is an `Inked<C>`, which
         `ContentPainter` gives and takes back.
       - *`itself`, `laid_out`:* the outline alone, covered by the ring;
         its `Derived` by hand, and tests of its own, as it is laid out
         before layout as well as drawn.
       - *`own`, `bare`:* its `Paints` and `UsedValue` by hand, beside
         each other in `used` (for a paint of a type of the kit's, the
         type, with its `Default` and its reflection); the macro writes
         its `Paintable` and `Derived`.
       - *`own`, `covered`:* its `Paints`, `UsedValue` and `Derived` by
         hand; the macro writes its `Paintable` alone.
     - *The writer inventory,* grepped across the kits' non-test code
       for writes of `BackgroundColor`, `BorderColor`, `Outline`, the
       gradients, `BoxShadow`, `TextColor`, `TextShadow`,
       `TextBackgroundColor`, `UnderlineColor`, `StrikethroughColor`,
       `TextCursorStyle`, an `ImageNode`'s or `InlineImage`'s colour and
       `OuterColor` (spawned, or written after). On main (73e5117):

       | Writer | Wrote raw | Now |
       |---|---|---|
       | neon `skin::animate_skins` | `BackgroundGradient`, `BorderColor`, `BoxShadow` (the fill was slice 1's) | their paints; a skin swapped off a gradient takes the paint and its gradient off together |
       | neon `skin::skinned` | the same, through `themed`/`tinted` | paints, through them |
       | pastel `skin::animate_skins` | `BackgroundColor`, `BorderColor`, `BoxShadow`; the pattern layer's tint through `ImageRedraw` | their paints; the layer's `Paint<ImageTint>` |
       | pastel `skin::skinned` | the same, through `themed` | paints; its `UiTransform`, no colour, through a `template` of its own |
       | pastel `pattern::pattern_layer` | the image's tint, through `tinted` | an image with no tint and `Paint<ImageTint>` |
       | pastel `calligraphy::swash` | the image's tint, through `tinted` | the same |
       | `headless_ui::overscroll::glow_edges` | the glow's `BackgroundGradient` | `Paint<BackgroundGradient>` |
       | `ContentPainter` | an `InkIcon`'s tint through `ImageRedraw`; an `InkMark`'s `BorderColor` | `Inked<ImageTint>`, `Inked<BorderColor>` |
       | neon `Checkboxes::restyle` | the box's `BorderColor`, the mark's `BackgroundColor` | their paints |
       | neon `update_bars`, and `NeonBar`'s scene | the fill's `BackgroundColor` and `BoxShadow` | their paints |
       | neon `update_dots` | each dot's `BackgroundColor` | its paint |
       | neon chart `segment`, `marker` | `BackgroundColor`, `BoxShadow` | their paints |
       | neon dropdown `chevron` | a default `BorderColor` beside its `SkinStripe` | none: its border is the ink's cover |
       | every `themed`/`tinted` in the kits (panels, cards, paper, rules, modals' backdrops, callouts, tables, legends, tape, the dropdown's popup and rows, checkboxes' boxes, the meter's text) | the component | its paint |

       After: the kits write a raw colour component nowhere but in the
       derivation (`used`) and the fade (`anim/colours.rs`, which 4d
       deletes). `ImageRedraw` stays: the pattern layers retexture and
       crop through it, and it is a game's way to tint without layout.
     - The red tests. In `headless_ui/src/paint.rs`:
       `a_widgets_ink_covers_its_icons_and_marks_over_their_own_paints`
       (found the ink undone on a mark given a `Paint<BorderColor>`, and
       warned of, as 4a foresaw),
       `a_part_that_stops_being_an_icon_or_a_mark_takes_the_ink_back_off`
       (found the same warning, as its parts are first inked) and `a_write_to_an_inked_parts_colour_says_to_keep_its_own`
       (a raw tint written over an inked icon stood). In
       `overscroll.rs`, `a_glow_is_drawn_from_its_paint_dimmed_once_under_a_fade`
       (no paint on the glow). In `screens/tests/paints.rs`,
       `every_colour_a_kit_draws_on_a_screen_is_a_paint` (every screen,
       its neon and pastel extras, as it spawns, restyles, opens a
       dropdown and lights an edge: found every raw writer above, by
       name and node). In neon's `skin_motion.rs`,
       `a_skin_paints_its_fill_frame_and_glow_and_the_kit_draws_them`
       (slice 1's fill test, made whole; found no frame paint), and in
       pastel's `widgets.rs`,
       `a_skin_paints_its_sheet_and_its_ink_and_the_kit_draws_them` (no
       fill paint). neon's checkbox restyling raw over its new paint was
       caught by `plugin_edges::a_checkbox_restyles_as_it_is_checked_and_unchecked`
       (the write undone). The generic tests now run for `BorderColor`
       and `ImageTint` as covered components, through `each_drawn`.
     - What a game sees: the kits' `themed` and `tinted` give a paint,
       so a game's node coloured through them is drawn by the kit, and a
       raw write to its colour is undone and warned of; a closure given
       them returns the colour component, not a paint of it, and only a
       paintable one (a `themed` image or transform doesn't compile). An
       icon's tint or a mark's border written raw inside a widget is
       undone, with a warning naming `OwnTextColor`. Raw colours a game
       writes on its own nodes still fade through `ColourTracks`.
     - One count changed:
       `counts::a_press_repaints_only_its_button_from_the_frame_it_lands`.
       As a button eases, each frame now writes its `Paint<BorderColor>`
       and `Paint<BoxShadow>` as well as the components, in both kits;
       pastel's its `Paint<BackgroundColor>` too, and its pattern
       layer's `Paint<ImageTint>` beside the `ImageNodeSize` it marked
       already. `a_settled_screen_writes_nothing` and the other counts
       are as they were.
     - Its review made the three covers one, `paint::Inked<C>` for the
       `C` it covers (`Inked<TextColor>`, `Inked<ImageTint>`,
       `Inked<BorderColor>`): as three types, `InkedTint` and
       `InkedBorder` had already drifted from `Inked` (no `colour()`,
       though a game reads them). `ContentPainter` gives and takes back
       each through one `give` and one `take_back`, and one observer,
       `no_longer::<M, C>`, takes it off a part that loses its marker `M`.
       Each covered component's `Derived` is still its own, as what it is
       drawn as and what its warning says differ.
     - Its review found the slice's own tests weaker than their claims,
       and two defects:
       - `every_colour_a_kit_draws_on_a_screen_is_a_paint` saw a raw
         colour only on a node with no paint of it, and every node a kit
         spawns through `themed` or `tinted` has its paint, so a writer
         left raw after spawning is undone in its frame, unseen:
         `update_dots` put back on `&mut BackgroundColor` passed. It now
         listens for the warnings, through `ui_testkit::Warnings` (moved
         there from `used`'s tests), and asserts none, and it looks for
         the three components it had left out (an outline, a cursor's
         style, an inline image's tint), naming each node by what is on
         it. What it can't see, a raw colour equal to Bevy's default, its
         doc says.
       - pastel's skin test compared the four colours as one: a pattern
         ink written through `ImageRedraw` again passed, the others
         moving. Each must move now, between two looks that differ in all
         four.
       - A node uncovered was forgotten only in part (`Drawn::unsee`,
         which nothing pinned): one warned of stayed warned of, so a raw
         text, icon or mark warned of in a widget was never warned of
         again after it left and came back, a text since slice 3. It is
         forgotten whole now, as an unpainted one is
         (`a_raw_part_warned_of_is_warned_of_again_once_back_in_its_widget`,
         and `a_raw_part_written_out_of_its_widget_and_moved_back_is_warned_of_nothing`
         for the tint).
       - pastel's layers query required the layer's `Paint<ImageTint>`,
         so a layer whose paint a game took away was never printed again
         (`a_layer_without_its_paint_is_printed_still`); the paint is
         optional now.
       - Weighed and left: writing the layer's paint only when its ink
         changes (every other paint of the skin is written in each frame
         it eases, and the derivation marks the image only on a change);
         keying `derived!`'s test exclusion on something other than its
         `laid_out` slot (the slot holds one type, the outline, so
         nothing else can drop out by it); a helper to take a paint and
         its component off at once (a tuple removal does it, as neon's
         skin does; the book says so); and `With<ImageNode>` on the
         painter's icons (a cover waits for its image, as a paint does).
     - What this ADR had wrong or left out. Its list of the kits' other
       writers ("How the kits colour widgets today", and slice 4's
       scope) left out neon's skin frame, glow and gradient, which
       slice 1 left raw beside the painted fill; neon's chart lines and
       markers; pastel's swashes; and the dropdown chevron's raw
       `BorderColor`. And it cited `pattern.rs:322` for the pattern
       layers, which is `fit_layers`' crop, no colour: the layers'
       colour came from `pattern_layer`'s `tinted` image and the skin's
       tint through `ImageRedraw`. `themed` had one use that is no
       colour, pastel's skin transform, which a paint-giving `themed`
       can't serve. "Taken back as the part leaves" left out a part
       that stays but stops being an icon or a mark, and, since slice 3,
       a text or a span that stops being one, which kept its
       `Inked<TextColor>` for good, its colour held at the ink and the
       game's writes to it undone and warned of; found in 4c's review,
       fixed after it (`no_longer` for `Text` and `TextSpan`, pinned by
       `a_text_or_span_that_stops_being_one_takes_the_ink_back_off`).
       Its review found two more, both predating it, and fixed after
       it. Slice 3's "down to nested widgets" left out a node that
       becomes a widget or stops being one where it is: a text, an icon
       or a mark made a widget kept the cover of the widget around it
       for good (the painter's marks even filtered widgets out, so the
       cover couldn't be taken back), its own look covered, the game's
       writes to it undone with a warning to give it `OwnTextColor`;
       and a widget's text that stopped being a widget was never inked
       (`made_a_widget`, and `ContentInk`'s removals in
       `paint_newcomers`, pinned by
       `a_part_made_a_widget_takes_the_ink_of_the_widget_around_it_back_off`
       and
       `a_widget_that_stops_being_one_takes_the_ink_of_the_widget_around_it`).
       And the painter's commands acted on the part as the painter found
       it: a cover inserted after a game's command took the part out
       (its `Text`, `InkIcon` or `InkMark` taken away, `ContentInk` or
       `OwnTextColor` given), which landed first, stayed for good, and a
       cover taken back from a text moved into a widget whose look first
       drew in that frame, after the kit settled it, was taken off the
       ink the look had just written. Each command now checks the part
       as it lands (`reached`; pinned by
       `a_part_taken_out_as_it_comes_into_a_widget_is_left_uninked`, with
       `Update`'s sync points turned off so the game's commands land
       first, and
       `a_text_moved_into_a_widget_as_its_look_is_first_drawn_is_inked`,
       its look run after the kit's settling with no sync point
       between).
       And a neon skin that drops its gradient must take the paint and
       the gradient off together: the paint alone, taken away, leaves
       its colours as the node's own (slice 1's `unpaint`), so the
       gradient would stay.
     - **4c's validation run**, base 73e5117 (`origin/main`) against
       the reviewed head (4d74d15), four benchmarks the kits' per-frame
       writers touch, two alternating rounds from separate builds in
       separate checkouts, binaries checked to differ (shasum `353d8bd`
       against `de0a5f2`), started with no `rustc` running (load falling
       from 16 to 5). Criterion medians in µs, least of two; every pair
       of rounds agreed within 1.3%:

       | Bench | Base | Head | Change | Base rounds | Head rounds |
       |---|---|---|---|---|---|
       | `easing/neon/100` | 101.7 | 104.6 | +2.8% | 101.7, 101.8 | 104.6, 105.9 |
       | `easing/pastel/100` | 116.3 | 126.2 | +8.5% | 116.9, 116.3 | 126.2, 127.0 |
       | `fading/pastel/100` | 148.3 | 175.3 | +18.2% | 148.3, 148.3 | 175.3, 175.8 |
       | `idle/neon/tea_party` | 25.3 | 25.8 | +1.7% | 25.5, 25.3 | 25.8, 25.9 |

       Both pastel regressions passed 5%, so they were bisected and
       profiled. The review's commits cost nothing: the head before them
       (1632d66) ran 126.9 and 176.7 µs. Covering icons and marks
       (5191316) took the fade to 159.6 µs and the ease to 120.1, the
       kits' writers moving to paints (fe04d5d) the rest. Sampled (macOS
       `sample`, 8 s each), the fade's extra time is in finding each
       node's share of the fades around it, `Fades::left` and the walk
       up through `UiTree::above`: 30% of the samples against 18% on the
       base. The fade looked a node's share up once and dimmed each of
       its raw colours with it; a pastel skin is now four paints (its
       fill, frame, shadow and its layer's ink) and the derivation of
       each looks its share up apart, as each of the fade's `Owner`s did
       for 4a. The ease has no one hot spot: the derivation's own time
       grows from under 1% of the samples to 4%, as each frame of an
       ease now draws four paints a skin wrote. Nothing is wrong in
       either; working each faded node's share out once a frame, for
       every derivation to read, is the measured fix, left to be decided
       with 4d, which takes the fade's own loop away.
   - **What landed in 4d.**
     - What goes: `anim/colours.rs` whole (656 lines: `ColourTracks` and
       its record, the `Painting` resource, `Track`, `Shape`, `Brush`,
       `Stroke`, the `Canvas` trait, the `Painted` query and its
       owners); in `anim/mod.rs`, `fade` and `paint`, the `Fades`
       parameter and its `left`, the `Dimmed` alias and
       `Record<ColourTracks>` in `Faded`'s holds; in `hold.rs`, the
       four-thing `Holds` impl, which only `Faded` used. Non-test code:
       `anim/mod.rs` 449 lines to 415, `used.rs` 1199 to 1330 (the
       warning and `UsedValue::shows`), so about 560 fewer in all; with
       the tests, the PR adds about 750 lines and removes about 2170.
     - What a game sees: a node under a fade coloured only with raw
       components is not faded, and is drawn as the game wrote it. A
       debug build warns once of each such node per stay under a fade
       (`used::warn_of_raw_colours`), as it comes under the fade or as a
       raw colour is written there, naming the paints to give it for
       the raw colours found then
       (`give it Paint<BackgroundColor>, Paint<TextColor> instead`). A
       node is warned of for a component `C` when it is under a fade, has
       `C` and no `Paint<C>`, the kit doesn't own `C` there (no cover,
       such as a widget's ink, and no mark, such as an indicator's
       outline), and the colour shows (some alpha above 0,
       `UsedValue::shows`): the clear background and border Bevy's `Node`
       brings, which a fade would leave as they are, are not. The
       warning is debug-only, as the write warnings are, and costs a
       release build nothing: its systems are not added.
     - The share, as 4c's run asked: `anim::share_fades`, before
       `used::Derive`, clears every `Faded`'s share and walks down from
       each fade, multiplying, past change detection; each derivation
       reads it from the node's `Faded`. Nested fades, a node moved from
       one fade to another, spawned late under one, moved out, or whose
       fade is taken away, are pinned for every paintable component
       (`used::tests::every_derivation_takes_the_share_of_each_fade_a_node_is_under`),
       and a settled fade still marks nothing
       (`a_paint_under_a_settled_fade_is_not_marked_again`).
       `let_go_of_the_unfaded` lets go after the derivation, so a node
       that came out is drawn in full in that frame. A node is marked
       with its share as it is marked (`mark_faded`, walking up), so one
       marked after `share_fades`, by a game's system in `Last`, is not
       taken for one no fade covers (4d's review, below).
     - Red tests, run on the base: a raw-coloured node under a fade is
       not faded and is warned of once
       (`used::tests::a_raw_coloured_node_under_a_fade_is_not_faded_and_is_warned_of_once`,
       for every paintable component: the base dimmed it, to 0.56 of
       0.9, and warned of nothing), and is warned of again for each stay
       (`a_raw_colour_is_warned_of_once_for_each_stay_under_a_fade`).
       The share test passed on the base, which looked the share up per
       node and component: it pins the refactor, and fails against a
       share of the innermost fade only and against a share not cleared
       for a node that left its fade. `screens`' `paints` now fades
       every screen of both kits, every root at once, and hears no raw
       colour warned of.
     - Tests gone: 29 of `anim/mod.rs`'s 56. Fourteen of the 15 listed
       (the 15th, `an_outline_written_just_before_the_fade_is_held_back_and_kept`,
       went with slice 2); the 13 raw "*fades and comes back*" tests and
       their helpers; `a_clear_texts_background_fades_as_bevy_draws_it`
       and `an_image_redrawn_under_a_fade_keeps_its_tint_as_the_fade_has_it`,
       which pinned the fade's raw paths. In `used.rs`,
       `the_fade_draws_a_painted_texts_background_again_without_a_warning`
       went: the fade draws nothing, and a painted text background drawn
       again by its layout is pinned
       (`a_painted_text_background_is_drawn_again_by_its_layout`). Tests
       whose raw control faded now check it is left as it is, and warned
       of (in `used.rs` and `paint.rs`); a paint taken away under a fade
       leaves its colour in full.
     - Counts: no count changed. `screens`' `a_screen_fades_without_layout`
       fades a painted image now, as a raw one would no longer be dimmed;
       its counts are as they were. The snapshots are unchanged.
     - **4d's review** found the slice had lost a fade put on, or a
       node spawned or moved under one, by a game's system in `Last`
       ordered against none of the kit's: the command landed at the
       sync point after `share_fades`, the node was marked with no
       share, and `let_go_of_the_unfaded` took that for no fade around
       it and let go of it in that frame, for good (the base walked up
       for each node's share as it drew it, so had it). A node is now
       marked with its share as it is marked (`anim::mark_faded`,
       `share_in`), pinned by `a_fade_put_on_in_last_fades`,
       `what_is_spawned_under_a_fade_in_last_fades`,
       `what_is_spawned_between_the_shares_and_the_draw_fades_in_that_frame`
       and `a_raw_colour_spawned_under_a_fade_in_last_is_warned_of`
       (red on the head, green on the base), and `screens`'
       `an_idle_app_fades_a_screen_faded_late_in_the_frame` now checks the
       screen is faded and inert, not only that frames are asked for.
     - **4d's validation run**, base 8b52585 (`origin/main`) against the
       reviewed code (6d8cda5; later commits change tests and docs
       only), the four benchmarks 4c ran, two alternating rounds from
       separate builds in separate checkouts, binaries checked to differ
       (shasum `6207db8` against `87930ad`), started with no `rustc` of
       this run's running (load falling from 6 to 4). Criterion medians
       in µs, least of two:

       | Bench | Base | Head | Change | Base rounds | Head rounds |
       |---|---|---|---|---|---|
       | `easing/neon/100` | 99.7 | 98.6 | -1.1% | 99.8, 99.7 | 98.6, 99.0 |
       | `easing/pastel/100` | 119.7 | 120.9 | +1.0% | 119.7, 119.7 | 121.7, 120.9 |
       | `fading/pastel/100` | 166.1 | 101.9 | -38.7% | 167.6, 166.1 | 103.3, 101.9 |
       | `idle/neon/tea_party` | 24.2 | 23.5 | -3.1% | 24.2, 24.8 | 23.7, 23.5 |

       `easing/neon/100`'s first base rounds (98.5, 101.8) disagreed by
       3.3%, so it was run again, two more alternating rounds once the
       machine was quiet again (rounds taken while other builds ran,
       load 9 to 32, were thrown away); the table has those. Every other
       pair of rounds agreed within 2.5%. The fade's 18% from 4c is gone, and more: 4c's head ran
       `fading/pastel/100` at 175.3 µs on its machine and its base at
       148.3; 4d draws it in 101.9, as each node's share is worked out
       once a frame and the fade's own loop over raw colours is gone.
       The eases are within about 1% of the base: what 4c's pastel ease
       added (the derivation drawing the four paints a skin writes) is
       in this base too, and 4d leaves it as it was.
     - What this ADR had wrong or left out. "The 14 *fades and comes
       back* tests, each rewritten through `Paint<C>`": the generic
       tests in `used.rs` already run every paintable component under a
       fade through its paint (`a_painted_node_fades_from_its_paint_and_comes_back`),
       so the raw ones were deleted, not rewritten, and they were 13.
       Of the 15 tests listed, one had already gone in slice 2. Two more
       raw-path tests in `anim/mod.rs` and one in `used.rs` went that it
       didn't list. It left out the tests that gauged a fade by a raw
       white node's alpha, which were most of the fade's tests and some
       of `focus`, `popup`, `paint` and the kits' and `screens`' tests:
       each is painted now. It said a raw node is warned of "once"; what
       a raw node is, and when once is, it left open (settled question
       1, now settled). And "one more loop asks one more `Owner` per
       node" (under "Benchmarks") is the loop 4d takes away.
5. **The records.**
   - What it delivers: `hold-back-what-others-write` is marked
     superseded in its colour and outline parts, and the phases ADR's
     `BeforeLayout` and `FinalPaint` rows are rewritten. It is docs only,
     and could go with slice 4.
   - **What landed**, with 4d: `hold-back-what-others-write` says in its
     status that its colour and outline parts are superseded, and its
     body no longer describes them (the colours' record kind, the
     stand-ins it had none of, `Faded`'s colours, the copy limits and
     costs). It stays proposed: the rest of it is not superseded, so
     it gets no `superseded_by`. The phases ADR's status, its
     `BeforeLayout` and `FinalPaint` rows say what the kit derives
     there, and the book's pages on colours, the schedule and the fade,
     the glossary and the decisions index say what landed.

### Benchmarks

Each slice runs these on one machine, base against head, in three
alternating rounds from separate builds:

- `just bench` for `fading/neon/100`, `fading/pastel/100`,
  `easing/neon/100`, `easing/pastel/100`, `idle/neon/tea_party`,
  `idle/pastel/tea_party`, `idle/neon/1000`, `idle/pastel/1000` and
  `idle/plain/*` (the cost of detection on a
  screen with nothing painted);
- the moments `screen_appears/*`, `palette_swaps/*` and
  `popup_spawns/neon`;
- `just bench-memory`;
- after slice 4, `just bench-render` (the showcase's scripted session).

This ADR claims no speed-up. Fewer records and observers, but one more
component per coloured node and a per-frame change check, could come
out either way. The numbers decide.

**Slice 1's run**, in two parts, each base `origin/main` against slice
1's head: three alternating rounds, separate builds, binaries checked to
differ (shasum), each run started with no `rustc` running; `just
bench`'s `frames`, Criterion medians in µs, least of three. The machine
was quiet (85-93% idle at each start, load falling from 7 to 1).

The full list, base 2867f9e against the head before #64 merged:

| Bench | Base | Head | Change | Base rounds | Head rounds |
|---|---|---|---|---|---|
| `easing/neon/100` | 89.0 | 90.8 | +2.1% | 91.1, 89.3, 89.0 | 91.0, 97.3, 90.8 |
| `easing/pastel/100` | 103.0 | 103.6 | +0.6% | 144.8, 108.2, 103.0 | 105.5, 119.2, 103.6 |
| `fading/neon/100` | 104.1 | 108.5 | +4.2% | 122.1, 104.1, 104.7 | 109.2, 112.7, 108.5 |
| `fading/pastel/100` | 128.1 | 131.2 | +2.5% | 136.8, 133.1, 128.1 | 131.2, 153.2, 131.2 |
| `idle/bare` | 9.5 | 9.5 | -0.8% | 9.5, 9.8, 9.6 | 9.7, 9.5, 9.6 |
| `idle/neon/10` | 19.3 | 19.2 | -0.7% | 19.6, 19.3, 19.4 | 19.5, 19.3, 19.2 |
| `idle/neon/100` | 66.0 | 67.1 | +1.7% | 67.0, 66.1, 66.0 | 67.6, 67.8, 67.1 |
| `idle/neon/1000` | 521.8 | 533.1 | +2.2% | 528.9, 521.8, 522.7 | 539.9, 570.0, 533.1 |
| `idle/neon/tea_party` | 21.3 | 21.3 | -0.3% | 21.6, 21.3, 21.3 | 21.7, 21.3, 21.3 |
| `idle/pastel/10` | 20.5 | 20.5 | -0.4% | 20.5, 20.5, 20.7 | 20.8, 20.9, 20.5 |
| `idle/pastel/100` | 78.7 | 79.4 | +0.8% | 79.5, 79.3, 78.7 | 80.9, 80.7, 79.4 |
| `idle/pastel/1000` | 655.3 | 655.2 | 0.0% | 658.9, 660.5, 655.3 | 669.5, 676.2, 655.2 |
| `idle/pastel/tea_party` | 30.8 | 30.9 | +0.3% | 31.2, 31.1, 30.8 | 31.6, 31.5, 30.9 |
| `idle/plain/10` | 15.2 | 15.2 | +0.4% | 15.6, 15.4, 15.2 | 15.6, 15.2, 15.2 |
| `idle/plain/100` | 57.3 | 57.1 | -0.5% | 57.8, 58.8, 57.3 | 58.6, 57.1, 57.6 |
| `idle/plain/1000` | 478.3 | 470.5 | -1.6% | 500.5, 479.7, 478.3 | 480.0, 475.7, 470.5 |
| `palette_swaps/neon` | 24.2 | 24.1 | -0.2% | 24.3, 25.8, 24.2 | 24.6, 24.1, 24.1 |
| `palette_swaps/pastel` | 33.4 | 33.5 | +0.3% | 34.5, 33.6, 33.4 | 34.3, 33.5, 33.7 |
| `popup_spawns/neon` | 118.8 | 118.7 | 0.0% | 120.8, 124.3, 118.8 | 121.7, 118.7, 119.5 |
| `screen_appears/neon` | 244.2 | 245.2 | +0.4% | 248.8, 256.1, 244.2 | 250.4, 245.2, 246.5 |
| `screen_appears/pastel` | 518.1 | 514.9 | -0.6% | 1206.9, 663.4, 518.1 | 525.6, 514.9, 515.3 |

Again after #64 merged, for what a hold change could move: base 5ff8080
(the kits' code as at 8bd7050) against the head merged with it:

| Bench | Base | Head | Change | Base rounds | Head rounds |
|---|---|---|---|---|---|
| `fading/neon/100` | 104.2 | 112.1 | +7.6% | 104.2, 105.4, 104.4 | 112.6, 112.1, 113.1 |
| `fading/pastel/100` | 127.9 | 135.3 | +5.8% | 128.8, 128.0, 127.9 | 135.9, 135.3, 137.3 |
| `idle/neon/tea_party` | 21.3 | 21.6 | +1.4% | 21.3, 21.5, 21.3 | 21.6, 21.6, 21.6 |
| `idle/pastel/tea_party` | 31.1 | 31.4 | +1.0% | 31.4, 31.2, 31.1 | 31.4, 31.4, 31.4 |
| `popup_spawns/neon` | 121.7 | 120.7 | -0.8% | 122.3, 121.7, 121.9 | 121.7, 121.6, 120.7 |
| `screen_appears/neon` | 253.8 | 254.6 | +0.3% | 253.9, 253.8, 254.1 | 254.6, 255.1, 254.6 |
| `screen_appears/pastel` | 530.3 | 530.7 | +0.1% | 530.3, 531.2, 535.2 | 530.7, 534.1, 532.6 |

`just bench-memory` (after #64): each frame's allocations are the
same; a moment's are within 4 of 800-2800; an app holds 15-45 KiB
more, pastel's too (`neon, showing tea_party` 16142 → 16187 KiB, +0.3%),
which is the new types and systems, not a component per node.

- **Idle frames are slower only where every node is painted, and only
  a little.** neon's lists, where every row is a skinned widget and so
  painted, are +1.7% at 100 rows and +2.2% at 1000, in every round:
  about 11 ns per painted node per frame. The tea party, the plain
  lists and pastel's lists, nearly or wholly unpainted, are within
  ±1.6%. That cost is the derivation's filter, checking each painted
  node's change ticks every frame: for `Paint<C>`, which any
  derivation needs, and for `C`, which is the write detection.
- **Settled question 2, revisited.** Its trigger, an idle cost, is met
  on painted lists. The fallback is still not taken: it would drop only
  the `Changed<C>` half of that check, about 1% of a 1000-row idle
  frame, and in exchange a game's write would stand on some frames and
  not others, by executor order, which is the ambiguity this decision
  exists to remove. This is a judgment against the question's letter,
  recorded here for the deciders.
- **The fade got dearer, in both kits, and most of that is back.**
  `fading/*` was +4.2% and +2.5% before #64, and +7.6% and +5.8% after
  it, steady across rounds. pastel paints nothing, yet it was not the
  fade's per-node check of whether the kit draws the background: the
  fade without that check was no faster. A profile put the time in the
  fade's own loop. Its code showed Bevy's `AtomicTick::set`, the
  summary-tick store in `Mut::set_changed`, called out of line in each
  of the 14 components' paints, where on main it is inlined. Only
  rustc's MIR inliner can inline it; to LLVM its definition is
  unavailable. That inliner had stopped inlining `Brush::component`'s
  `is_some_and` closure once the slice changed what a component's paint
  inlines. Marking each colour `#[inline(always)]` made it worse
  (+16%). A `match` in its place restores main's calls. In three more
  alternating rounds, base 5ff8080 against the head before and after
  it (least of three, µs):

  | Bench | Base | Before | Change | After | Change |
  |---|---|---|---|---|---|
  | `fading/neon/100` | 104.5 | 112.4 | +7.5% | 107.5 | +2.8% |
  | `fading/pastel/100` | 127.8 | 134.9 | +5.5% | 129.1 | +1.0% |
  | `easing/neon/100` | 89.4 | 89.7 | +0.4% | 89.9 | +0.5% |
  | `idle/neon/1000` | 519.3 | 527.6 | +1.6% | 527.7 | +1.6% |
  | `idle/pastel/tea_party` | 30.7 | 31.0 | +1.0% | 30.8 | +0.3% |
  | `screen_appears/neon` | 253.7 | 252.9 | -0.3% | 253.7 | 0.0% |
  | `screen_appears/pastel` | 532.2 | 531.8 | -0.1% | 532.0 | 0.0% |

  What is left in neon, where rows are painted, is the derivation's
  work under a fade. Most of it is a second walk up the tree for the
  fades' share (`Fades::left`), once in the derivation and once in the
  fade. Slice 4, which takes the fade's colour work away, decides
  whether the derivation under a fade costs what the fade did.
- `easing/neon/100`, where each frame now writes the paint and the
  derived colour, is +2.1%. `screen_appears/*`, `palette_swaps/*` and
  `popup_spawns/neon` did not move.

**Slice 2's run** (base 76dd655 against its head dd074f2, same method)
settled nothing: the machine was shared with other builds and
benchmarks (load 4 to 49), and base alone moved by up to 2x between
rounds. Where base and head both ran quiet they agreed
(`screen_appears/neon` 257.9 and 256.8 µs, `idle/pastel/1000` 681 and
684 µs), and `just bench-memory` was the same within 4 allocations and
16 KiB. The numbers are left to the validator's run.

**Slice 2's validation run**, base 3ba6b3e (`origin/main`) against the
reviewed head (efeb690), four benchmarks the slice's paths touch, two
alternating rounds from separate builds, binaries checked to differ
(shasum `aff9a78` against `cfbdba4`), started with no `rustc` running
(load falling from 24 to 7; Godot and a browser running). Criterion
medians in µs, least of two; every pair of rounds agreed within 1.5%:

| Bench | Base | Head | Change | Base rounds | Head rounds |
|---|---|---|---|---|---|
| `idle/neon/1000` | 566.5 | 555.3 | -2.0% | 569.6, 566.5 | 556.4, 555.3 |
| `fading/neon/100` | 111.7 | 112.2 | +0.4% | 112.7, 111.7 | 112.2, 112.3 |
| `screen_appears/neon` | 268.2 | 270.1 | +0.7% | 268.2, 271.1 | 270.1, 270.5 |
| `palette_swaps/neon` | 25.2 | 25.7 | +2.0% | 25.5, 25.2 | 25.7, 25.8 |

Nothing moved by more than 2%, so nothing was profiled. The fade,
which now asks `used::Owner` for each node's background and outline
in place of two `Has` checks, costs what it did.

**Slice 3's validation run**, base a6cc472 (`origin/main`) against the
reviewed head, the same method: four benchmarks the slice's paths
touch, two alternating rounds from separate builds, binaries checked to
differ (shasum `cc1280c` against `db73b2c`), started with no `rustc`
running (load falling from 13 to 3). Criterion medians in µs, least of
two; every pair of rounds agreed within 1.1%:

| Bench | Base | Head | Change | Base rounds | Head rounds |
|---|---|---|---|---|---|
| `easing/neon/100` | 92.64 | 94.53 | +2.0% | 92.70, 92.64 | 94.53, 94.63 |
| `fading/neon/100` | 108.49 | 112.04 | +3.3% | 108.49, 109.66 | 112.04, 112.97 |
| `fading/pastel/100` | 131.75 | 135.04 | +2.5% | 131.75, 132.35 | 135.86, 135.04 |
| `screen_appears/neon` | 254.66 | 260.98 | +2.5% | 254.66, 255.52 | 263.82, 260.98 |

Nothing moved by more than 5%, so nothing was profiled. The fade's
loop asks one more `Owner` per node, and marks a text's layout in
place of its colour; a neon label's ease writes its `Inked` as well as
its `TextColor`; and each kit text in a widget moves archetype once as
its `Inked` is inserted.

## Consequences

- **Copies, moves, despawns and filtered clones of coloured nodes
  become correct by construction.** The kit keeps nothing of the node, so
  there is nothing to copy, settle or put back. Five PRs' worth of
  lifecycle handling for colours and the outline goes, along with the
  dimension of #64 that costs the most.
- **One limit replaces the hold's limits for colours.** A clone that
  denies `Paint<C>` but copies `C` copies the used value as it is shown:
  dimmed, or the ring. The copy has a raw `C`, which the kit doesn't own.
  Denying the paint is the game saying "not this declaration", and it gets
  the drawn value, much as copying a computed style would.
- **Games have a contract to follow.** They colour through `Skin` and
  `Paint<C>`, not through Bevy's colour components, on every node a fade
  or a ring may reach. Bevy's own examples and third-party UI crates
  write raw components. Such nodes under a kit fade don't fade (since
  slice 4d), and writing raw components on kit-painted nodes is undone and
  warned about. This is the biggest cost, and it is the user-visible
  change.
- **Text colour across spans.** Each span has its own `TextColor` in
  Bevy (`bevy_text-0.20.1/src/text.rs:186-193`), so each span gets its
  own `Paint<TextColor>`. One more component per text entity is a memory
  and archetype cost, which `screen_appears` and `bench-memory` measure.
  Inheritance stays the kit's `ContentInk` walk, run when the ink
  changes, not at every derivation. bevy_feathers' `Propagate<TextColor>`
  and this kit's derivation would fight over a node that has both. That
  is documented, not supported.
- **Per-widget styles** are still a widget's `Skin`. A one-off colour on
  one widget is a `Skin` with that look, not a paint on the skinned
  node, which the skin would overwrite. A per-subtree theme (feathers'
  `ThemeContext`) is not provided.
- **The phases.** `BeforeLayout` derives the outline instead of holding
  it back, and `FinalPaint` derives every colour instead of the fade
  dimming over the game's. "One owner per field" holds: the outline's
  geometry belongs to `derive_outlines`, every colour field belongs to
  `derive_colours`, and each `Paint<C>` has one writer per node (the
  game, the skin or the painter).
- **The hold model stays** for keys, locks, taps, picking, the cursor
  and the hidden flag. So does its documentation, and so does #64,
  narrowed. It shrinks to those parts until Bevy gives what #45 asks for.

## Alternatives considered

- **Keep the hold model for everything, with #64 as it is.**
  - For it: games keep writing Bevy's components directly, and a node
    coloured only with raw components still fades.
  - Against it:
    - #64's cost (+3 to 7% on `fading/*` and `screen_appears/*`);
    - the 30 colour stand-in observers;
    - the cases Bevy 0.20.1 still leaves out (#45 item 11), one of them
      for colours;
    - the three cases the fade can't tell apart (#44).
  - Every Bevy release that adds a way to change an entity is a new
    lifecycle edge. Each edge has needed a PR so far (#55, #57, #60, #61,
    #64).
- **Wait for Bevy.** An inherited UI opacity (#45 item 1) would let the
  fade stop rewriting colours with no contract at all. That is better
  than this decision for nodes the kit doesn't paint, and it would make
  slice 4's break unnecessary. There is no timeline for it. Dimming at
  draw time from a plugin is blocked too, because gradient and text
  extraction are private in `bevy_ui_render` (#45 items 2 and 3, #44).
  Waiting leaves the colour edges in place, and #64's cost in front of
  them. If item 1 lands, the fade's step in the derivation becomes Bevy's
  and `Paint<C>` stays the authored layer, so this decision doesn't stand
  in the way.
- **Tokens for everything: focus, picking, keys, screen readers, locks
  and taps.** This is impossible with Bevy 0.20.1. Bevy's systems read
  these components on each node directly, and Bevy and other crates
  write them themselves (see "What stays held, and why"). A token would
  only take effect on nodes that have one, and inertness and a drag
  area's hold must reach nodes that don't. To make them reach those
  nodes, the kit would have to write over the game's component on them,
  which is the hold again. It would also ask games to stop using Bevy's
  own APIs (`InteractionDisabled`, `TabIndex`, `Pickable`) on anything
  near a kit widget.
- **bevy_feathers' model as it is:** immutable tokens, derived by `Insert`
  observers and a sweep when the theme changes, and nothing else. It
  doesn't detect a game's write, its widgets overwrite the game's token
  for every state change, and its ring clobbers the outline (see above).
  This decision takes its split between authored and used values and
  leaves out those three things.
- **Adopt a node's raw colours into its paint as it comes under a fade.**
  This would keep raw-coloured nodes fading. But the kit would again be
  recording what a node had, which is the hold. A copy of a faded node
  whose paint the clone denied would adopt the dimmed colour as its own,
  which is #61's defect back.
- **Per-role token components** (`ThemeBackgroundColor(token)`-style,
  one type per role) instead of one generic `Paint<C>`. The fade has to
  reach all 15 components, gradients, shadows and the image tint
  included. A role per field of each would be a much larger API than one
  wrapper per component. The kits' `Tint` already plays the role of a
  token, resolved into the paint.
