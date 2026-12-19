# The frame schedule

Bevy runs systems in parallel and, unless you say otherwise, in any
order. A UI can't work like that. A pager turned from code has to be
turned before its label is written. A fade has to dim what was coloured
that frame, not the frame before. headless_ui settles this with one
public set enum, `UiPhase`. Every system of every kit runs in exactly
one phase of its schedule, and the kits order phases, not pairs of
systems.

The phases are public so that you can order your own systems against
them. This page explains what each phase is for and where your systems
go.

## The phases

In the order they run in a frame:

| Phase | Schedule | What the kits do in it |
| --- | --- | --- |
| `Ready` | `PreUpdate` | Prepare for this frame's input before Bevy sends pointer events and keys. Lost drags are forgotten, and focus that can't stay where it is (under a fade, on a carousel page off the keys) is let go. |
| `Hovered` | `PreUpdate` | Between picking's hover maps and the pointer events it sends from them. A press with a button other than a pointer's primary is held off. |
| `Input` | `PreUpdate` | After picking and focus dispatch, read what they sent. Drags and swipes end, flings are caught, and the window's size class is followed. |
| `Parts` | `Update` | Kit widgets and their headless parts agree. The parts' checks and locks (`Checked`, `InteractionDisabled`) follow what the parts say. |
| `VisualStates` | `Update` | Quick taps settle, and every `VisualState` is worked out. |
| `Behaviour` | `Update` | What widgets do: popups open and close, carousels move, scrolls fling, fades tick, labels and displays show their values. |
| `Looks` | `Update` | How widgets show what they are now. Skins ease, content is painted, and controls are named to screen readers. |
| `Structure` | `PostUpdate` | The tree and the layout inputs, before Bevy prepares and stacks the UI. Nodes are spawned, despawned and reparented, skins are dressed, pages and popups are placed, and the text scale and safe area are applied. |
| `FocusRings` | `PostUpdate` | Focus that can't stay is let go again, after Bevy's menus have moved it, and then the focus rings are drawn. |
| `BeforeLayout` | `PostUpdate` | Inside Bevy's `UiSystems::Layout`, just before layout reads the nodes. The kit has the last word over what layout reads that it holds at a value, such as a focus ring's outline. |
| *layout* | `PostUpdate` | Bevy's `ui_layout_system`. |
| `AfterLayout` | `PostUpdate` | After layout and Bevy's post-layout work, before the accessibility tree is built. Only what is drawn or read by screen readers is written here: pattern layers are fitted to their nodes, and nodes held hidden from screen readers stay hidden. |
| `FinalPaint` | `Last` | The fades dim what the frame draws, however late in the frame it was coloured. |

[`UiPhase`](../reference/ui-phase.md) in the reference lists the Bevy
sets each phase is ordered against.

## Where your systems go

`UiPhase` is in headless_ui's `schedule` module, which the kits don't
re-export. To order against it, depend on `headless_ui` at the same
revision as your kit:

```rust,ignore
{{#include ../../../crates/showcase/examples/book_phases.rs:imports}}
```

Then place each system by what it does with the kits' widgets.

**It changes a kit widget from code** (a carousel's page, a dropdown's
choice, options or open state, a control disabled): put it in `Update`,
`.before(UiPhase::Parts)`. In `Parts` the kits' widgets and their parts
take the change up, so it shows in the same frame.

**It reads what the kits did this frame** (a look, a label, a
`ContentInk`, a `VisualState`): put it `.after(UiPhase::Looks)`. `Looks`
is the kits' last phase in `Update`, but nothing orders it against your
own `Update` systems, so you have to.

```rust,ignore
{{#include ../../../crates/showcase/examples/book_phases.rs:app}}
```

```rust,ignore
{{#include ../../../crates/showcase/examples/book_phases.rs:systems}}
```

Three more cases are rarer:

- **It spawns, despawns or moves kit widgets or their parts in
  `PostUpdate`** (a carousel's pages, a skinned widget): put it
  `.before(UiPhase::Structure)`. A page spawned after `Structure` gets its
  shield, and a skin is dressed, a frame late. Spawning in `Update`, as
  most games do, is already early enough.
- **It writes what layout reads in `PostUpdate`**, a widget's `Outline`
  included: put it before Bevy's `UiSystems::Layout`, as Bevy itself
  requires.
- **It colours nodes in `Last`**: put it `.before(UiPhase::FinalPaint)`,
  so a fade dims the colour in the frame that draws it.

A system that isn't ordered against any of them may run on either side
of any phase in its schedule, and that can change from frame to frame.
If the order matters to you, state it.

## The rules the phases keep

The kits hold themselves to four rules. Knowing them tells you what you
can rely on:

- **Nothing that layout or visibility propagation reads is written after
  `FocusRings`.** There are two exceptions: writes made past change
  detection (as `ImageRedraw` does), and holding back what others wrote,
  in `BeforeLayout`. After layout, the kits write only what is drawn or
  read by the accessibility tree.
- **A pass that needs the last word goes at a schedule boundary.** The
  fades run in `Last`, after everything `Update` and `PostUpdate` spawn,
  move or colour.
- **Each field has one owner**, which writes it only when it really
  changes, so a settled screen doesn't keep rewriting itself.
- **Invariants are kept in structure**, through relationships, required
  components and children, not by systems that patch them up afterwards.

## What changes slice by slice

The accepted decision
[The kit owns the used layer](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/the-kit-owns-the-used-layer.md)
changes what two phases do, slice by slice:

- From slice 1 on, `FinalPaint` draws a node's `BackgroundColor` from
  its `Paint<BackgroundColor>`, before the fades dim it. By slice 4 it
  derives every colour from `Paint<C>` and the fade, instead of the fade
  dimming over the game's colours.
- From slice 2 on, `BeforeLayout` *derives* a node's outline from the
  focus ring or a `Paint<Outline>`, instead of holding back the game's
  writes to it.

[The banner on Values the game writes](values-the-game-writes.md#in-slices-the-kit-owns-the-used-layer) says how to tell which
slices have landed, and what each one means for your code.

## Recap

- Every kit system is in one `UiPhase`. Order your systems against the
  phases, not against the kits' systems.
- Change widgets before `Parts`. Read the kits' results after `Looks`.
- In `PostUpdate`, spawn kit widgets before `Structure`. In `Last`, colour
  before `FinalPaint`.

## Next steps

- [Values the game writes](values-the-game-writes.md): what happens when
  your system writes a component the kit writes too.
- The decision behind the phases, and why each one sits where it does:
  [Order the kits' systems by phases](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/order-the-kits-systems-by-phases.md).
