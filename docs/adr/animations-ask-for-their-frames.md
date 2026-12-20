---
type: Architecture Decision Record
title: Animations ask for the frames they move in
description: Every kit animation that moves on its own, by the clock rather than by input, writes Bevy's RequestRedraw (through headless_ui's schedule::NextFrame) in each frame after which it is still on its way, and in no other; a game's pacing needs no guess at what the kit is doing, and a settled screen asks for nothing.
tags: [architecture, performance, animation, pacing]
generated:
  by: arkouda/0.8.0
  at: 2026-12-20T10:09:52Z
status: draft
lifecycle: proposed
deciders: [manuelmauro]
---

# Animations ask for the frames they move in

## Status

Proposed

## Context

A game on a phone doesn't draw every frame the display shows. It paces
itself: Bevy's `WinitSettings` in `UpdateMode::Reactive` runs a frame for
input, when its wait is over, and when the frame before wrote
`RequestRedraw` (bevy_winit 0.20.1, `WinitAppRunnerState::redraw_requested`).
`WinitSettings::desktop_app()` waits five seconds, `mobile()` a 60th. A
game may also choose its own rate from what the screen does (nback draws
at 30 fps when idle and at the display's rate when busy, and asks
Android's display for the same rate).

The kits animate on their own, by the clock and not by input:

- a `FadeOut` (`anim::tick_fades`);
- a scroll's fling (`scroll::fling`);
- an edge's glow fading once it is let go of, or once a fling strikes it
  (`overscroll::glow_edges`);
- a carousel's pan springing to its page (`headless::carousel::move_carousels`);
- each kit's skins easing to the look of a new state (neon's and
  pastel's `animate_skins`).

None of them said so. A game could only guess when the kit was busy,
from what it knew of the kit's state, and the guesses fell short. nback
kept its full rate for a second after any input, and while a scroll's
`ScrollDrag::flinging()` was true. A fling that ran into an edge more
than a second after the last touch stopped in the frame it lit the edge,
so nback went idle in that frame, and the glow faded at the idle rate. In
an app that waits longer when idle, as `desktop_app()` does, it would
stop part way, lit, until the next input. A skin easing after a page
turned from code, a fade begun by a timer, and a carousel turned by a
game were the same: each depended on the game's pacing to guess it
busy.

Whoever animates is the one who knows that it is animating, and it is
responsible for keeping frames coming while it does. Bevy already has the
signal for this. `RequestRedraw` is what a reactive app waits for, and
any system can read it.

## Decision

Every kit system that moves something on its own asks for the next
frame, through `headless_ui::schedule::NextFrame`, which writes Bevy's
`RequestRedraw`. It asks in each frame after which what it moves is still
on its way, and in no other:

- **Asked for:** a fade not over; a fling still flinging; a glow let go
  of and not yet out; a carousel's pan, under no finger, not yet settled
  on its page; a skin not yet at its target look.
- **Not asked for:** in the frame that draws the end of a motion (the
  fade over, the fling stopped, the glow out, the pan on its page, the
  look reached). That frame is the last one the motion needs.
- **Not asked for** while a finger holds what moves (a glow pulled, a
  pan dragged). The finger moves it, and the finger's input wakes the
  app. Asking would keep a phone at its full rate for as long as a finger
  rests on the screen.

The system that moves an animation asks after moving it for the frame,
once per frame for all it moves, in the phase it moves it in (see
*Order the kits' systems by phases*). A request is therefore there for
anything that reads it later in the frame, such as a game's pacing in
`Last`. The phases' plugin, which every public plugin of headless_ui
adds, registers `RequestRedraw` once, so the kits need no `WindowPlugin`
to run and no animating plugin can forget it.

What a game gets from this:

- A game whose pacing is only `WinitSettings` in `Reactive` mode needs
  nothing else. Every kit animation is drawn to its end at the rate the
  display allows, and a settled screen lets the app sleep.
- A game whose pacing picks a frame rate reads `RequestRedraw`: a frame
  that wrote one has something moving. It doesn't look at the kit's
  state.
- A new kit animation keeps the same rule. A system that moves state by
  `Time` takes a `NextFrame`, and its screen test (below) shows that it
  asks.

The rule is tested on whole screens, in each kit (`screens/tests/counts.rs`),
with an app run as a reactive app with nothing else to wake it would run:
the frame of the last input, then each frame the frame before asked for.
For each animation above, the frames stop, the last one draws the end of
the motion, and the next frame, which such an app wouldn't run, writes
nothing. A settled screen asks for no frame, and nor does a finger held
still on a pulled scroll or a dragged carousel.

## Consequences

- A game's pacing goes by one signal, the one Bevy's own runner goes by,
  and no longer guesses at kit state. nback's guess, `ScrollDrag::flinging`,
  goes.
- An animation that forgets to ask is a defect that a test can see: an
  app run only when asked leaves the animation part way through.
- A request is one message a frame for each animating system, written
  only while something moves. A settled screen writes none, and does no
  more work than before.
- A game that writes a kit widget's state after the phase that picks it
  up (a `FadeOut` inserted in `PostUpdate`, a `Pager` turned in `Last`)
  starts the animation in the next frame. Nothing asks for that frame,
  because the kit hasn't seen the change yet. Such writes belong before
  the phases, as *Order the kits' systems by phases* already has it.
- `RequestRedraw` wakes every window, and Bevy reads it in any update
  mode, unfocused ones included. An animation that runs while the app is
  in the background runs at full rate until it ends. Every kit animation
  ends: fades, flings and eases all have finite lengths, and the longest
  is the fastest fling, about 3.3 seconds.
