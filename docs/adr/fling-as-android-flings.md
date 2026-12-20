---
type: Architecture Decision Record
title: Fling as Android flings
description: 'A game gets one fling on every platform, Android''s: the release velocity from VelocityTracker''s LSQ2 fit, clamped to 8000 dp/s an axis, and the fling along OverScroller''s spline, whose crisp stop replaces the exponential glide that crept; one release estimator for scrolls, page swipes and carousels, with a stop that takes a whole idle frame as well as 40 ms.'
tags: [behaviour, scrolling, input, platform]
generated:
  by: arkouda/0.8.0
  at: 2026-12-20T18:44:19Z
status: draft
lifecycle: proposed
deciders: [manuelmauro]
---

# Fling as Android flings

## Status

Proposed

## Context

A `Scroll` let go while moving flings on. Until now the release speed
was the plain mean of the last 100 ms of moves (none if the finger had
been still 70 ms), and the fling slowed exponentially, by a factor of e
every 0.5 s, until it was slower than 10 dp/s. A `PageSwipe` measured its
own release speed another way (each frame's speed eased in by 0.6,
forgotten after 100 ms still), and a `Carousel` a third (the pan's speed
eased in by 0.5), to seed its spring.

That fling felt slow. Its tail crept: from 1200 dp/s it went 595 dp in
2.4 s, the last second of it barely moving, where a phone's list has
long stopped. And a flick that speeds up as it lifts read slow under a
plain mean, which averages in the slower start.

The sources, read for this decision:

- AOSP frameworks/base `core/java/android/widget/OverScroller.java`,
  `SplineOverScroller`: `DECELERATION_RATE = (float) (Math.log(0.78) /
  Math.log(0.9))`, `INFLEXION = 0.35f`, the `SPLINE_POSITION` table its
  static initializer builds by bisection, `getSplineDeceleration`,
  `getSplineFlingDistance`, `getSplineFlingDuration` (whole ms), `fling`,
  `update` (position read from the table by linear interpolation, speed
  the segment's slope), and
  `mPhysicalCoeff = SensorManager.GRAVITY_EARTH * 39.37f * ppi * 0.84f`
  with `ppi = density * 160f`.
  `OverScroller.fling`'s flywheel adds a fling in progress to the next,
  but `ScrollView.onTouchEvent` aborts the fling on `ACTION_DOWN`, so a
  list never reaches it.
- AOSP `core/java/android/view/ViewConfiguration.java`: `SCROLL_FRICTION =
  0.015f` (`getScrollFriction`), `MINIMUM_FLING_VELOCITY = 50`,
  `MAXIMUM_FLING_VELOCITY = 8000`, `TOUCH_SLOP = 8`, and
  `core/res/res/values/config.xml` (`config_viewMinFlingVelocity` 50dp,
  `config_viewMaxFlingVelocity` 8000dp, `config_viewConfigurationTouchSlop`
  8dp). `ScrollView.onTouchEvent` flings on `ACTION_UP` only when
  `Math.abs(initialVelocity) > mMinimumVelocity`, after
  `computeCurrentVelocity(1000, mMaximumVelocity)`, which clamps each axis
  on its own (`core/java/android/view/VelocityTracker.java`).
- AOSP frameworks/native `libs/input/VelocityTracker.cpp` and
  `include/input/VelocityTracker.h`: `DEFAULT_STRATEGY_BY_AXIS` gives X and
  Y `LSQ2` (the scroll axis, a mouse wheel's, gets `IMPULSE`);
  `LeastSquaresVelocityTrackerStrategy` with `HORIZON = 100 ms`,
  `HISTORY_SIZE = 20`, unweighted, degree lowered to the samples less one,
  solved by `solveUnweightedLeastSquaresDeg2`;
  `ASSUME_POINTER_STOPPED_TIME = 40 ms`, which clears the samples when a
  move comes after a longer gap (`>`), and gives no velocity when the
  pointer lifts after one. `ACTION_DOWN` adds the down position as a
  sample.
- androidx `viewpager/widget/ViewPager.java`: on `ACTION_CANCEL` while
  dragged it settles with `scrollToItem(mCurItem, true, 0, false)`, a
  velocity of 0.
- For the design considered and rejected below: Apple's documentation of
  `UIScrollView.DecelerationRate.normal` (named, no value) and
  `UIPanGestureRecognizer.velocity(in:)` (no method given); Flutter's
  `BouncingScrollSimulation` ("UIScrollView.decelerationRate (.normal =
  0.998)") and `IOSScrollViewFlingVelocityTracker` ("a close
  approximation of iOS scroll view's velocity estimation strategy").

## Decision

### One fling on every platform: Android's

A game gets one fling, the same on every platform it is built for:
Android's. Its spline stops crisply where the old exponential crept, and
the creep is what read as slow. One curve and one estimator are one
thing to test, to trace, and to tune a game's screens against; a game
that ships on phones of both kinds plays the same on both.

A fling holds its distance, its duration and how long it has flung
(`fling::Fling`). It implements `SplineOverScroller` in dp (ppi 160, so
the coefficient is 51890.2 dp/s²): distance
`0.015 * coeff * exp(DR / (DR - 1) * l)` and duration
`(int) (1000 * exp(l / (DR - 1)))` ms, where
`l = ln(0.35 * v / (0.015 * coeff))`, along the `SPLINE_POSITION` table
built as Java builds it, in `float`. From 1000, 2000, 5000 and 8000 dp/s it goes
194.31, 647.40, 3177.62 and 7186.36 dp in 555, 924, 1815 and 2566 ms.
Its position is a function of the time flung, and each frame moves the
scroll by the difference, so it goes the same way at any frame rate
(`NextFrame::step` still caps the frame that sets it off), and a game's
write to the scroll position mid-fling isn't undone. It asks for the
next frame exactly while it is on its way. A release flings only faster
than 50 dp/s. The wheel and a touch stop it.

A fling that runs into an end stops there and lights that edge
(`Overscroll::absorb`) with its speed where it reaches the end: the
spline only goes on, so the hundredth of its duration in which it gets
there is found in the table, and its speed is that segment's, as
`update` reads it. The speed at the end of the frame, after the hit,
would be lower, or none for a slow fling in a long frame.

### One release estimator

`fling::VelocityTracker` keeps the followed finger's moves, at most 20,
each stamped with the frame's time and the time of the frame before it,
by the real clock (Bevy's input carries no event time), moves in one
frame counting as one.
Each move refits LSQ2 over the moves of the last 100 ms, read at the
latest, and clamps it to 8000 dp/s along each axis, as
`computeCurrentVelocity` does. A press on an area no finger drags is
noted, unseen by change detection (`grip::note_press`), and becomes the
first sample if the drag goes on to follow that finger, as Android
tracks from the down. A finger handed the drag starts afresh, as
`ScrollView` clears its tracker in `onSecondaryPointerUp`.

`ScrollDrag`, `PageSwipe` and, through the swipe, `Carousel` use it: the
scroll for its fling, the swipe for its flick and for
`PageSwipe::velocity` (the tracker's estimate, the one source of it),
and the carousel's spring starts at the finger's release speed as the
swipe measured it (the pan goes one to one with the finger; past an end
it springs back from rest). A cancelled or lost carousel swipe springs
back to its page from rest too, as `ViewPager` does on `ACTION_CANCEL`.
Their own estimators are gone. Page swipes keep their thresholds,
`SWIPE_DISTANCE` 48 dp and `FLICK_VELOCITY` 400 dp/s, and `DRAG_SLOP`
stays 8 dp, Android's `TOUCH_SLOP`.

### A stop takes 40 ms and a whole idle frame

Android takes a finger that hasn't moved for longer than 40 ms as
stopped: a move after such a gap forgets the moves before, and a lift
after one doesn't fling. Its moves carry the time the screen sensed
them. Here a frame reads the moves since the frame before, all at its
own time, so at 25 frames a second or fewer, or across one dropped vsync
at 30, a finger moving every frame would read as stopped by the time
alone, and a steady drag would never fling.

So a gap is a stop only if it is longer than 40 ms *and* at least one
whole frame ran between, with the finger down, that read no move of it
(the frame before the later one came after the earlier: `Time<Real>`
advances by each frame's delta, so the frame right after a move has the
move's time, exactly, as the time of the frame before it). The same
rule holds for the
lift. At exactly 40 ms the finger is still moving, as Android compares
`>`.

An idle app runs no frame for a finger at rest, so a lift a second
after the last move would come in the very next frame, with no whole
frame between, and fling. So while a finger an area follows hasn't yet
read as stopped, the grip asks for the next frame
(`grip::ask_until_fingers_stop`): at 60 frames a second, the three
after its last move, up to the one that reads the stop. They move
nothing; they are what lets the lift, whenever it comes, find the
finger stopped. A system of its own asks for them, so a fling's first
step is still capped as the frame that sets it off.

The times tell a whole frame between, not Bevy's `FrameCount`: it
counts only in an app with `FrameCountPlugin`, and without it no gap
would read as a stop, and a resting finger would ask for frames until it
lifts.

### Considered and rejected: a fling per platform

The first design gave each platform its own fling: a `ScrollFeel`
resource, Android's on Android and everywhere but Apple's platforms, and
on those `UIScrollView`'s exponential glide at `DecelerationRate.normal`
with Flutter's approximation of UIKit's release velocity, chosen by
`target_os` and overridable by a game.

Rejected. The glide it kept for Apple's platforms is the creeping tail
that read as slow, here at 0.998 a millisecond, near the old rate. UIKit
publishes neither its rate's value nor how it measures a release, so the
Apple fling was Flutter's reconstruction of a platform the kits can't read
the source of, and its three-move weighting read a quick flick of two or
three frames at a fraction of its speed, since a frame here holds one
move where an iPhone senses many. It doubled what every trace and test
pinned (the test apps had to insert one, so a host's default didn't
leak into them), and made a macOS developer see an iPhone's fling and a
Linux one Android's for the same game. The kits' looks are their own on
every platform; their motion now is too.

### Out of scope

`OverScroller`'s flywheel, which `ScrollView` never reaches (it aborts
the fling on the down); Android's truncation of a fling's distance and
velocity to whole device pixels, which a layout in dp doesn't have (the
duration's whole milliseconds are kept); the bounce past an end, which
the kits draw as their edge glow.

## Consequences

- Every build flings as Android's lists do: a 1200 dp/s release goes
  266.7 dp in 0.63 s, where it went 595 dp in 2.4 s, and an 8000 dp/s one
  7186 dp in 2.6 s, not 3995 in 3.3 s. A fling lasts at most 2.57 s plus
  the glow if it strikes an edge.
- An iPhone build doesn't glide as `UIScrollView` does. That is the
  decision, not a gap to fill later; a game that wants Apple's glide
  would need the kits to take that decision again.
- A finger still for more than 40 ms through a whole frame doesn't
  fling, where the kit waited 70 ms. A drag at 20 frames a second, or
  across a dropped frame, still flings. An idle app runs up to three
  frames (at 60 Hz) after a finger's last move that draw nothing, to
  tell that it stopped.
- An edge struck by a fling glows by the speed it struck at, however
  long the frame.
- `PageSwipe::velocity` is Android's estimate as of the frame, so it
  reads differently from before (a reversal reads past the finger's
  speed under LSQ2, as on Android), and no faster than 8000 dp/s.
