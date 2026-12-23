# The frame schedule

Bevy runs systems in parallel and, unless you say otherwise, in any
order. A UI can't work like that. A pager turned from code has to be
turned before its label is written. A fade has to dim what was painted
that frame, not the frame before. headless_ui settles this with one
public set enum, `UiPhase`. Every system of every kit runs in a phase
of its schedule (in exactly one, except the release of focus under a
fade, which runs in two), and the kits order phases, not pairs of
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
| `FocusRings` | `PostUpdate` | Focus that can't stay is let go again, after Bevy's menus have moved it, and then each indicator whose ring shows is marked, for `BeforeLayout` and `FinalPaint` to draw. |
| `BeforeLayout` | `PostUpdate` | Inside Bevy's `UiSystems::Layout`, just before layout reads the nodes. The kit has the last word over what layout reads that it derives: each outline it draws is laid out from its `Paint<Outline>` or its focus ring. |
| *layout* | `PostUpdate` | Bevy's `ui_layout_system`. |
| `AfterLayout` | `PostUpdate` | After layout and Bevy's post-layout work, before the accessibility tree is built. Only what is drawn or read by screen readers is written here: pattern layers are fitted to their nodes, and nodes held hidden from screen readers stay hidden. |
| `FinalPaint` | `Last` | The fades' share of each faded node is worked out, and the kit draws every colour it owns from its paint, ink or ring, dimmed by that share, however late in the frame it was painted. The fades hold `Pickable` again, and let go of what no fade covers any more. |

`UiPhase`'s API docs give the Bevy sets each phase is ordered against.
A [reference page](../contributing/planned-pages.md#uiphase) for them is
planned.

## Where your systems go

Each kit re-exports `UiPhase` in its `schedule` module. Import it from
your kit, not from `headless_ui`: a game that depends on `headless_ui`
beside its kit risks a second copy at another revision, and
`.before(UiPhase::Parts)` against that copy still compiles but orders
against a set nothing configures, so it silently does nothing:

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
  `.before(UiPhase::Structure)`. A page spawned after `Structure` is
  shielded from taps, and a skin is dressed, a frame late. Spawning in `Update`, as
  most games do, is already early enough.
- **It writes what layout reads in `PostUpdate`**, a node's
  `Paint<Outline>` included: put it before Bevy's `UiSystems::Layout`, as
  Bevy itself requires.
- **It paints nodes in `Last`**: put it `.before(UiPhase::FinalPaint)`,
  so a paint is drawn, and a fade dims it, in the frame that draws it.

A system that isn't ordered against any of them may run on either side
of any phase in its schedule, and that can change from frame to frame.
If the order matters to you, state it.

## What the kit derives, and where

Following the accepted decision
[The kit owns the used layer](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/the-kit-owns-the-used-layer.md),
two phases derive what Bevy draws, rather than holding back your writes:

- `BeforeLayout` lays out each outline the kit owns (its width and
  offset) from the focus ring or a `Paint<Outline>`.
- `FinalPaint` works out each faded node's share of the fades around it,
  once, then draws every colour the kit owns from its `Paint<C>` or what
  covers it (a widget's ink, a focus ring), dimmed by that share. A tint
  is drawn without laying the image out, and an inline image's size is
  left to you, as layout reads it before `FinalPaint`. A colour with no
  paint is yours, and no fade dims it.

[Values the game writes](values-the-game-writes.md#colours-the-kit-owns-the-used-layer)
says what that means for your code.

## Recap

- Every kit system is in a `UiPhase`. Order your systems against the
  phases, not against the kits' systems.
- Change widgets before `Parts`. Read the kits' results after `Looks`.
- In `PostUpdate`, spawn kit widgets before `Structure`. In `Last`, paint
  before `FinalPaint`.

## Next steps

- [Values the game writes](values-the-game-writes.md): what happens when
  your system writes a component the kit writes too.
- The decision behind the phases, why each one sits where it does, and
  the rules the kits' systems keep in them:
  [Order the kits' systems by phases](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/order-the-kits-systems-by-phases.md).
