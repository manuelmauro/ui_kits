---
type: Architecture Decision Record
title: Fling as each platform flings
description: 'Scrolls fling and drags measure their release as the platform the game is built for does: a ScrollFeel resource, Android''s (VelocityTracker LSQ2 and OverScroller''s spline) or Apple''s (UIScrollView''s normal deceleration and Flutter''s approximation of UIKit''s release velocity), chosen by target_os and overridable by a game; one release estimator for scrolls, page swipes and carousels.'
tags: [behaviour, scrolling, input, platform]
generated:
  by: arkouda/0.8.0
  at: 2026-12-20T16:50:04Z
status: draft
lifecycle: proposed
deciders: [manuelmauro]
---

# Fling as each platform flings

## Status

Proposed

## Context

A `Scroll` let go while moving flings on. Until now it did so one way
everywhere: the release speed was the plain mean of the last 100 ms of
moves (none if the finger had been still 70 ms), and the fling slowed
exponentially, by a factor of e every 0.5 s, `UIScrollView`'s normal rate
rounded, until it was slower than 10 dp/s. A `PageSwipe` measured its own
release speed another way (each frame's speed eased in by 0.6, forgotten
after 100 ms still), and a `Carousel` a third (the pan's speed eased in by
0.5), to seed its spring.

On an Android phone that feels wrong. Android's lists don't glide: a
gentle fling goes a little and a hard one goes far, quickly, and stops on
a spline, where the exponential tail creeps for seconds. And a flick that
speeds up as it lifts reads slow under a plain mean, where Android fits a
curve and reads the speed at the lift.

The sources, read for this decision:

- AOSP frameworks/base `core/java/android/widget/OverScroller.java`,
  `SplineOverScroller`: `DECELERATION_RATE = (float) (Math.log(0.78) /
  Math.log(0.9))`, `INFLEXION = 0.35f`, the `SPLINE_POSITION` table its
  static initializer builds by bisection, `getSplineDeceleration`,
  `getSplineFlingDistance`, `getSplineFlingDuration` (whole ms), `fling`
  (a clamped fling keeps the spline's curve and stops at the bound),
  `update` (position read from the table by linear interpolation), and
  `mPhysicalCoeff = SensorManager.GRAVITY_EARTH * 39.37f * ppi * 0.84f`
  with `ppi = density * 160f`. `OverScroller.fling`'s flywheel adds a
  fling in progress to the next, but `ScrollView.onTouchEvent` aborts the
  fling on `ACTION_DOWN`, so a list never reaches it.
- AOSP `core/java/android/view/ViewConfiguration.java`: `SCROLL_FRICTION =
  0.015f` (`getScrollFriction`), `MINIMUM_FLING_VELOCITY = 50`,
  `MAXIMUM_FLING_VELOCITY = 8000`, `TOUCH_SLOP = 8`, and
  `core/res/res/values/config.xml` (`config_viewMinFlingVelocity` 50dp,
  `config_viewMaxFlingVelocity` 8000dp, `config_viewConfigurationTouchSlop`
  8dp). `ScrollView.onTouchEvent` flings on `ACTION_UP` only when
  `Math.abs(initialVelocity) > mMinimumVelocity`, after
  `computeCurrentVelocity(1000, mMaximumVelocity)`.
- AOSP frameworks/native `libs/input/VelocityTracker.cpp` and
  `include/input/VelocityTracker.h`: `DEFAULT_STRATEGY_BY_AXIS` gives X and
  Y `LSQ2` (the scroll axis, a mouse wheel's, gets `IMPULSE`);
  `LeastSquaresVelocityTrackerStrategy` with `HORIZON = 100 ms`,
  `HISTORY_SIZE = 20`, unweighted, degree lowered to the samples less one,
  solved by `solveUnweightedLeastSquaresDeg2`;
  `ASSUME_POINTER_STOPPED_TIME = 40 ms`, which clears the samples when a
  move comes after a longer gap, and gives no velocity when the pointer
  lifts after one. `ACTION_DOWN` adds the down position as a sample.
- Apple's documentation of `UIScrollView.decelerationRate` and
  `DecelerationRate.normal` ("the default deceleration rate"), which
  names the rate but gives no value; `UIPanGestureRecognizer.velocity(in:)`
  ("points per second"), which says nothing of how it is measured; and
  WWDC 2018 session 803, *Designing Fluid Interfaces*, which projects a
  release with `UIScrollView.DecelerationRate` (its code is not in the
  transcript).
- Flutter `packages/flutter/lib/src`: `widgets/scroll_simulation.dart`
  (`BouncingScrollSimulation`: "UIScrollView.decelerationRate (.normal =
  0.998)", 0.998^1000 ≈ 0.135 a second, in a `FrictionSimulation`);
  `gestures/velocity_tracker.dart` (`IOSScrollViewFlingVelocityTracker`,
  "a close approximation of iOS scroll view's velocity estimation
  strategy": 0.6, 0.35 and 0.05 of the last three moves' speeds, the
  oldest weighing most, none after 40 ms still;
  `MacOSScrollViewFlingVelocityTracker`, other weights; and the default
  tracker, Android's LSQ2 with a minimum of 3 samples);
  `widgets/scroll_physics.dart` (`BouncingScrollPhysics.minFlingVelocity =
  kMinFlingVelocity * 2.0`, `carriedMomentum`); `gestures/constants.dart`
  (`kMinFlingVelocity = 50`, `kMaxFlingVelocity = 8000`); and
  `widgets/scroll_configuration.dart` (`getScrollPhysics`,
  `velocityTrackerBuilder`: iOS bouncing, macOS bouncing at the `fast`
  rate, Android, Fuchsia, Linux and Windows clamping with the default
  tracker).

## Decision

### A feel per platform, chosen when the game is built

`headless_ui::scroll::ScrollFeel` (re-exported by each kit's `scroll`) is
a resource with two variants. Both `ScrollPlugin` and the headless
widgets' plugin put in `ScrollFeel::NATIVE`: `Apple` when `target_os` is
iOS, macOS, tvOS, visionOS or watchOS, and `Android` everywhere else. A
game inserts another to override it, and tests insert one to pin it, so
both are tested on any host.

A fling holds its curve, chosen at the lift, and how long it has flung
(`fling::Fling`). Its position is a function of that time, and each frame
moves the scroll by the difference, so it goes the same way at any frame
rate (`NextFrame::step` still caps the frame that sets it off), and a
game's write to the scroll position mid-fling isn't undone. It asks for
the next frame exactly while it is on its way, stops at an end, and lights
that edge with the curve's speed there (`Overscroll::absorb`). The wheel
and a touch still stop it.

**Android** (`ScrollFeel::Android`) implements `SplineOverScroller` in dp
(ppi 160, so the coefficient is 51890.2 dp/s²): distance
`0.015 * coeff * exp(DR / (DR - 1) * l)` and duration `(int) (1000 *
exp(l / (DR - 1)))` ms, `l = ln(0.35 * v / (0.015 * coeff))`, along the
`SPLINE_POSITION` table built as Java builds it, in `float`. From 1000,
2000, 5000 and 8000 dp/s it goes 194.31, 647.40, 3177.62 and 7186.36 dp in
555, 924, 1815 and 2566 ms. The release velocity is LSQ2 over the moves
of the last 100 ms since the last 40 ms stop, the press included, read at
the latest move; it flings faster than 50 dp/s, no faster than 8000.

**Apple** (`ScrollFeel::Apple`) keeps the exponential glide at
`DecelerationRate.normal`, now at its exact rate, 0.998 a millisecond
(`-1000 ln 0.998`, 2.002 a second, not 2), stopping below 10 dp/s: a
release at v goes (v - 10) / 2.002 dp. UIKit doesn't publish how it
measures a release, so the plain mean is replaced by the best public
approximation of it, Flutter's `IOSScrollViewFlingVelocityTracker`; it
flings faster than Flutter's iOS minimum, 100 dp/s, no faster than 8000.
The 10 dp/s stop is the kit's: UIKit publishes none, and what is left
then (5 dp, a 200th of a dp a frame) shows as no motion.

### Everything else picks Android's

Desktops and the web get Android's feel. Their wheels and trackpads
scroll the kits as before (the OS decelerates a trackpad's momentum
itself), so a fling there is a mouse or pen dragging a mobile-first
screen, with no platform list to match. Android's is the feel Flutter
gives Linux, Windows and Fuchsia too, and the web can't tell at build
time which phone it will run on. macOS goes with Apple's other platforms,
at the iOS settings: a Mac developer sees what an iPhone shows. Flutter
gives macOS its own tracker weights and the `fast` rate; the kits don't
model AppKit's drag (it has none: `NSScrollView` flings come as momentum
scroll events), so they don't follow it there.

### One release estimator

`fling::VelocityTracker` keeps the followed finger's last 20 moves, each
stamped with the frame's time (Bevy's input carries no event time), moves
in one frame counting as one. A press on an area no finger drags is
noted, unseen by change detection, and becomes the first sample if the
drag goes on to follow that finger, as both platforms track from the
down. A finger handed the drag starts afresh, as `ScrollView` clears its
tracker in `onSecondaryPointerUp`.

`ScrollDrag`, `PageSwipe` and, through the swipe, `Carousel` use it with
the feel: the scroll for its fling, the swipe for its flick and for
`PageSwipe::velocity`, and the carousel's spring starts at the finger's
release speed as the swipe measured it (the pan goes one to one with the
finger; past an end it still springs back from rest). Their own
estimators are gone. Page swipes keep their thresholds, `SWIPE_DISTANCE`
48 dp and `FLICK_VELOCITY` 400 dp/s, and `DRAG_SLOP` stays 8 dp, Android's
`TOUCH_SLOP`.

### Not implemented, and out of scope

- Not yet: iOS carrying a fling's momentum into the next flick the same
  way (Flutter's `BouncingScrollPhysics.carriedMomentum`), issue #74.
- Out of scope: `OverScroller`'s flywheel, which `ScrollView` never
  reaches (it aborts the fling on the down); Android's truncation of a
  fling's distance and velocity to whole device pixels, which a layout in
  dp doesn't have (the duration's whole milliseconds are kept); Flutter's
  `minFlingDistance`, a rule of Flutter's gesture recognizers on every
  platform, not UIKit's; the bounce past an end on either platform, which
  the kits draw as their edge glow; picking the feel at run time on the
  web from the browser's platform (a game can insert it).

## Consequences

- An Android build flings as Android's lists do: a 1200 dp/s release goes
  266.7 dp in 0.63 s, where it went 595 dp in 2.4 s, and an 8000 dp/s one
  7186 dp in 2.6 s, not 3995 in 3.3 s. A fling lasts at most 3.34 s
  (Apple's, from 8000 dp/s) plus the glow if it strikes an edge.
- Both platforms take a finger still for 40 ms as stopped, where the kit
  waited 70. Moves are stamped by frame, so below 25 frames a second a
  lift in the frame after the last move reads as a stop and doesn't fling,
  and a game capped near 30 fps whose frames run long loses some flings.
- Flutter's iOS weighting reads a release from its last three moves, and
  the kit sees one move a frame where an iPhone delivers 60 to 120 a
  second, so a quick flick of two or three frames reads slower on Apple's
  feel than on Android's (a press and one move: a twentieth of its speed).
- A test that depends on the curve or the estimate inserts the feel it
  means; the kits' test apps insert `ScrollFeel::Android`, so traces and
  counts read the same on every host, and the pacing tests run both.
- `PageSwipe::velocity` is the platform's estimate as of the frame, so
  it reads differently from before (a reversal reads past the finger's
  speed under LSQ2, as on Android).
