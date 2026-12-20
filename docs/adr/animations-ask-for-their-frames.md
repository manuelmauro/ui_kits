---
type: Architecture Decision Record
title: Animations ask for the frames they move in
description: Every kit animation that moves on its own writes Bevy's RequestRedraw, through headless_ui's schedule::NextFrame, in each frame after which it is still on its way and in no other, and moves by the real clock, at most a 60 Hz frame in the frame that sets it off; a game's pacing needs no guess at what the kit is doing, a settled screen asks for nothing, and a game that caps its frame rate enforces the cap itself by clearing the requests after reading them.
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
input, when its wait is over, and when a frame wrote `RequestRedraw`
(bevy_winit 0.20.1, `WinitAppRunnerState::redraw_requested`, `state.rs`
649-657 and 751-781). It runs that frame at once, whatever the wait and in
every update mode, unfocused ones included. `WinitSettings::desktop_app()`
waits five seconds, `mobile()` a 60th. A game may also choose its own rate
from what the screen does (nback draws at 30 fps when idle and at the
display's rate when busy, and at 30 fps everywhere in its low-power mode).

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
game were the same.

Whoever animates is the one who knows that it is animating, and it is
responsible for keeping frames coming while it does. Bevy already has the
signal for this. `RequestRedraw` is what a reactive app waits for, and
any system can read it.

## Decision

### Asking

Every kit system that moves something on its own asks for the next
frame through `headless_ui::schedule::NextFrame`, which writes Bevy's
`RequestRedraw`. It asks in each frame after which what it moves is still
on its way, and in no other:

- **Asked for:** a fade of finite seconds not over; a fling still
  flinging; a glow let go of and not yet out; a carousel's pan, under no
  finger, not yet settled on its page; a skin not yet at its target look.
- **Not asked for** in the frame that draws the end of a motion (the
  fade over, the fling stopped, the glow out, the pan on its page, the
  look reached). That frame is the last one the motion needs.
- **Not asked for** while a finger holds what moves (a glow pulled, a
  pan dragged). The finger moves it, and the finger's input wakes the
  app. Asking would keep a phone at its full rate for as long as a finger
  rests on the screen. A finger that rests on something it doesn't hold
  (a list whose glow a fling lit) changes nothing: the glow asks.
- **Not asked for** by a motion that can't end: a fade of endless seconds
  (`FadeOut`'s documented way to make a node inert without fading it) or
  a skin easing at a rate of 0. It never gets anywhere, so it is on no way,
  and it writes nothing either.

The system that moves an animation asks after moving it for the frame,
once in every run for all it moves, in the phase it moves it in (see
*Order the kits' systems by phases*), and no later than
`UiPhase::FinalPaint`. A request is therefore there for anything that
reads it after `FinalPaint`, such as a game's pacing. A `FadeOut` put on
after the frame's fades ticked (by a game's system in `PostUpdate` or
`Last`) asks for the next frame from its insertion, so it starts in the
next frame. A `Pager` turned after `UiPhase::Parts` still waits for the
next frame that comes for another reason: a game turns it before the
phases, as *Order the kits' systems by phases* has it.

`PhasesPlugin`, which every public plugin of headless_ui adds, registers
`RequestRedraw` once, so the kits need no `WindowPlugin` to run and no
animating plugin can forget to.

### The clock

`NextFrame` is also the clock an animation moves by (`NextFrame::step`):

- **The real clock**, `Time<Real>`. The kits' UI is not the game: a game
  pauses its own clock, `Time<Virtual>`, under a pause menu, or slows it,
  and the menu's presses, fades, scrolls and carousels still move. The
  pager times a finger's swipe by the real clock too, as the scroll does.
- **At most a 60 Hz frame (`FIRST_STEP`) in a frame the system didn't ask
  for.** Nothing it moves was on its way before such a frame, so what
  moves was set off in it (a finger lifted, a page turned), and the time
  since the frame before may be all the time the app slept, under a
  still finger or between inputs. That time is not the motion's: taken
  whole, a press held a second would snap back in one frame. A frame the
  system asked for steps by the whole time since the frame before, even
  when it comes late, as it does for a game that caps its rate.

### Keeping requests

Bevy keeps a message for the frame it is written in and the next, but
under `TimePlugin` it moves messages on only in a frame after a fixed
step, and a paused game clock takes none. bevy_winit reads every request
still kept after each frame, so the last request would wake the app for
as long as a pause lasted. `PhasesPlugin` moves `RequestRedraw` on itself,
in `First` before Bevy's message update, in each frame Bevy doesn't. So
Bevy's runner runs exactly one frame past the last frame asked for,
whatever the game's clock does. That frame draws nothing, and it is
where a pointer resting on the screen catches up with content a motion
moved under it in its last frame (picking hit-tests the frame before's
layout): a hover is relied on to follow there, on desktop.

### What a game does

- A game whose pacing is only `WinitSettings` in `Reactive` mode does
  nothing more. Every kit animation is drawn to its end at the rate the
  display allows, and a settled screen lets the app sleep.
- A game whose pacing picks a frame rate reads `RequestRedraw` after
  `UiPhase::FinalPaint`: a frame that wrote one has something moving. It
  doesn't look at the kit's state, and needs no grace period after input
  for the kit's animations.
- **A game that caps its rate enforces the cap itself.** A request runs
  the next frame at once in every update mode, so while a kit animation
  moves, a reactive wait of a 30th of a second no longer holds the game
  to 30 fps. A game whose policy caps the rate (low power, a hot device,
  the background) reads the frame's requests after `UiPhase::FinalPaint`,
  then clears them (`Messages::<RequestRedraw>::clear`), and keeps a
  reactive wait as long as one capped frame while they come. Its wait
  then sets the rate, and the kit's animations, which step by the real
  clock, still play to their end at the capped rate. The kit offers no
  switch for this: a cap is the app's policy over every source of
  requests (Bevy's plugins, other crates, the game's own code), which
  only a clear at the end of the frame covers, and a kit switch would
  split the one signal a game's pacing reads into two.
- A game's own animations ask the same way, through the kit's
  re-export (`neon_ui::schedule::NextFrame`), and get its clock with it.

### Tests

The rule is tested on whole screens, in each kit
(`screens/tests/pacing.rs`), with `ui_testkit`'s idle-app harness
(`frames_stop`, `left_alone`): an app run as the strictest reactive app
with nothing else to wake it runs, the frame of the last input and then
each frame the frame before asked for, counting only the requests a frame
writes itself. For each animation the frames stop, the last one draws the
end of the motion, and the next frame writes nothing. That model is
stricter than Bevy's runner, which also runs the frame after: an
animation that ends under it ends there too. A settled screen asks for no
frame, and nor does a finger held still on a pulled scroll or a dragged
carousel. `a_frame_after` models a frame after a sleep. And every kit
system that reads a clock must write `RequestRedraw`, unless it only
times input, so a motion a later slice adds can't move by the clock and
ask for nothing.

## Consequences

- A game's pacing goes by one signal, the one Bevy's own runner goes by,
  and no longer guesses at kit state. nback's guess, `ScrollDrag::flinging`,
  goes, and so does its second of grace after input for the kit's sake.
- An animation that forgets to ask is a defect that a test can see, and a
  system that moves by a clock without asking fails a test that already
  exists.
- A request is one message a frame for each animating system, written
  only while something moves. A settled screen writes none, and does no
  more work than before. The systems that ask share write access to the
  requests, so the executor runs them one after another: the
  `springing/neon` benchmark times a frame that asks.
- Kit animations ignore a paused or slowed game clock. A game that wants
  a widget frozen with its game takes it off the screen or fades it.
- Every kit animation that can end ends, by the real clock: a fling lasts
  at most about 3.3 s, plus 0.35 s of glow if it strikes an edge; a
  fade lasts as long as the game asks. One that runs while the app is in
  the background runs at the display's rate until it ends, unless the
  game caps its unfocused rate as above.
- A `Pager` turned after the phases starts its spring in the next frame
  that comes for another reason.
- A `FadeOut` put on after a game's pacing ran in the frame asks too late
  for that pacing to read or clear: the next frame comes at once, once.
  A game that fades from `Last` orders that system before its pacing.
