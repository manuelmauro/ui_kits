# Values the game writes

Your game and the kit sometimes write the same component on the same
node. A fade has to take every node under it off the pointer, your own
nodes included. A scroll has to hold off the button a drag started on,
even if your code locks and unlocks that button too. A focus ring is an
`Outline`, and your game may want the node to have an outline of its
own.

This page covers what the kit does in those cases today, which is the
**hold-back model**, and the direction it has accepted for colours, in
which **the kit owns the used layer**. That direction lands in slices,
and the page says which slice each change comes in.

## Today: the kit holds, and gives back

When the kit needs a node to have a component its own way for a while,
it *holds* the node. While the node is held, writes from anyone else are
recorded and held back. Once the last holder lets go, the node gets the
latest of those writes back. Nothing you write is thrown away, and you
keep using Bevy's components as you normally would.

Write them as usual, but don't read them back to learn your own state:
while a node is held, the component shows the kit's value. Keep your own
state, as the example does with `ShopLocked`.

```rust,ignore
{{#include ../../../crates/showcase/examples/book_values.rs:lock}}
```

The shop button sits in a `NeonScroll`. Once a finger that landed on it
drags past `DRAG_SLOP`, the scroll holds the button off with
`InteractionDisabled` until the drag ends, so lifting the finger doesn't
activate it. Press `L` during the drag and your lock is recorded. When
the drag lets go, the button stays locked, because yours was the latest
write. Press `L` once more during the next drag and the button comes
back unlocked when that drag ends. The scroll's hold alone doesn't make
the button look disabled: it only looks disabled if it would be locked
without the hold.

### Holders and records

Two words from the code are useful here:

- A **holder** is a component the kit puts on each node it holds, such
  as `grip::HeldByDragArea` on a control a drag area holds off, or the
  fade's own holder on every node under a fade. Several holders can
  hold the same thing on one node: a stepper key can be at the end of
  its range *and* under a drag.
- A **record** is kept per node for each thing held. It counts the
  holders on the node and keeps what the node would have without them.
  The node is let go only when the count reaches zero.

You don't create either. You only need to know that the kit counts
holders exactly, so a stepper key leaving the end of its range doesn't
undo a drag's hold on it, or the other way round.

### What is held, and by what

| Component | Held by |
| --- | --- |
| `Pickable` | a fade, at `Pickable::IGNORE` |
| `TabIndex`, `AutoDirectionalNavigation` | a fade, and a carousel page off the keys, which take them off |
| the hidden flag of `AccessibilityNode` | a fade, a carousel page off the keys, and `HiddenFromScreenReaders` |
| `InteractionDisabled` | drag areas, a stepper key at its end, a pager step with nowhere to turn, a locked choice, a locked dropdown, and a control pressed with another button than a pointer's primary, for that frame |
| `ActivateOnPress` and `TapToActivate` | drag areas, so that controls in them activate on a tap |
| `EntityCursor` | `interactive()` widgets, at "not allowed" while they look disabled |

The table follows the
[used-layer ADR](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/the-kit-owns-the-used-layer.md)'s
inventory. `Outline` used to be in it, held by a focus ring while the
ring showed. From slice 2 on the kit derives it instead (below).

### Colours today

Colours work differently, in two ways.

**On kit widgets, the look decides.** A skinned widget's fill, frame and
glow come from its `Skin`. The text inside it comes from its
`ContentInk`, which the kit gives each text as its `Inked<TextColor>` (from slice 3
on, below). If you write `BackgroundColor` on a skinned
button, the skin's colour wins: restyle a kit widget by giving it a
different `Skin`. To keep a different colour on text inside a widget,
mark the text `OwnTextColor` and give it a `Paint<TextColor>` of its
own.

**Under a fade, everything dims.** `FadeOut` dims every colour that
Bevy's UI draws, on the node and everything under it: backgrounds,
borders, outlines, gradients, shadows, image tints, text and its
decorations. It keeps each colour as it would be without the fade, so a
colour you write during the fade is faded too, and comes back undimmed
when the fade is removed. A colour the kit draws from a paint (below) is
not yours to write: the kit dims the paint instead, and replaces your
write. The fade is also what makes the subtree inert from its first
frame:

```rust,ignore
{{#include ../../../crates/showcase/examples/book_values.rs:fade}}
```

The fade tells its own writes apart from yours, by change tick or by
value. It can't tell every case apart. `FadeOut`'s API docs list the
ones it gets wrong, such as a shadow or gradient stop you write to
exactly what the fade left it as.

## In slices: the kit owns the used layer

> **Accepted, landing in slices.** The ADR's
> [slice list](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/the-kit-owns-the-used-layer.md#migration-in-vertical-slices)
> says which slices have landed. Until the last colour slice (slice 4d),
> the fade keeps dimming the colours a node has without a `Paint<C>`, so
> a game that colours its nodes with Bevy's own colour components sees no
> change. Each change below names the slice it comes in, and what this
> page says under "Today" holds until that slice.

Holding colours has a cost. Every way Bevy can copy, move or remove an
entity is a case the record has to handle, and each one has needed a fix
of its own. The decision
[The kit owns the used layer](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/the-kit-owns-the-used-layer.md)
takes colours and the outline out of the hold model and splits them into
three layers, named as in CSS:

| Layer | Who writes it | What it is |
| --- | --- | --- |
| **Specified** | Your game | A kit widget's `Skin` and props; the `Palette`, `FocusRing`, `SkinEasing` and `OverscrollGlow` resources; and on any node, a `Paint<C>` for each colour component `C` it wants drawn |
| **Computed** | The kit's look systems | `Paint<C>` on the parts the kit draws, resolved from the palette and eased between looks |
| **Used** | The kit, and nothing else | Bevy's own `C`, worked out from `Paint<C>` and the focus ring, then dimmed by the fade |

Slice by slice:

- **From slice 1 on, `Paint<BackgroundColor>` exists**, and neon's skins
  paint their fill through it. The other colour components get their
  `Paint<C>` in later slices, so until then they are coloured as today.
- **On a node with a `Paint<C>`, the kit wins** if you write `C`
  anyway, in the same frame. A debug build warns once per entity and
  component, naming the `Paint<C>` to write instead. From slice 1 on
  that covers painted backgrounds.
- **Taking a `Paint<C>` away** leaves the node the paint's colours,
  undimmed, as its own. Under a fade, the fade dims them from there and
  puts them back in full. To take the colour off too, remove both at
  once, `remove::<(Paint<BackgroundGradient>, BackgroundGradient)>()`:
  the paint alone would leave the gradient drawn.
- **From slice 2 on, you give a node an outline with
  `Paint<Outline>`.** The kit lays it out from the paint's width and
  offset before layout, and draws its colour in `FinalPaint`, dimmed
  under a fade. On a focus indicator the kit draws the outline whether
  or not it is painted: the ring covers the paint while it shows, and the
  paint is the outline again once the ring goes. An indicator with
  neither has no outline. A raw `Outline` on a painted node or an
  indicator is replaced before it is drawn (removed, on an indicator with
  neither paint nor ring), with a warning in a debug build; one written
  in `Last` after `FinalPaint` shows its colour for that frame, and is
  replaced in the next.
- **From slice 3 on, text is painted.** A text or span with a
  `Paint<TextColor>` is drawn from it, dimmed under a fade. The kits'
  text helpers (`theme::text` and the rest) spawn text with its paint
  already on.
- **Who owns text inside a kit widget.** The widget's ink is drawn over
  the text and spans inside it: the kit gives each one an `Inked<TextColor>`, the
  ink as it is now, and takes it back as the text leaves. It never
  writes your paint: a text's own `Paint<TextColor>` is covered while
  the text is in the widget, and drawn again once it is out. The text
  leaves the widget by being moved out of it, or put under
  `OwnTextColor`; it comes back by being moved in, or by its
  `OwnTextColor` being taken away. A node whose `Text` or `TextSpan`
  you take away is no longer text, and has the ink taken back in that
  frame. The kit settles a text that moved, or whose `OwnTextColor`
  came or went, in `UiPhase::Looks`, so in that frame if you do it
  before. A raw text that leaves keeps the ink as its
  own raw colour, yours to write from then on, and fades as before until
  slice 4.
  - Text of your own inside a kit widget gets `OwnTextColor` and a
    `Paint<TextColor>`: under `OwnTextColor` the ink never reaches it, and
    a raw text there is given nothing.
  - A raw `TextColor` written on a painted or inked text is replaced in
    its frame, with a warning in a debug build. On an inked text the
    warning says to give it `OwnTextColor` and a paint, as a paint alone
    would not show.
- **From slice 4a on, the other bare colour components are painted
  too:** `Paint<OuterColor>`, `Paint<BorderColor>`,
  `Paint<BackgroundGradient>`, `Paint<BorderGradient>`,
  `Paint<BoxShadow>`, `Paint<TextShadow>`, `Paint<StrikethroughColor>`
  and `Paint<UnderlineColor>`. A paint is drawn whole: its colours,
  dimmed under a fade, and the rest as the paint has it, such as a
  shadow's offset or a stop's place; a write to any of it is replaced.
- **From slice 4b on, the rest of what Bevy draws in colour is painted
  too:**
  - `Paint<TextBackgroundColor>`, drawn whole like the others;
  - `Paint<TextCursor>`, for an editable text's `TextCursorStyle`. Bevy
    doesn't reflect that style, so the kit's `TextCursor` mirrors it
    field for field, and the paint brings the style;
  - `Paint<ImageTint>` and `Paint<InlineImageTint>`, the tint of an
    `ImageNode` or an `InlineImage` and nothing else of it. The image,
    its crop and flip, and an inline image's size stay yours to write
    field by field as you like, laid out in their frame. Only a write to
    the tint is replaced, and a whole new image inserted over a painted
    one writes its tint too: change the texture in place, or through
    `ImageRedraw::retexture`. A tint brings no image: on a node without
    one it waits, and an image that comes, even one you put in place of
    another, is drawn in it. An image you take away is not given back.

- **From slice 4c on, the kits write paints, not colours.** Every
  colour a kit draws is a paint the kit derives: its skins' fills,
  frames, glows, shadows and pattern inks, its checkboxes, bars, dots
  and charts, the overscroll glow, and every node it spawns in a palette
  colour. The kits' `themed` and `tinted` helpers produce a paint of the
  colour component you give them: `tinted(Tint::EDGE, BorderColor::all)`
  is a `Paint<BorderColor>`, so a node of yours coloured through them is
  painted too. An `InkIcon` and an `InkMark` take the widget's ink as a
  text does, as a cover over their own paint (`Inked<ImageTint>` over a
  `Paint<ImageTint>`, `Inked<BorderColor>` over a `Paint<BorderColor>`,
  as a text's `Inked<TextColor>` is over its `Paint<TextColor>`), taken
  back as they leave the widget, are put under `OwnTextColor`, or lose
  their `InkIcon` or `InkMark`. A raw tint or border written on one is
  replaced, with a warning saying to give it `OwnTextColor` and a paint.
- **In slice 4d, the breaking one,** you colour nodes a fade may reach
  through `Paint<C>`, such as `Paint<BackgroundColor>`, and not through
  Bevy's colour components. A node under a fade that is coloured only
  with raw Bevy components stops fading, and a debug build warns once
  per such node.

What doesn't change: restyling a kit widget is still done through its
`Skin`. Pickability, keys, locks, taps, the screen readers' hidden flag
and (for now) the cursor all stay held, as described above. Bevy reads
those on each node directly, and the kit has to reach nodes it doesn't
paint, so there is no layer for it to own there.

## Recap

- Today, the kit holds what it must override and gives you back your
  latest write once it lets go. Write Bevy's components as usual.
- On kit widgets, colours come from the `Skin` and the `ContentInk`.
  Restyle through the skin.
- A fade dims every colour under it and makes the subtree inert.
- Slice by slice, colours move to `Paint<C>`, which the kit derives
  Bevy's colours from. Interaction and accessibility state stays held.

## Next steps

- `FadeOut`'s API docs: everything a fade does, until
  [Fades and inert subtrees](../contributing/planned-pages.md#fades-and-inert-subtrees)
  is written.
- The [drag-areas ADR](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/follow-one-finger-per-drag-area.md):
  which controls a drag area holds off, and when, until
  [Taps, drags and drag areas](../contributing/planned-pages.md#taps-drags-and-drag-areas)
  is written.
- The full model, with every edge case:
  [Hold back what others write](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/hold-back-what-others-write.md).
