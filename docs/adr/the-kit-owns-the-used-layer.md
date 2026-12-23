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

Accepted, and implemented: every slice of the migration has landed
(see "Migration (done)" below). It supersedes the colour and outline
parts of `hold-back-what-others-write`, and changes what two phases of
`order-the-kits-systems-by-phases` do (`BeforeLayout`, `FinalPaint`);
both ADRs say so.

The decision below is written as the code is now. What each slice
delivered, how it was tested and what it measured is in its PR.

## Context

### What the hold model cost

Before this decision, the kit wrote over components that the game also
writes, recorded the game's value and put it back later
(`hold-back-what-others-write`, `headless_ui::hold`). Two of the things
it held that way were colours:

- **The fade** dimmed every colour Bevy's UI draws, on every node under
  a `FadeOut`. It kept each colour as it would be without the fade, in a
  record of its own kind (`anim::ColourTracks`), and told another's write
  from its own by change tick, or else by value, as it painted. It
  handled the 15 colour components: `BackgroundColor`, `OuterColor`,
  `BorderColor`, `Outline`, `BackgroundGradient`, `BorderGradient`,
  `BoxShadow`, the `ImageNode` tint, `TextColor`, `TextShadow`,
  `TextBackgroundColor`, `StrikethroughColor`, `UnderlineColor`,
  `TextCursorStyle` and `InlineImage`. Three cases it couldn't tell
  apart were listed in `FadeOut`'s doc and tracked in #44.
- **The focus ring** held a widget's `Outline` at `FocusRing` while it
  showed (`focus::Ringed` as a holder, `Holdable for Outline`,
  `hold_rings_back`), and the fade dimmed a held ring through that hold
  (`Held::write_over`).

The defects these PRs fixed share one source: the kit wrote over an
authored component and remembered what was there. Each fix closed one
lifecycle edge:

| PR | Edge | What it added |
|---|---|---|
| #55 | The game writes the component (a ring threw away the game's outline; a scroll never gave `ActivateOnPress` back) | `HeldAs::At(fn(&World))`; `Held::write_over`; `UiPhase::BeforeLayout`; two holds of the ring per frame |
| #57 | A node despawned by the game's code that a hold's own write runs | `hold::Gone` through every step; the record goes on before the kit writes |
| #60 | Observer re-entry: the record counted a holder that wasn't on the node yet | `hold::holder!`; counting by the holder's hooks; `Orphans`/`settle` |
| #61 | Entity cloning: a copy was held for good | A clone behaviour per record (`copy_record`, `copy_now`); `ColourTracks` made a record kind |
| #64 | Filtered clones: a deny, an opt-in clone, `InsertMode::Keep`, a move | A stand-in component beside every part the kit may hold (`hold::Stand<K, P>`), and, as first written, one per colour on faded nodes |

#64, as first written, was the most expensive step: +3 to 7% on
`fading/*` and `screen_appears/*`, two observers for each of the 15
colour components, and still cases Bevy 0.20.1 leaves that the
stand-ins can't cover (#45 item 11; the limits section of
`hold-back-what-others-write`), one of them for colours: a move under
`Keep` onto a held node that has no colour of its own.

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

### How the kits coloured widgets before

- **Palettes and tints.** Each kit has a `Palette` resource of roles and
  a `Tint` (a role or a fixed colour, optionally with a new alpha).
  `themed` and `tinted` resolved them into a raw Bevy component as the
  scene spawned. After that, only skins and the kit's own updates
  followed a palette change.
- **Skins.** A `Skin` gives a widget one `Look` per visual state, in
  tints. `animate_skins` eases between the looks in `UiPhase::Looks`,
  and wrote the widget's colour components directly; pastel's skins also
  wrote their pattern layers' tint through `ImageRedraw`.
- **Content.** `ContentPainter` coloured the text, `InkIcon`s and
  `InkMark`s under a widget with its `ContentInk`, stopping at
  `OwnTextColor` and at nested widgets: the kit already worked out an
  inherited text colour, and wrote `TextColor` on every text and span
  under the widget.
- **Other writers** wrote colour components directly: the overscroll
  glow, neon's checkbox, meter, dots, bar and chart segments and markers,
  pastel's pattern layers and swashes, and the dropdown chevron's
  default border.

So on kit widgets the skin and the painter already decided the used
colour, and a game's write to those components was overwritten whenever
the look next eased. The kit's real authored layer for its own widgets
already existed: `Skin`, `Look` and `Tint`. It was missing in two
places, the fade and the ring, which were the two places that held
colours.

## Decision

### The rule

There are three layers, named as in CSS:

| Layer | Who writes it | What it is |
|---|---|---|
| **Specified** | The game | On a kit widget: its `Skin` and props, and the resources `Palette`, `FocusRing`, `SkinEasing` and `OverscrollGlow`. On any node: `Paint<C>` for each colour component `C` it wants drawn |
| **Computed** | The kit's look systems | `Paint<C>` on the parts the kit draws (a skinned widget's fill, gradient, frame and glow, a pattern layer's ink, a checkbox's box and mark, a bar's fill, a meter's text, the dots, the chart's segments and markers, the overscroll glow, every node a kit spawns in a palette colour), and a cover over the paint of the text, icons and marks under a `ContentInk` widget, from the widget's ink (`Inked<C>`, for each part's `C`), resolved from the palette and eased between looks |
| **Used** | The kit's derivation, and nothing else | Bevy's `C`, worked out from `Paint<C>` and what covers it (a widget's ink, the focus ring), then dimmed by the fades around the node |

`Paint<C>` is one generic component in `headless_ui::paint`, the module
that holds `ContentInk`. It holds the value of the Bevy component a node
is drawn in, before the fade and the ring. The component a paint is
drawn into is its target (`paint::sealed::Paints::Target`): `C` itself,
but for three paints of a type of the kit's:

- `paint::ImageTint`, the tint of an `ImageNode`, and
  `paint::InlineImageTint`, the tint of an `InlineImage` (see "The image
  tint", below);
- `paint::TextCursor`, a reflected mirror of `TextCursorStyle`, which
  Bevy 0.20.1 doesn't reflect (`bevy_text-0.20.1/src/cursor.rs:13`):
  field for field (its four colours and the selection's corner radius),
  with conversions both ways, drawn whole into the node's
  `TextCursorStyle`. Not its colours alone: the radius would then be the
  one field of a paint's component the paint leaves to the game, a third
  answer beside `Rest::Drawn` and `Rest::LaidOut` with nothing gained,
  and a write to it would stand.

What holds of the paints:

- **A paint brings its target.** `Paint<C>` requires its target with
  its default, as `#[require(C)]` would (settled question 7). A tint
  brings nothing: an image is more than its tint, and an entity is not
  made a UI node by its paint.
- **Only what is derived can be painted.** `C` is bound by
  `paint::Paintable`, sealed through `paint::sealed::Paints`, and
  implemented for each component the kit derives and no other: the 15
  paints `BackgroundColor`, `OuterColor`, `BorderColor`, `Outline`,
  `BackgroundGradient`, `BorderGradient`, `BoxShadow`, `TextColor`,
  `TextShadow`, `TextBackgroundColor`, `StrikethroughColor`,
  `UnderlineColor`, `TextCursor`, `ImageTint` and `InlineImageTint`, one
  for each of the 15 colour components. A `Paint<ImageNode>` or a
  `Paint<TextCursorStyle>` doesn't compile, rather than being accepted
  and ignored. So a kit's `themed` or `tinted` given a closure that
  returns no paintable component (an image, a transform) doesn't
  compile either.
- **A paint is drawn whole.** Its colours are dimmed, and the shape they
  are in (a shadow's offset and blur, a gradient's angle and its stops'
  places, how many shadows or stops there are) is drawn as the paint has
  it: what `used::Derived::REST` says, `Rest::Drawn`, drawn by
  `used::draw_into`. An outline's width and offset are the exception,
  laid out by `derive_outlines` (`Rest::LaidOut`); its colour alone is
  drawn with the others. A component of colours alone is drawn whole
  too, which comes to the same, so there is no third answer to get
  wrong. A component's colours have one description,
  `paint::sealed::Colours`, which the derivation draws a paint's into.
- **The image tint.** For the `ImageNode` tint, the paint is the tint
  alone, `Paint<ImageTint>`, drawn through `ImageRedraw` into the
  image's `color`. A whole `ImageNode` would copy the handle, and a
  write to it makes Bevy measure the image again (#45 item 5). Not
  `Paint<ImageNode>` with its colour alone drawn: the game would have to
  give a whole image to say a colour, the paint's image would be one
  more thing on the node that means nothing, and the paint would bring a
  default `ImageNode`, which requires a `Node` and makes a UI node of
  what it is put on. An `InlineImage` is painted the same way, as
  `Paint<InlineImageTint>`: Bevy reads its image and size before layout
  (`update_inline_image_boxes`, in `UiSystems::Content`), so a paint of
  them, drawn in `FinalPaint`, would lay a new size out a frame late. A
  tint is the one paint that is part of a component the game writes the
  rest of: its image, crop, flip and size are the game's, written field
  by field as it likes (or through `ImageRedraw`, which leaves layout
  alone), laid out in their frame; the tint brings no image, waits on a
  node with none (an image that comes is drawn in it), and an image
  taken away is not given back.

The kit owns `C` on a node in three cases, which `used::Owner<C>` says
once for every system that asks:

- the node has `Paint<C>`;
- the node is covered: a text, span, icon or mark the kit has given a
  widget's ink (`Inked<C>`), or an indicator whose ring shows
  (`Ringed`);
- `C` is `Outline` and the node is a `FocusIndicator` or a
  `FocusWithinIndicator`, painted or not.

The kit writes a colour component nowhere else: the kits write paints
and covers, never a raw colour component, and only the derivation
(`headless_ui::used`) writes Bevy's. A colour component a node has where
the kit doesn't own it is the game's, drawn as the game wrote it, and no
fade dims it (settled question 1).

### The token contract

**What a game writes:**

- **To restyle a kit widget,** its `Skin` (looks in the kit's `Tint`s,
  which follow the palette) or its props. A one-off colour on one
  widget is a `Skin` with that look, not a paint on the skinned node,
  which the skin would overwrite.
- **To give text, an icon or a mark inside a kit widget its own
  colour,** `OwnTextColor` on it (or above it) and a `Paint<C>` of its
  own. Without `OwnTextColor`, its paint is kept but covered by the
  widget's ink.
- **To colour any other node that a fade or a ring may reach,**
  `Paint<C>`. It can use a fixed colour, or the kit's `themed`/`tinted`
  helpers, which give `Paint<C>` for a paintable `C`, resolved from the
  palette as the node spawns. A game's own node coloured through them is
  painted, so drawn by the kit.
- **To give a focus indicator an outline of its own,** `Paint<Outline>`.
  The ring covers it while it shows; an unfocused indicator keeps it.

**What a game must not write:**

- a colour component `C` on a node where the kit owns it: one with
  `Paint<C>`, or that the kit covers (an inked text's `TextColor`, an
  inked mark's `BorderColor`, an inked icon's tint); of an image with a
  `Paint<ImageTint>` or an `InlineImageTint`, the tint, and nothing else
  of it (a whole image inserted over a painted one writes its tint, and
  is warned of, as no tick tells an insertion from a write: change an
  image in place, or through `ImageRedraw`);
- `Outline` on a focus indicator;
- `Paint<C>` on a part the kit paints: a skinned widget's own node for
  the components its skin draws;
- a part's `Inked<C>` (`C` its `TextColor`, `ImageTint` or
  `BorderColor`), which the kit gives and takes back. A game reads it.

A `Paint<C>` on a text, icon or mark inside a widget is not on this
list: the kit never writes it, and draws the widget's ink over it while
the part is there (below).

**What happens if it does:** the kit wins, in the same frame, and a
debug build says so.

- **Before `FinalPaint`.** The derivation finds `C` changed (Bevy's
  `Changed<C>`, which ignores the derivation's own writes from its last
  run). It works out the used value again from the inputs. If the value
  found differs, it writes the derived one over it. So a write made
  before `FinalPaint` never reaches extraction. A write to an outline's
  width or offset made before layout is undone in `BeforeLayout`. One
  made after layout stands on the outline until the next `BeforeLayout`
  lays it out anew and warns of it: the colours' draw leaves it alone.
  It is never drawn, as extraction draws the width and offset layout
  put in the `ComputedNode`, which layout had already worked out from
  the kit's. Taking `C` away is a write too: the derivation gives it
  back, drawn, through its commands, which land before extraction;
  `derive_outlines` gives an outline back before layout. A tint's image
  taken away is not given back.
- **After `FinalPaint`.** A write in `Last` after `FinalPaint` is drawn
  for one frame, then overwritten. For an outline, it is drawn in the
  written colour for that frame, at the width and offset the kit laid
  out.
- **In a debug build,** the first such write on each node and component
  logs a warning. It names the entity, the component written and the
  paint to write instead (`its ImageNode was written, but the kit draws
  it from its Paint<ImageTint>`), or, on a covered part, what the cover
  says to write (`Derived::COVERED`: `OwnTextColor` and a paint of its
  own, since a paint alone would be covered). Release builds overwrite
  silently: what feeds the warnings alone is noted only in a debug
  build, gated where it is noted (`used::WARNS`).

  What counts as another's write is a fact, not a guess. Which nodes the
  kit draws `C` on is said once, `used::Owner<C>`: the paint, what
  covers it, and the component's marks (an outline's indicator markers);
  the derivation, the outline's layout and the raw-colour warning ask
  it, and the paint's removal observer reads the same cover and marks
  off the archetype the node ends up in. Every kit system that writes a
  node's `C` where the kit owns it stamps the tick it drew at
  (`used::Drawn<C>`, one stamp per writer): `derive_colours::<C>`, in
  `used::Derive`, and, for the outline, `derive_outlines` in
  `BeforeLayout`. One check, `Drawn::written`, serves both. A `C` was
  written by someone else if it changed after the writer's own stamp,
  and after the kit came to draw the node, which it has since the
  *first* of what makes it so came; not at another writer's stamp; and
  not as the paint or the cover brought it (their requirement, or a
  spawn with them). So `derive_outlines`' writes in `BeforeLayout` are
  the kit's to `derive_colours`, and its writes in `FinalPaint` are the
  kit's to `derive_outlines`. A raw colour the node had before the kit
  came to draw it (its paint, its cover or its marks) is the paint's to
  draw over, and nothing is said of it.
  A write made just before the ring came, to an indicator the kit
  already drew, is still a write. `derive_outlines` marks an outline
  only as it lays it out anew, warning then of a write it lays over; a
  write that changed no width or offset keeps its own tick, so the
  colours judge it.

  A node warned of is not warned of again until it loses its paint or
  its cover, or stops being an indicator: then it is forgotten whole
  (`Drawn::forget`), and is warned of again, and drawn over, if it is
  painted or covered again. Both systems share one list of the nodes
  warned of per component. So a raw text, icon or mark written over in a
  widget is warned of once for each stay in a widget.

  A tint is the exception: the game writes the rest of its image, and
  Bevy marks an image as its texture loads, so the image's tick says
  only that some of it was written. A debug build keeps the tint
  `derive_colours` last drew on each node instead, and a tint found
  other than that was written by someone else (`used::Found::Tint`); one
  the kit has drawn nothing on yet, as a paint or an image comes, is the
  kit's to draw over. The tint drawn is forgotten with the rest as its
  paint or its cover goes, and as the image goes, before any draw of the
  frame is judged, so an image put in place of a painted one, in that
  frame or a later one, is drawn over without a warning. The derivation goes over a painted image for a change to its
  `ImageNodeSize` too, the mark `ImageRedraw` leaves, so a tint written
  through `ImageRedraw`, which moves no tick of the image's, is undone
  in its frame.
- **A write to a skin's `Paint<C>`** (the third bullet of "What a game
  must not write") is not detected. The skin writes over it the next time the look eases. This
  is documented on each kit's `Skin`.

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
  per frame,** and it is kept in release builds (settled question 2).

**How specified values resolve:**

- **headless_ui has no palette.** `Paint<C>` holds Bevy colours.
- **Each kit resolves its own tints.** neon's or pastel's `Palette`
  resolves a `Tint` into `Paint<C>`:
  - at spawn, through `themed`/`tinted`, for static nodes;
  - every frame the look eases, through the skin, for skinned parts.
- **A palette change** recolours skinned widgets and the shared parts
  (`light_shared_parts`: the focus ring and the overscroll glow), and
  not static themed nodes.
- **No surface context.** There is no equivalent of feathers'
  `ThemeContext` or `SurfaceLevel`. No kit colours a widget by the
  surface it sits on, so that is a feature for later, not part of this
  contract.

### Who owns text, icons and marks inside a kit widget

A text, span, icon or mark inside a widget is drawn in the widget's ink,
and the ink is the kit's alone to give and take back. The game's paint
is never written.

- **The ink is a cover, not a paint.** `ContentPainter` gives each text
  and span, each `InkIcon` and each `InkMark` under a widget, down to
  nested widgets and `OwnTextColor`, the widget's ink as a cover of its
  own, one generic `paint::Inked<C>` for the `C` it covers:
  `Inked<TextColor>` (the text ink), `Inked<ImageTint>` (an icon's tint,
  in the text ink) and `Inked<BorderColor>` (a mark's border, in the
  mark ink, each side alike). The painter gives each through one `give`,
  written only as the ink changes, and inserted by command where the
  part has none, and takes it back through one `take_back`. The command
  lands before `FinalPaint` when the painter runs in `Update` or
  `PostUpdate`, as the kits' looks do, so the part is drawn in the ink
  in that frame. The derivation draws the part's `C` from the cover,
  over its `Paint<C>` if it has one (`impl Derived for TextColor`, for
  `BorderColor` and for `ImageTint`), as the ring covers an outline's
  paint. Each covered component's `Derived` is its own, as what it is
  drawn as and what its warning says differ. Only `Text` and `TextSpan`
  nodes are inked as text: a node that merely carries a `TextColor` (one
  Bevy's `Propagate` colours from) stays the game's. A cover waits for
  its image, as a paint does.
- **The kit takes the ink back as the part leaves.** A part leaves the
  widget by being moved out of it, or by being put under `OwnTextColor`
  (on itself or above); it comes back by being moved in, or by losing
  that `OwnTextColor`. `paint_newcomers` settles each of these in
  `UiPhase::Looks` as the widget is now, whatever the widget's look
  does: inked, with the ink of the nearest widget above, or not. A part
  that stops being what is inked, losing its `Text` or `TextSpan`, its
  `InkIcon` or its `InkMark`, has the ink taken back off in that frame
  too, by an observer of each (`paint::no_longer::<M, C>`): a former
  text keeps the `TextColor` Bevy leaves on it and is then a node that
  merely carries one, the game's, as above. A node both a text and a
  span, which Bevy warns of, isn't provided for.
- **A part made a widget leaves the widget around it.** A part given
  `ContentInk` itself (a kit's widget put on a label or a chevron brings
  it) leaves the widget around it as it comes, by an observer
  (`paint::made_a_widget`): its covers are taken back, and what is under
  it, down to nested widgets and `OwnTextColor`, is settled in the new
  widget's ink as it comes, none until its look is first drawn, as text
  moved into it would be; its look draws it from then on. A part made a
  widget before `UiPhase::Looks` is drawn by its look in that frame; one
  made after shows, for that frame, in its own paint, or the ink left as
  its own, and what is under it the same, until its look is first drawn
  in the next. That frame is the accepted cost of taking the ink back as
  the widget comes, whatever the phase, so that no widget ever carries
  the cover of the widget around it. A widget that stops being one, its
  `ContentInk` taken away, is settled with what it inked by
  `paint_newcomers`, in the ink of the widget around it or none, a
  root's too.
- **The painter's commands land as the part is then.** A cover is
  inserted, or one taken back left, only on a part still a text, a span,
  an icon or a mark, itself neither a widget nor kept, in a widget that
  has an ink with no `OwnTextColor` between, and in that widget's ink as
  the command lands (`paint::reached`). So a game's command that takes a
  part out as the painter inks it, landing first, leaves no cover
  behind, and one that moves it into another widget leaves it in that
  widget's ink. A look writes its widget's ink in the world before its
  painter's commands land (`ContentPainter::paint`): a part given its
  first cover is given the ink its widget has then, and a look that gave
  its widget its first ink in a frame, after the kit settled the part,
  wrote it.
- **What a part is left as the ink is taken back.** One with a paint is
  drawn from its paint in that frame; one without is left the ink,
  undimmed, as a raw colour of its own (`used::uncover::<C>`, registered
  for each component whose cover is an ink, `Derived::LEAVES_ITS_COVER`;
  not the outline, whose ring leaves the indicator to
  `derive_outlines`), which the game writes from then on and no fade
  dims. The derivation forgets a node uncovered, so a colour left as the
  node's own is not taken for a write if the node is inked again. A copy
  of a part doesn't copy `Inked` (its clone behaviour is `Ignore`): it
  is inked where it lands.
- **A write the game makes is never undone in silence by the ink.** A
  raw colour written on an inked part is undone in its frame, as on any
  node the kit draws, and a debug build warns once for each stay in a
  widget: a part that leaves and comes back is warned of again, as a
  node painted again is. The warning says what to write instead:
  `OwnTextColor` (or, for an icon or a mark, taking its marker away) and
  a paint of its own, since a paint alone would be covered
  (`Derived::COVERED`). A paint the game writes on an inked part is
  kept, covered, and drawn the moment the part leaves; no later look
  change writes over it.

Why this, and not the paint the kit writes over:

- **No timing dependence.** Were the painter to write the part's paint,
  a game's paint on a text in a widget would stand until the next look
  change and then be lost, in every build, and a text that left a widget
  would keep the kit's last ink as a paint no one could tell from a
  game's: the game's raw writes to it would be undone from then on.
  Removing `OwnTextColor` would repaint nothing until the look next
  changed. With the cover, every outcome depends only on where the part
  is: in a widget and not kept, it is drawn in the ink; otherwise in its
  own paint or colour. The frame a change shows in is that of
  `UiPhase::Looks` after it, as for every kit system
  (`order-the-kits-systems-by-phases`).
- **Marking the paints the kit gave was weighed and rejected.** A marker
  on a paint the painter inserted would let the kit take back only its
  own paints, but the painter would still write over the game's paint
  on a text in a widget, and a game's insert of a paint onto a marked
  text can't be told from the kit's without a second change tick per
  text. The cover keeps the two apart by type.
- **One generic cover, not one type per part.** As three types, the
  covers drifted apart (one had a `colour()` the others lacked, though
  a game reads them). `Inked<C>` keeps them one.
- **The cost.** A kit text spawned painted inside a widget moves
  archetype once, as `Inked` is inserted; a raw text did before too.

### How the used value is worked out

For a node `n` and a colour component `C` the kit owns there:

1. **Computed:** `n`'s `Paint<C>`, or nothing.
   - The game writes it.
   - Or the skin writes it in `Looks`, from the look for the widget's
     `VisualState`, eased (`animate_skins`). The disabled look is one of
     those looks, not a modifier on top of them.
2. **Cover:**
   - For a text, span, icon or mark under a widget (no `OwnTextColor`
     or nested widget between), the widget's ink, which
     `ContentPainter` gives it in `Looks` as its `Inked<C>`. It covers
     the part's paint without touching it, so the paint is drawn again
     in the frame the ink is taken back.
   - For `Outline` on an indicator that shows its ring (the plain marker
     `Ringed`, put on and taken off in `FocusRings` by
     `update_focus_rings`), the outline is `FocusRing`'s width, offset
     and colour. The ring covers the paint without touching it, so the
     paint is the outline again in the frame the ring goes.
   - Otherwise it is `Paint<C>`.
   - On an indicator with no `Paint<Outline>` and no ring, the node has
     no `Outline`. A node that is neither painted, covered nor an
     indicator is not the kit's, and keeps any outline it has.
3. **Fade:** `left` is the product of `FadeOut::left` over every fade
   above `n` in the `UiTree` (popups too), `n`'s own included, read from
   its `anim::Faded` (`Faded::left`). `anim::share_fades` works it out
   once a frame, before the derivation, and `anim::mark_faded` as a node
   is marked, so a node marked after `share_fades` (a fade put on, or a
   node spawned or moved under one, by a game's system in `Last`) has
   its share in that frame too.
4. **Used:** each colour of the value from steps 1 and 2 keeps `left` of
   its alpha (`paint::sealed::dim`), and everything else of it is drawn
   as the paint has it (an outline's width and offset laid out in
   `BeforeLayout`). It is written, and marked for Bevy to draw it again,
   only if anything of it differs from what the node has, so a still
   screen under a settled fade is not drawn again each frame.

No step reads what the node had before. A copy, a move, a despawn, a
deny or `InsertMode::Keep` therefore leaves the kit nothing to reconcile.
At the next derivation, the node is drawn from whatever authored
components it ended up with.

Taking a paint away leaves the node the paint, undimmed, drawn into its
target as a colour of its own from then on (`used::unpaint`, an observer
on `Remove<Paint<C>>`), which no fade dims: under a fade too, it is in
full. Not `C` as it was last drawn: that would leave the node a dimmed
colour as its own for good, #61's defect, which "Alternatives
considered" rejects. A node the kit still draws `C` on once the paint
has gone, covered or marked, is left to the derivation: an indicator
whose paint is taken away is left its ring, or no outline. One whose
marks go in the same removal is not: a paint taken off with the
indicator marker leaves a plain node the paint (`unpaint` reads the
archetype the node ends up in). A skin that drops a component, as
neon's skin swapped off a gradient does, takes the paint and the
component off together, in one tuple removal: the paint alone, taken
away, would leave its colours as the node's own.

### Which phase works it out

The derivation is one module in headless_ui, `used` (crate-private). It
has two systems, one owner per field:

| System | Phase | Owns | Why there |
|---|---|---|---|
| `derive_outlines` | `UiPhase::BeforeLayout` | An `Outline`'s presence, `width` and `offset`, on indicators and on nodes with `Paint<Outline>`. A new `Outline` is inserted with `Color::NONE` | Layout reads the outline's width and offset (`ui_layout_system`). `BeforeLayout` runs after every system ordered before layout (`order-the-kits-systems-by-phases`, the `BeforeLayout` bullet), so a `Paint<Outline>` or a ring given before layout is laid out in that frame |
| `derive_colours::<C>`, one system per paintable `C`, in `used::Derive` | `UiPhase::FinalPaint` | Every colour field of the 15 components, including `Outline::color`, and, for every component but the outline, the rest of it the paint draws. Each writes only its own target, and what Bevy draws it again by (a text's `TextLayoutInfo` for its background, an image's `ImageNodeSize` for its tint), which no other derivation writes, so the systems share no component and run side by side | Bevy reads colours only to draw them. `FinalPaint` comes after everything that spawns, moves or colours nodes in `Update` and `PostUpdate`, as `UiPhase::FinalPaint`'s doc says (`headless_ui::schedule`) |

`used::UsedPlugin` sets both up, once, and is added by
`HeadlessUiPlugin`, `AnimPlugin` and `FocusPlugin`.

The Bevy facts the split rests on, in 0.20.1. Look at them again when
Bevy is upgraded.

- Layout reads an outline's width and offset every frame
  (`ui_layout_system`, `bevy_ui-0.20.1/src/layout/mod.rs`), into the
  `ComputedNode`.
- The UI extraction draws a node again only for a change
  (`extract_uinode_changes`, `bevy_ui_render-0.20.1/src/lib.rs:439-503`):
  to each colour component on the node but `TextBackgroundColor` and
  `InlineImage`; on a span or an inline image, to its `TextColor`,
  `TextBackgroundColor`, the two text decorations' colours or
  `InlineImage`; to `ComputedNode`; to an image's `ImageNode` or
  `ImageNodeSize`; to a text's `TextLayoutInfo`. So a derived colour is marked as changed when it
  changes, and only then.
- A `TextBackgroundColor` is drawn again for a change to it only on a
  span. On a text, the derivation marks the text's `TextLayoutInfo` as
  well, not its `TextColor`, which is the game's or the kit's to draw:
  no UI system of Bevy 0.20 reads the layout's change but the
  extraction (a game's `Changed<TextLayoutInfo>` does see the mark), and
  no write check judges it.
- A tint is drawn through `ImageRedraw`, which marks the image's
  `ImageNodeSize` and never moves `ImageNode`'s tick, so the image is
  not measured and laid out again. An inline image's tint is drawn into
  its `color` and marked there, which Bevy draws an inline image again
  by; the mark has Bevy measure it again before the next layout
  (`Changed<InlineImage>`), which finds the size it had and changes
  nothing.

How each component is written and marked is its `used::UsedValue`:
`Used`, the query for the used value; `Written`, the filter for a node
someone else may have written (its target changed, and for an image its
`ImageNodeSize` too); `found`, what such a write would show
(`Found::Changed`, its tick, or `Found::Tint`, its tint); `draw`, which
writes and marks; `given`, what to give back where the target was taken
away (none for a tint); and `shows`, whether a raw one shows a colour. A
component's `used::Derived` says what covers its paint (`Covered`, on
the node, and `Cover`, a resource: `FocusRing` for the outline), what
marks make the kit draw it (`Marks`), and the rest above (`COVERED`,
`REST`, `LEAVES_ITS_COVER`), so one generic `derive_colours` draws every
component. `Derived::cover` is given the node's covered component, so a
cover can vary by node, as a widget's ink does.

**What each system goes over in a frame:**

- `derive_colours::<C>` goes over every node it draws that is under a
  fade, every frame; those whose paint, `C` (its `Written`) or cover
  changed or came; those no longer covered; and every covered node as
  what covers them all changes (the focus ring). So a ring that comes,
  goes or is restyled is drawn in that frame's `FinalPaint`, whether or
  not its width changed. A node no fade covers any more is still marked
  `Faded` as it goes, with no share, since the fade lets go of it only
  after the derivation (`anim::let_go_of_the_unfaded`): the derivation
  goes over it with the other faded nodes, finds no share, and draws it
  in full, in the frame the fade is taken away or the node moved out. It
  needs no list of the nodes that came out.
- `derive_outlines` goes over the nodes whose paint or `Outline`
  changed or that just became painted, ringed or an indicator; those
  that lost a paint, the ring, the indicator marker or their `Outline`;
  and every ringed node when `FocusRing` changed. It marks an `Outline`
  changed only as it lays it out anew: the colours follow the ring's
  coming, going and restyle themselves. A `FocusRing` restyled after
  layout shows its colour in that frame on every ring, and its width
  and offset from the next, when layout first sees them. A `FocusRing`
  written with the value it had marks no outline.

**The fades' share.** `anim::share_fades`, before `used::Derive`, clears
every `Faded`'s share, then walks down from each fade through what is
under it (popups too), multiplying the fade's share into each node's,
past change detection: a settled fade writes no `Faded`'s change tick,
and the derivation writes a colour only where it changes. A node is
marked with its share as it is marked (`anim::mark_faded`, walking up,
`share_in`), so one marked after `share_fades`, at a sync point later
in `Last`, is drawn and kept as the fades around it have it, and not
taken for one no fade covers and let go of for good. Every
`derive_colours::<C>` reads the share from the node's `Faded`
(`Faded::left`), one lookup per node and component, not a walk up the
tree for each.

**Outside the derivation:**

- `update_focus_rings` stays in `FocusRings`, and puts the plain marker
  `focus::Ringed` on and off. `Ringed` is a sparse marker that requires
  a clear outline (`Outline::new(Val::ZERO, Val::ZERO, Color::NONE)`),
  so an indicator ringed with no outline gets one as the marker goes on,
  not a frame of Bevy's default white one. Its clone behaviour is
  `Ignore`: a copy is ringed by `update_focus_rings`, as one spawned
  there would be.
- The fade keeps ticking (`tick_fades`, in `Behaviour`), holds what it
  holds for inertness (`hold_back::<Pickable>` in `FinalPaint`), works
  out each node's share before the derivation (`share_fades`), and lets
  go of `Faded` where no fade is left, after it.
- The skins and the painter stay in `Looks` and write `Paint<C>` and
  `Inked<C>`, never `C`.

The phases ADR's rule reads "nothing layout or visibility propagation
reads is written after `FocusRings`, except past change detection …, or
to derive the outline, in `BeforeLayout`". A system that reads a used
colour after `Update` gets it as it stands then: as the last
`FinalPaint` drew it, or as written since (the caveat
`UiPhase::FinalPaint`'s doc carries).

### Making a component paintable

A component is made paintable by naming it in `used`'s `derived!`, on
two counts: how it is drawn, as `itself` (into a component of the
paint's own type, `drawn_as_itself!`) or its `own` way (marking what
else Bevy draws it by, or into another component or a part of one); and
what covers its paint, nothing (`bare`) or something the kit shows
(`covered`). The outline is `laid_out` on its own, as it is laid out
before layout as well as drawn. As the code has it:

`derived!(itself: { bare: BackgroundColor, OuterColor,
BackgroundGradient, BorderGradient, BoxShadow, TextShadow,
StrikethroughColor, UnderlineColor; covered: TextColor, BorderColor;
laid_out: Outline; } own: { bare: TextBackgroundColor, TextCursor,
InlineImageTint; covered: ImageTint; })`

Naming it registers its derivation, its paint's reflection, its removal
observer and, for an ink, its uncovering observer. Every component also
takes its `Colours`, beside the others in `paint::sealed`, and a
`used::tests::Fixture`, which every slot but `laid_out` runs the tests
that hold for each paintable component on (`each_drawn`,
`each_fixture!`); one named without a fixture doesn't compile. Then, by
slot:

- *`itself`, `bare`:* nothing more. The macro writes its `Paintable`,
  `Paints` and `UsedValue` (`drawn_as_itself!`), and its `Derived`
  (`uncovered!`).
- *`itself`, `covered`:* its `Derived` by hand, naming its cover
  (`Covered`, `Cover`), `COVERED`'s advice and `LEAVES_ITS_COVER`; the
  macro writes the rest. A cover that is a widget's ink is an
  `Inked<C>`, which `ContentPainter` gives and takes back.
- *`itself`, `laid_out`:* the outline alone, covered by the ring; its
  `Derived` by hand, and tests of its own.
- *`own`, `bare`:* its `Paints` and `UsedValue` by hand, beside each
  other in `used` (for a paint of a type of the kit's, the type, with
  its `Default` and its reflection); the macro writes its `Paintable`
  and `Derived`.
- *`own`, `covered`:* its `Paints`, `UsedValue` and `Derived` by hand;
  the macro writes its `Paintable` alone.

`Paint`'s `Component` impl is written by hand, not derived: Bevy's
derive requires only a type it names (settled question 7), and a tint
brings nothing, so each paint's `Paints::bring` says what it brings.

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
    (`sync_bounds_and_transforms`, `button_changed`, `image_changed` and
    `label_changed`, `bevy_ui-0.20.1/src/accessibility.rs:53-170`).
- **Drag areas hold controls the kit doesn't own.** A drag area holds off
  any control on its path, including the game's own Bevy `Button`s:
  `InteractionDisabled` through `grip::HeldByDragArea` and
  `grip::UnderAnotherButton`, and `ActivateOnPress` through
  `grip::TapsInDragArea`.
- **Bevy and other crates write these components themselves:**
  - `Tab` requires `TabIndex(-1)`, and `update_tablist_derived_state`
    inserts `TabIndex` (`bevy_ui_widgets-0.20.1/src/tabs.rs:84-88, 337`);
  - bevy_feathers inserts and removes `InteractionDisabled`
    (`controls/color_swatch_grid.rs:387-389`) and writes `EntityCursor`
    (`controls/button.rs:276-279`).

The exact table:

| Component | Held by | Since this decision |
|---|---|---|
| `BackgroundColor`, `OuterColor`, `BorderColor`, `BackgroundGradient`, `BorderGradient`, `BoxShadow`, `ImageNode` tint, `TextColor`, `TextShadow`, `TextBackgroundColor`, `StrikethroughColor`, `UnderlineColor`, `TextCursorStyle`, `InlineImage` | nothing (was `anim::Faded`, as `ColourTracks`) | **Derived** from `Paint<C>`, its cover and the fade. Not held |
| `Outline` | nothing (was `focus::Ringed`, at `FocusRing`, and `Faded`'s `ColourTracks`, for its colour) | **Derived** from the ring or `Paint<Outline>`, and the fade. Not held |
| `Pickable` | `anim::Faded`, at `IGNORE` | Held |
| `TabIndex`, `AutoDirectionalNavigation` (`hold::Keys`) | `anim::Faded` and `carousel::OnParkedPage`, off | Held |
| `AccessibilityNode`'s hidden flag (`a11y::HiddenFlag`) | `anim::Faded`, `carousel::OnParkedPage` and `a11y::HiddenFromScreenReaders` | Held |
| `InteractionDisabled` | `grip::HeldByDragArea`, `grip::UnderAnotherButton`, `stepper::AtItsEnd`, `pager::NowhereToTurn`, `choice::OfALockedChoice`, `dropdown::LockedDropdown` | Held |
| `ActivateOnPress` (off) and `TapToActivate` (on) | `grip::TapsInDragArea` | Held |
| `EntityCursor` | `interaction::LooksDisabled`, at "not allowed" | Held for now (settled question 3) |

The cursor is the one held component that might not need to be. It goes
only on widgets built with the kit's `interactive()`, and no Bevy system
writes it. It stays held so that this decision is about colours and the
outline only.

The held components keep #64's fixes, which this decision changes
nothing about: a deny, or an opt-in clone, of a part held off (keys);
`Keep` over a held node, and `Keep` from a free node onto a held one
(locks, `Pickable`, the cursor, the hidden flag); a move under `Keep`,
and a move that leaves a held-off part behind; an opt-in copy of a
game's holder and its part (the mark); a record taken off with what it
holds; and the stand-ins' lifecycle for those parts. This ADR doesn't
claim they cost less: the per-part stand-ins for keys, locks, taps,
picking and the cursor stay.

The rest of the hold model, the keys, locks, taps, picking and hidden
flag, waits on Bevy:

- inherited opacity and an inert subtree switch (#45 item 1);
- inherited picking (item 6);
- clone hooks that are told what a filter left out (item 11).

### Settled questions

Questions this decision raised, and how they are settled:

1. **A node under a fade that has raw colours and no `Paint<C>` is not
   faded.** The other two options each bring back what this decision
   removes. Adopting the raw colours into a paint as the fade starts
   records what the node had, which is the hold, and brings back #61's
   copy defect. Keeping `ColourTracks` for those nodes keeps the whole
   mechanism. A debug build warns once of each such node per stay under
   a fade (`used::warn_of_raw_colours`), as it comes under the fade or as
   a raw colour is written there, naming the paints to give it for the
   raw colours found then (`give it Paint<BackgroundColor>,
   Paint<TextColor> instead`); it is warned of again once it has come
   out from under its fades and gone under one again. A node is warned
   of for a component `C` when it is under a fade, has `C` and no
   `Paint<C>`, the kit doesn't own `C` there (no cover, such as a
   widget's ink, and no mark, such as an indicator's outline), and the
   colour shows (some alpha above 0, `UsedValue::shows`): the clear
   background and border Bevy's `Node` brings, which a fade would leave
   as they are, are not. The warning costs a release build nothing: its
   systems are not added. Only subtree opacity in Bevy (#45, item 1)
   would fade such nodes without the kit recording their colours.
2. **Detecting a game's write to a used component stays in release
   builds.** The fallback was to detect only in debug builds, making
   release builds last-writer-wins, if detection showed an idle cost.
   Measured on fully painted lists, the derivation's filter, which
   checks each painted node's change ticks every frame, costs about
   11 ns per painted node per frame (+2.2% on a 1000-row neon list);
   its `Changed<C>` half, the detection, is about 1% of that frame. On
   screens nearly or wholly unpainted it is within noise (±1.6%). That
   meets the fallback's trigger, but it is not taken: the fallback
   would drop only the detection, and in exchange for that 1%, a game's
   write would stand on some frames and not others, by executor order,
   which is the ambiguity this decision exists to remove. This is a judgment against the question's letter,
   recorded here for the deciders.
3. **The cursor moves out of the hold model in a later slice.** It
   passes this decision's test for leaving the hold, and was held only
   to keep the first slices narrow. No slice of this migration moved it,
   so it is still held (`interaction::LooksDisabled`), and when it moves
   is left open.
4. **#64 was narrowed first, and merged narrowed.** Its fixes for held
   components stayed; its colour stand-ins (`Stand<ColourTracks, C>` for
   the 15 colour components, their 30 observers) and `Own<Outline>` did
   not. The colour defects with filtered clones that it fixed stayed on
   main until 4d removed `ColourTracks`, and with it the colours' record
   a clone could get wrong.
5. **One generic `Paint<C>`, no role tokens and no surface context.**
   Static themed nodes don't follow a palette change.
6. **A clone that denies `Paint<C>` but copies `C` copies the drawn
   colour**, dimmed or ringed, as a raw colour. This is documented
   behaviour, not a defect: the clone was told to copy the used value
   and not the specified one. Pinned by
   `used::tests::a_clone_that_denies_the_paint_copies_its_colour_as_drawn`
   and, for the ring,
   `focus::tests::a_copy_that_leaves_the_indicator_out_keeps_the_ring_as_drawn`.
7. **`Paint<C>` requires its target through its type parameter**, as
   checked in bevy_ecs 0.20.1's source. The derive emits
   `required_components.register_required::<C>(<C as
   Default>::default)` for `#[require(C)]`
   (`bevy_ecs_macro_logic-0.20.1/src/component.rs:276-289`), inside the
   generic `impl<C: …> Component for Paint<C>` (`:360-369`), so each
   `Paint<C>` would register its own `C`. No hook is needed. The impl is
   written by hand, and the same call is made by each paint's type
   (`Paints::bring`), as it requires its target: the derive's
   `#[require]` takes only a type it names (`syn::Path`, `:629-631`),
   and a tint brings nothing and a `TextCursor` brings Bevy's
   `TextCursorStyle`. `used`'s `drawn_as_itself!` writes `bring` for
   each component that is its own paint, from `derived!`'s lists; the
   four other paints write theirs beside how they are drawn. The impl's
   clone behaviour is the derive's for a `Clone` component,
   `ComponentCloneBehavior::clone`, not the cloner's default, which a
   game may set (`used::tests::a_clone_copies_a_paint_whatever_its_default`).
   So a clone that denies the target denies the paint too, as `deny`
   adds what requires a denied component (`filter_deny`,
   `entity/clone_entities.rs:1157-1163`). That is the default
   (`attach_required_by_components`, `:1121`). A clone made
   `without_required_by_components` (`:910-915`) copies the paint, and
   the target comes back by the requirement, so the copy is drawn from
   its paint. A tint requires no image, so a copy that denies a tint's
   image keeps the tint. Pinned by
   `used::tests::a_paint_brings_its_colour` and
   `a_clone_that_denies_the_colour_copies_no_paint`. Bevy's `Node`
   requires `BackgroundColor` and `BorderColor`
   (`bevy_ui-0.20.1/src/ui_node.rs:463-477`), so on a UI node, denying
   either denies the `Node` as well. For those two, the paint's
   requirement matters only on an entity that is not a node.

### Decided along the way

Choices the migration made inside this decision, kept here because the
code follows them:

- **The kits write paints.** neon's and pastel's `themed` and `tinted`
  take a `C: Paintable` and give `Paint<C>`
  (`tinted(Tint::EDGE, BorderColor::all)` is a `Paint<BorderColor>`).
  `themed`'s one use that was no colour, pastel's skin transform, has a
  `template` of its own. The dropdown chevron has no border of its own:
  its border is the ink's cover. Pinned across every screen of both
  kits, as each spawns, restyles, opens a dropdown, lights an edge and
  fades, by `screens`' `every_colour_a_kit_draws_on_a_screen_is_a_paint`,
  which listens for the warnings (`ui_testkit::Warnings`) and hears
  none; what it can't see, a raw colour equal to Bevy's default, its doc
  says.
- **`ImageRedraw` stays.** pastel's pattern layers retexture and crop
  through it, and it is a game's way to tint without layout. A pastel
  pattern layer's query takes its `Paint<ImageTint>` as optional, so a
  layer whose paint a game took away is still printed.
- **Weighed and left:**
  - writing a pattern layer's paint only when its ink changes: every
    other paint of a skin is written in each frame it eases, and the
    derivation marks the image only on a change;
  - keying `derived!`'s test exclusion on something other than its
    `laid_out` slot: the slot holds one type, the outline, so nothing
    else can drop out by it;
  - a helper to take a paint and its component off at once: a tuple
    removal does it, as neon's skin does, and the book says so;
  - `With<ImageNode>` on the painter's icons: a cover waits for its
    image, as a paint does.
- **A test that listens runs alone, in a process of its own**
  (`ui_testkit::alone`), and hears every thread of it, through one
  subscriber for the whole process (`ui_testkit::Warnings`). With Bevy's
  `multi_threaded`, a game's most likely, an app's systems and tasks run
  on a pool all the process's apps share, and a thread waiting in a
  scope runs other apps' tasks: neither a thread nor a span is one
  test's, and a listener of the test's thread would miss its app's
  warnings from the pool, and hear another test's. Listening takes the
  `Alone` that `alone` gives the test in its process, so a test can't
  listen outside it. Weighed and left:
  - a pool for each app: Bevy's pools are statics, one of each for the
    process, and the executor and parallel queries take the static, not
    an app's;
  - running the tests on one thread (`--test-threads=1`): a task a test
    leaves on the pool outlives it, and warns in the next;
  - a test binary of their own for the tests that listen: it can't reach
    the crate's private fixtures they are written with (`used`'s
    `Fixture` and `each_fixture!`);
  - a span to tell the tests apart: Bevy's pools don't instrument the
    futures they spawn, and another test's task, run on the listening
    thread as it waits, is polled inside the span that thread is in.

## Consequences

- **Copies, moves, despawns and filtered clones of coloured nodes are
  correct by construction.** The kit keeps nothing of the node, so
  there is nothing to copy, settle or put back. Five PRs' worth of
  lifecycle handling for colours and the outline went, along with the
  dimension of #64 that cost the most.
- **One limit replaces the hold's limits for colours.** A clone that
  denies `Paint<C>` but copies `C` copies the used value as it is shown:
  dimmed, or the ring. The copy has a raw `C`, which the kit doesn't own.
  Denying the paint is the game saying "not this declaration", and it gets
  the drawn value, much as copying a computed style would.
- **Games have a contract to follow.** They colour through `Skin` and
  `Paint<C>`, not through Bevy's colour components, on every node a fade
  or a ring may reach. Bevy's own examples and third-party UI crates
  write raw components. Such nodes under a kit fade don't fade, and
  writing raw components on kit-painted nodes is undone and warned
  about. This is the biggest cost, and it is the user-visible change.
- **Text colour across spans.** Each span has its own `TextColor` in
  Bevy (`bevy_text-0.20.1/src/text.rs:186-193`), so each span in a
  widget gets its own `Inked<TextColor>`, and a game's span its own
  `Paint<TextColor>`. One more component per text entity is a memory and
  archetype cost. Inheritance stays the kit's `ContentInk` walk, run
  when the ink changes, not at every derivation. bevy_feathers'
  `Propagate<TextColor>` and this kit's derivation would fight over a
  node that has both. That is documented, not supported.
- **Per-widget styles** are still a widget's `Skin`. A per-subtree theme
  (feathers' `ThemeContext`) is not provided.
- **The phases.** `BeforeLayout` derives the outline instead of holding
  it back, and `FinalPaint` derives every colour instead of the fade
  dimming over the game's. "One owner per field" holds: the outline's
  geometry belongs to `derive_outlines`, every other field the kit draws
  belongs to `derive_colours`, each `Paint<C>` has one writer per node
  (the game, or the kit's look systems), and each `Inked<C>` one, the
  painter.
- **The hold model stays** for keys, locks, taps, picking, the cursor
  and the hidden flag. So does its documentation, and so does #64,
  narrowed. It shrinks to those parts until Bevy gives what #45 asks for.
- **What it costs, as measured.** This ADR claimed no speed-up: fewer
  records and observers, but one more component per coloured node and a
  per-frame change check, could come out either way. Each slice was
  measured base against head on one machine (`just bench`'s `fading/*`,
  `easing/*`, `idle/*` with `idle/plain/*` for a screen with nothing
  painted, the moments `screen_appears/*`, `palette_swaps/*` and
  `popup_spawns/neon`, and `just bench-memory`). The outcome:
  - Idle frames are slower only where every node is painted, and only a
    little: about 1% for the write detection, kept (settled question 2).
    `screen_appears/*`, `palette_swaps/*` and `popup_spawns/neon` did
    not move beyond a few percent; an app holds 15-45 KiB more, the new
    types and systems, not a component per node.
  - An ease writes a paint as well as the derived colour each frame: up
    to +2.8% on `easing/neon/100`. Once pastel's skins painted their
    four components (4c), `easing/pastel/100` was +8.5% and
    `fading/pastel/100` +18%, the derivation of each paint walking up
    the tree for its share apart. Working each faded node's share out
    once a frame (4d), with the fade's own loop over raw colours gone,
    took `fading/pastel/100` from 166.1 to 101.9 µs (−38.7%) against its
    base, and below what 4c's own run measured for its base (148.3 µs);
    the eases came within about 1% of their base.

## Migration (done)

Each slice worked end to end, was test-first and passed `just ci`. Until
4d, the fade kept dimming any colour component a node had without its
paint, so no slice before it changed what a game that writes raw colours
saw. The PRs hold each slice's tests, counts and benchmark runs.

- #65: proposed this ADR.
- #64: narrowed to the held components before it merged (settled
  question 4).
- Slice 1, #68: `Paint<C>`, `paint::Paintable`, `used::UsedPlugin` and
  `derive_colours` in `FinalPaint`, for `BackgroundColor`; neon's skins
  paint their fill.
- Slice 2, #71: `Paint<Outline>`, `derive_outlines` in `BeforeLayout`,
  and `Ringed` as a plain marker; the outline left the hold model
  (`Holdable for Outline`, `hold_rings_back`, `hold_back::<Outline>`,
  `Held::hold_at`, `Held::write_over` and `Own<Outline>` went, and
  `HeldAs::at(T)` holds a constant again); `used::Owner` and
  `Drawn::written`.
- Slice 3, #73: `Paint<TextColor>`, and the widget's ink as a cover
  over it (`Inked`), given and taken back by `ContentPainter` and
  `paint_newcomers`; both kits' text helpers spawn painted text, and
  neon's meter paints its text.
- Slice 4a, #76: `Paint<C>` for the eight bare components, each drawn
  whole (`used::Rest`).
- Slice 4b, #77: `Paint<TextBackgroundColor>`, `Paint<TextCursor>`,
  `Paint<ImageTint>` and `Paint<InlineImageTint>`; `used::UsedValue`;
  the tint's write judged by value.
- Slice 4c, #78: the kits write paints, not colours; icons and marks
  covered as text is, under one generic `Inked<C>`; `derived!` named on
  two counts.
- #79: a text or a span that stops being one takes the ink back off
  (`no_longer::<Text, TextColor>`, `no_longer::<TextSpan, TextColor>`).
- Slices 4d and 5, #80, the breaking change: `ColourTracks` and
  `anim/colours.rs` deleted, the fade dims only what the kit draws, the
  raw-colour warning, each node's share worked out once a frame
  (`share_fades`, `mark_faded`); `hold-back-what-others-write` and the
  phases ADR rewritten, and the book.
- #81: a part made a widget leaves the widget around it
  (`made_a_widget`), a widget that stops being one is settled
  (`paint_newcomers`), and each cover command checks the part as it
  lands (`reached`).

`hold-back-what-others-write` says in its status that its colour and
outline parts are superseded, and its body no longer describes them. It
stays proposed: the rest of it is not superseded, so it has no
`superseded_by`.

## Alternatives considered

- **Keep the hold model for everything, with #64 as first written.**
  - For it: games keep writing Bevy's components directly, and a node
    coloured only with raw components still fades.
  - Against it:
    - #64's cost (+3 to 7% on `fading/*` and `screen_appears/*`);
    - the 30 colour stand-in observers;
    - the cases Bevy 0.20.1 still leaves out (#45 item 11), one of them
      for colours;
    - the three cases the fade can't tell apart (#44).
  - Every Bevy release that adds a way to change an entity is a new
    lifecycle edge. Each edge needed a PR (#55, #57, #60, #61, #64).
- **Wait for Bevy.** An inherited UI opacity (#45 item 1) would let the
  fade stop rewriting colours with no contract at all. That is better
  than this decision for nodes the kit doesn't paint, and it would have
  made 4d's break unnecessary. There is no timeline for it. Dimming at
  draw time from a plugin is blocked too, because gradient and text
  extraction are private in `bevy_ui_render` (#45 items 2 and 3, #44).
  Waiting would have left the colour edges in place, and #64's cost in
  front of them. If item 1 lands, the fade's step in the derivation
  becomes Bevy's and `Paint<C>` stays the authored layer, so this
  decision doesn't stand in the way.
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
