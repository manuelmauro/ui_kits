# Values the game writes

Your game and the kit sometimes write the same component on the same
node. A fade has to take every node under it off the pointer, your own
nodes included. A scroll has to hold off the button a drag started on,
even if your code locks and unlocks that button too. A focus ring is an
`Outline`, and your game may want the node to have an outline of its
own.

This page covers what the kit does in those cases. For interaction and
accessibility state it uses the **hold-back model**: it holds, and gives
back. For colours and the outline, **the kit owns the used layer**: you
write a `Paint<C>`, and the kit alone writes Bevy's colour components.

## The kit holds, and gives back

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
inventory. Colours and `Outline` used to be in it, held by a fade and by
a focus ring. The kit derives them instead (below).

## Colours: the kit owns the used layer

Holding colours had a cost. Every way Bevy can copy, move or remove an
entity was a case the record had to handle, and each one needed a fix of
its own. The decision
[The kit owns the used layer](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/the-kit-owns-the-used-layer.md)
takes colours and the outline out of the hold model and splits them into
three layers, named as in CSS:

| Layer | Who writes it | What it is |
| --- | --- | --- |
| **Specified** | Your game | A kit widget's `Skin` and props; the `Palette`, `FocusRing`, `SkinEasing` and `OverscrollGlow` resources; and on any node, a `Paint<C>` for each colour component `C` it wants drawn |
| **Computed** | The kit's look systems | `Paint<C>` on the parts the kit draws, resolved from the palette and eased between looks, and a widget's ink over the text, icons and marks in it |
| **Used** | The kit, and nothing else | Bevy's own `C`, worked out from `Paint<C>`, the ink and the focus ring, then dimmed by the fade |

### Painting a node

You colour a node by giving it a `Paint<C>` of the colour component you
want drawn: `Paint<BackgroundColor>`, `Paint<OuterColor>`,
`Paint<BorderColor>`, `Paint<Outline>`, `Paint<BackgroundGradient>`,
`Paint<BorderGradient>`, `Paint<BoxShadow>`, `Paint<TextColor>`,
`Paint<TextShadow>`, `Paint<TextBackgroundColor>`,
`Paint<StrikethroughColor>`, `Paint<UnderlineColor>`, and three of a
type of the kit's:

- `Paint<TextCursor>`, for an editable text's `TextCursorStyle`. Bevy
  doesn't reflect that style, so the kit's `TextCursor` mirrors it field
  for field, and the paint brings the style;
- `Paint<ImageTint>` and `Paint<InlineImageTint>`, the tint of an
  `ImageNode` or an `InlineImage` and nothing else of it. The image, its
  crop and flip, and an inline image's size stay yours to write field by
  field as you like, laid out in their frame. Only a write to the tint
  is replaced, and a whole new image inserted over a painted one writes
  its tint too: change the texture in place, or through
  `ImageRedraw::retexture`. A tint brings no image: on a node without
  one it waits, and an image that comes, even one you put in place of
  another, is drawn in it. An image you take away is not given back.

A paint brings its component, and is drawn whole: its colours, dimmed
under a fade, and the rest as the paint has it, such as a shadow's
offset or a stop's place. The kits' `themed` and `tinted` helpers
produce a paint of the colour component you give them:
`tinted(Tint::EDGE, BorderColor::all)` is a `Paint<BorderColor>`, so a
node of yours coloured through them is painted too.

- **On a node with a `Paint<C>`, the kit wins** if you write `C`
  anyway, in the same frame. A debug build warns once per entity and
  component, naming the `Paint<C>` to write instead. A write in `Last`
  after `FinalPaint` shows for that frame, and is replaced in the next.
- **Taking a `Paint<C>` away** leaves the node the paint's colours,
  undimmed, as its own raw colour, yours from then on. To take the
  colour off too, remove both at once,
  `remove::<(Paint<BackgroundGradient>, BackgroundGradient)>()`: the
  paint alone would leave the gradient drawn.
- **The outline.** The kit lays a `Paint<Outline>` out from its width
  and offset before layout, and draws its colour in `FinalPaint`. On a
  focus indicator the kit draws the outline whether or not it is
  painted: the ring covers the paint while it shows, and the paint is
  the outline again once the ring goes. An indicator with neither has
  no outline. A raw `Outline` on a painted node or an indicator is
  replaced before it is drawn (removed, on an indicator with neither
  paint nor ring), with a warning in a debug build.

### On kit widgets, the look decides

A skinned widget's fill, frame and glow are paints its `Skin` writes:
if you write `BackgroundColor` on a skinned button, or its paint, the
skin's colour wins. Restyle a kit widget by giving it a different
`Skin`. Every colour a kit draws is a paint: its skins' fills, frames,
glows, shadows and pattern inks, its checkboxes, bars, dots and charts,
the overscroll glow, and every node it spawns in a palette colour.

Text inside a widget is drawn in the widget's ink. The kit gives each
text and span inside it an `Inked<TextColor>`, the ink as it is now, and
takes it back as the text leaves. It never writes your paint: a text's
own `Paint<TextColor>` is covered while the text is in the widget, and
drawn again once it is out. The text leaves the widget by being moved
out of it, or put under `OwnTextColor`; it comes back by being moved in,
or by its `OwnTextColor` being taken away. A node whose `Text` or
`TextSpan` you take away is no longer text, and has the ink taken back
in that frame. A text made a widget itself, given `ContentInk` (as
putting a kit's widget on it does), leaves the widget around it: the ink
is taken back off it in that frame, and what is under it takes the new
widget's ink. A widget that stops being one, its `ContentInk` taken
away, is content again: it and what it inked take the ink of the widget
around it. The kit settles a text that moved, whose `OwnTextColor` came
or went, or whose `ContentInk` went, in `UiPhase::Looks`, so in that
frame if you do it before. A raw text that leaves keeps the ink as its
own raw colour, yours to write from then on. An `InkIcon` and an
`InkMark` take the ink as a text does, as `Inked<ImageTint>` over a
`Paint<ImageTint>` and `Inked<BorderColor>` over a `Paint<BorderColor>`,
and have it taken back as a text does, and as they lose their `InkIcon`
or `InkMark`.

- Text of your own inside a kit widget gets `OwnTextColor` and a
  `Paint<TextColor>`: under `OwnTextColor` the ink never reaches it, and
  a raw text there is given nothing.
- A raw colour written on an inked text, icon or mark is replaced in its
  frame, with a warning in a debug build saying to give it
  `OwnTextColor` and a paint, as a paint alone would not show.

### Under a fade, paints dim

`FadeOut` dims every colour the kit draws from a paint (and a widget's
ink, and a focus ring), on the node and everything under it. Each
colour keeps the fades' share of its alpha, worked out once a frame:
under two fades, both shares. A paint you write during the fade fades
from there, and every paint is drawn in full once the fade is removed.
Nothing of the node is recorded, so copying, moving or despawning a
faded node needs no care. The fade is also what makes the subtree inert
from its first frame:

```rust,ignore
{{#include ../../../crates/showcase/examples/book_values.rs:fade}}
```

**A raw colour does not fade.** A node under a fade coloured only with
Bevy's own components, with no `Paint<C>`, stays as it is: the colour is
yours, and the kit doesn't touch it. A debug build warns once per such
node, as it comes under the fade or as you write the colour there,
naming the paints to give it instead. A raw colour that is clear (as
Bevy's `Node` brings its background and border) isn't warned of, since
dimming it would change nothing. A raw colour the kit leaves a node
under a fade is one too, and warned of: the paint's colour, as its
`Paint<C>` is taken away, or the ink, as a raw text leaves its widget.
The kit no longer draws it, so give the node a paint to keep it fading.
Bevy's examples and third-party UI
crates write raw components, so their nodes don't fade under a kit's
fade until they are painted.

Pickability, keys, locks, taps, the screen readers' hidden flag and (for
now) the cursor all stay held, as described above. Bevy reads those on
each node directly, and the kit has to reach nodes it doesn't paint, so
there is no layer for it to own there.

## Recap

- The kit holds what it must override and gives you back your latest
  write once it lets go. Write Bevy's interaction components as usual.
- Colour nodes through `Paint<C>`: the kit derives Bevy's colours from
  it, and replaces a raw write to a painted colour.
- On kit widgets, colours come from the `Skin` and the `ContentInk`.
  Restyle through the skin.
- A fade dims every paint under it and makes the subtree inert. A raw
  colour without its paint doesn't fade.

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
