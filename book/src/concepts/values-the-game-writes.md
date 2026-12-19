# Values the game writes

Your game and the kit sometimes write the same component on the same
node. A fade has to take every node under it off the pointer, your own
nodes included. A scroll has to hold off the button a drag started on,
even if your code locks and unlocks that button too. A focus ring is an
`Outline`, and your game may have given the node an outline of its own.

This page covers what the kit does in those cases today, which is the
**hold-back model**, and the direction it has accepted for colours, in
which **the kit owns the used layer**. That direction hasn't landed yet,
and the page marks it as upcoming wherever it applies.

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
| `InteractionDisabled` | drag areas, a stepper key at its end, a pager step with nowhere to turn, a locked choice, a locked dropdown |
| `ActivateOnPress` and `TapToActivate` | drag areas, so that controls in them activate on a tap |
| `EntityCursor` | `interactive()` widgets, at "not allowed" while they look disabled |
| `Outline` | a focus ring, while it shows |

The table follows the
[used-layer ADR](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/the-kit-owns-the-used-layer.md)'s
inventory.

### Colours today

Colours work differently, in two ways.

**On kit widgets, the look decides.** A skinned widget's fill, frame and
glow come from its `Skin`. The text inside it comes from its
`ContentInk`. If you write `BackgroundColor` on a skinned button, the
skin writes over it the next time the look eases. To restyle a kit
widget, give it a different `Skin`. To keep a different colour on text
inside a widget, mark the text `OwnTextColor` and give it its own
`TextColor`.

**Under a fade, everything dims.** `FadeOut` dims every colour that
Bevy's UI draws, on the node and everything under it: backgrounds,
borders, outlines, gradients, shadows, image tints, text and its
decorations. It keeps each colour as it would be without the fade, so a
colour you write during the fade is faded too, and comes back undimmed
when the fade is removed. It is also what makes the subtree inert from
its first frame:

```rust,ignore
{{#include ../../../crates/showcase/examples/book_values.rs:fade}}
```

The fade tells its own writes apart from yours, by change tick or by
value. It can't tell every case apart. `FadeOut`'s API docs list the
ones it gets wrong, such as a shadow or gradient stop you write to
exactly what the fade left it as.

## Upcoming: the kit owns the used layer

> **Accepted, not yet landed.** Nothing in this section is in the code
> yet. `Paint<C>` doesn't exist on `main`. The decision lands in
> vertical slices, and this page will change as they do.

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

Once the slices land:

- **You colour nodes a fade or a ring may reach through `Paint<C>`**,
  such as `Paint<BackgroundColor>`, and not through Bevy's colour
  components. The kits' `themed` and `tinted` helpers will produce
  paints for you.
- **You give a focus indicator its own outline with `Paint<Outline>`.**
- **Text of your own inside a kit widget** gets `OwnTextColor` and a
  `Paint<TextColor>`.
- **If you write a used component anyway**, the kit wins in the same
  frame. A debug build warns once per entity and component, naming the
  `Paint<C>` to write instead.
- **Breaking change:** in the last colour slice, a node under a fade that
  is coloured only with raw Bevy components stops fading. A debug build
  warns once per such node.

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
- Upcoming: colours move to `Paint<C>`, which the kit derives Bevy's
  colours from. Interaction and accessibility state stays held.

## Next steps

- [Fades and inert subtrees](fades.md): everything a fade does.
- [Taps, drags and drag areas](drag-areas.md): which controls a drag area
  holds off, and when.
- The full model, with every edge case:
  [Hold back what others write](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/hold-back-what-others-write.md).
