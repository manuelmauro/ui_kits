//! How a drag lets go and how a fling slows, as Android does it, on every
//! platform: what a [`Scroll`](crate::scroll::Scroll) flings with, and
//! what a [`PageSwipe`](crate::headless::PageSwipe) measures its flicks
//! with (the decision record `fling-as-android-flings` says why).
//!
//! Two parts:
//!
//! - **The release velocity**: how fast the finger was going as it
//!   lifted, from the moves it made ([`VelocityTracker`]), by Android's
//!   default for a pointer's X and Y, a quadratic least-squares fit (LSQ2)
//!   of the last 100 ms of moves (frameworks/native
//!   `libs/input/VelocityTracker.cpp`, `DEFAULT_STRATEGY_BY_AXIS`,
//!   `LeastSquaresVelocityTrackerStrategy`).
//! - **The fling**: how far a scroll goes on from there, and how it slows
//!   ([`Fling`]), along `android.widget.OverScroller`'s spline
//!   (`SplineOverScroller`): it goes `getSplineFlingDistance`, in
//!   `getSplineFlingDuration`, ending at rest. Its position is a function
//!   of the time since the lift, so it goes as far, along the same curve,
//!   at any frame rate.
//!
//! Moves are stamped with the frame that reads them, its time and the
//! time of the frame before ([`Stamp`]): Bevy's input carries no event
//! time. Android takes a finger that hasn't moved for 40 ms as stopped;
//! here a finger has also to have been down through a whole frame that
//! read no move of it, so that a frame of 40 ms or longer (25 frames a
//! second or fewer, or a dropped vsync) doesn't read a finger moving each
//! frame as stopped.

use std::collections::VecDeque;

use bevy::{ecs::system::SystemParam, prelude::*};

use crate::grip::Finger;

/// The longest a finger may go without moving and still be moving, in
/// seconds: Android's `ASSUME_POINTER_STOPPED_TIME` (40 ms,
/// `libs/input/VelocityTracker.cpp`), longer than which (`>`) it has
/// stopped.
const STOPPED: f64 = 0.04;

/// How many moves are kept: Android's
/// `AccumulatingVelocityTrackerStrategy::HISTORY_SIZE`
/// (`include/input/VelocityTracker.h`).
const HISTORY: usize = 20;

/// How old a move may be, behind the latest, and count for the fit, in
/// seconds: `LeastSquaresVelocityTrackerStrategy::HORIZON`
/// (`include/input/VelocityTracker.h`).
const HORIZON: f64 = 0.1;

/// The fastest release, in dp a second, along each axis: Android's
/// `MAXIMUM_FLING_VELOCITY` (`android.view.ViewConfiguration`,
/// `config_viewMaxFlingVelocity`), to which `ScrollView` clamps what its
/// tracker computes (`VelocityTracker.computeCurrentVelocity(1000,
/// mMaximumVelocity)`, each axis on its own).
const MAX_FLING: f32 = 8000.0;

/// `android.view.ViewConfiguration`'s `MINIMUM_FLING_VELOCITY`
/// (`config_viewMinFlingVelocity`), in dp a second: `ScrollView` flings
/// only a release faster than this.
const MIN_FLING: f32 = 50.0;

/// When a frame read a move or a lift: its time, and the time of the
/// frame before it, in seconds of the real clock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Stamp {
    time: f64,
    previous: f64,
}

impl Stamp {
    /// The frame at `time` seconds, whose frame before was at `previous`.
    #[cfg(test)]
    pub fn new(time: f64, previous: f64) -> Stamp {
        Stamp { time, previous }
    }

    /// Whether a finger last moved at `self` has stopped by `later`: it
    /// hasn't moved for longer than [`STOPPED`], and was down through at
    /// least one whole frame between that read no move of it.
    ///
    /// Android goes by the time alone, its moves carrying the time the
    /// screen sensed them. A frame reads the moves since the frame before,
    /// all at its own time: at 25 frames a second or fewer, or across a
    /// dropped vsync, a finger moving each frame would read as stopped
    /// by the time alone.
    ///
    /// A whole frame ran between if the frame before `later` came after
    /// `self`: the times are the real clock's, which a frame advances by
    /// its delta, so the frame right after `self` has `self`'s time as its
    /// `previous`, exactly.
    fn stopped_by(self, later: Stamp) -> bool {
        later.time - self.time > STOPPED && later.previous > self.time
    }
}

/// The frame's [`Stamp`], for the systems that track fingers.
#[derive(SystemParam)]
pub(crate) struct Clock<'w> {
    time: Res<'w, Time<Real>>,
}

impl Clock<'_> {
    /// When this frame is.
    pub fn now(&self) -> Stamp {
        let elapsed = self.time.elapsed();
        Stamp {
            time: elapsed.as_secs_f64(),
            previous: elapsed.saturating_sub(self.time.delta()).as_secs_f64(),
        }
    }
}

/// The moves of the finger a drag follows, to tell how fast it was going
/// as it lifts. Positions are where the finger is, in dp, from where it
/// was first seen; only differences count.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct VelocityTracker {
    /// Where the finger is.
    at: Vec2,
    /// The moves since the finger last stopped, oldest first, at most
    /// [`HISTORY`]: when, and where the finger was then.
    samples: VecDeque<(Stamp, Vec2)>,
    /// When each finger still down pressed, while no move is tracked: the
    /// first sample of the finger the drag goes on to follow, as Android
    /// tracks the pointer from its `ACTION_DOWN`
    /// (`VelocityTracker::addMovement`).
    pressed: Vec<(Finger, Stamp)>,
    /// How fast the finger was going at its latest move, in dp a second.
    velocity: Vec2,
}

impl VelocityTracker {
    /// `finger` pressed at `now`, while the drag follows none (so no move
    /// is tracked: the drag's end forgets them): if the drag goes on to
    /// follow it, its first sample is where it pressed, then. Presses of
    /// fingers no longer `down` are forgotten.
    pub fn press(&mut self, finger: Finger, now: Stamp, down: impl Fn(Finger) -> bool) {
        self.pressed.retain(|&(f, _)| f != finger && down(f));
        self.pressed.push((finger, now));
    }

    /// The finger the drag follows moved by `delta` dp at `now`, and is
    /// measured anew. Moves in the same frame count as one; a move after
    /// the finger stopped forgets the moves before
    /// (`VelocityTracker::addMovement`).
    pub fn moved(&mut self, finger: Finger, now: Stamp, delta: Vec2) {
        if self.samples.is_empty()
            && let Some(&(_, pressed)) = self.pressed.iter().find(|&&(f, _)| f == finger)
            && pressed.time < now.time
        {
            self.samples.push_back((pressed, self.at));
        }
        self.pressed.clear();
        if self.stopped(now) {
            self.samples.clear();
        }
        self.at += delta;
        match self.samples.back_mut() {
            Some((at, position)) if at.time == now.time => *position = self.at,
            _ => {
                if self.samples.len() == HISTORY {
                    self.samples.pop_front();
                }
                self.samples.push_back((now, self.at));
            }
        }
        self.velocity = self.least_squares();
    }

    /// How fast the finger was going at its latest move, in dp a second,
    /// whether or not it has stopped since.
    pub fn velocity(&self) -> Vec2 {
        self.velocity
    }

    /// Whether the finger has stopped by `now` (see [`Stamp`]), or never
    /// moved.
    pub fn stopped(&self, now: Stamp) -> bool {
        self.samples
            .back()
            .is_none_or(|&(last, _)| last.stopped_by(now))
    }

    /// How fast the finger was going as it lifted at `now`, in dp a
    /// second: none if it had stopped.
    pub fn release(&self, now: Stamp) -> Vec2 {
        if self.stopped(now) {
            Vec2::ZERO
        } else {
            self.velocity
        }
    }

    /// Forgets the finger's speed if it has stopped by `now`: let go now,
    /// it wouldn't fling.
    pub fn hold_still(&mut self, now: Stamp) {
        if self.stopped(now) {
            self.velocity = Vec2::ZERO;
        }
    }

    /// Forgets every move: the drag ended, or another finger carries it
    /// on, measured afresh (Android's `ScrollView` clears its tracker as
    /// the finger it follows lifts, `onSecondaryPointerUp`).
    pub fn clear(&mut self) {
        *self = VelocityTracker::default();
    }

    /// Android's LSQ2: a quadratic least-squares fit of the position over
    /// time, of the moves no more than [`HORIZON`] behind the latest,
    /// whose slope at the latest is the velocity
    /// (`LeastSquaresVelocityTrackerStrategy::getVelocity` and
    /// `solveUnweightedLeastSquaresDeg2`), no faster than [`MAX_FLING`]
    /// along either axis. Two moves fit a line; one tells nothing. An axis
    /// the fit can't solve has no velocity.
    fn least_squares(&self) -> Vec2 {
        let Some(&(newest, _)) = self.samples.back() else {
            return Vec2::ZERO;
        };
        let used = self
            .samples
            .iter()
            .rev()
            .take_while(|(at, _)| newest.time - at.time <= HORIZON)
            .count();
        let window = || {
            self.samples
                .range(self.samples.len() - used..)
                .map(|&(at, p)| (at.time - newest.time, p))
        };
        let velocity = match used {
            0 | 1 => Vec2::ZERO,
            2 => {
                let mut ends = window();
                let ((t0, p0), (t1, p1)) = (ends.next().unwrap(), ends.next().unwrap());
                (p1 - p0) / (t1 - t0) as f32
            }
            _ => Vec2::new(
                quadratic_slope(window().map(|(t, p)| (t, p.x as f64))),
                quadratic_slope(window().map(|(t, p)| (t, p.y as f64))),
            ),
        };
        velocity.clamp(Vec2::splat(-MAX_FLING), Vec2::splat(MAX_FLING))
    }
}

/// The slope, at time 0, of the parabola that fits `points` (time in
/// seconds, at or before 0; position) best by least squares: Android's
/// `solveUnweightedLeastSquaresDeg2`. Zero when the fit can't be solved
/// (its denominator is 0).
fn quadratic_slope(points: impl Iterator<Item = (f64, f64)>) -> f32 {
    let (mut n, mut sx, mut sxy, mut sy, mut sx2, mut sx3, mut sx2y, mut sx4) =
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for (x, y) in points {
        n += 1.0;
        sx += x;
        sx2 += x * x;
        sx3 += x * x * x;
        sx4 += x * x * x * x;
        sy += y;
        sxy += x * y;
        sx2y += x * x * y;
    }
    let sxx = sx2 - sx * sx / n;
    let sxy_ = sxy - sx * sy / n;
    let sxx2 = sx3 - sx * sx2 / n;
    let sx2y_ = sx2y - sx2 * sy / n;
    let sx2x2 = sx4 - sx2 * sx2 / n;
    let denominator = sxx * sx2x2 - sxx2 * sxx2;
    if denominator == 0.0 {
        return 0.0;
    }
    ((sxy_ * sx2x2 - sx2y_ * sxx2) / denominator) as f32
}

/// The fling a release at `velocity` dp a second sets off, along one
/// axis: none if it is no faster than [`MIN_FLING`]
/// (`ScrollView.onTouchEvent`, `ACTION_UP`).
pub(crate) fn fling(velocity: f32) -> Option<Fling> {
    if velocity.abs() <= MIN_FLING {
        return None;
    }
    let (distance, duration) = spline_fling(velocity);
    Some(Fling {
        distance,
        duration,
        elapsed: 0.0,
    })
}

/// A fling under way: `distance` dp (signed) along `SplineOverScroller`'s
/// spline in `duration` seconds, and how far along it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fling {
    distance: f32,
    duration: f32,
    /// How long it has flung, in seconds.
    elapsed: f32,
}

/// What a frame of a fling did: [`Fling::advance`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Advance {
    /// How far it moved, in dp.
    pub moved: f32,
    /// Whether it is over: it ends on the frame that draws its end.
    pub done: bool,
}

impl Fling {
    /// How far the fling has gone at `t` seconds, in dp, and how fast it
    /// is going then, in dp a second.
    fn at(&self, t: f32) -> (f32, f32) {
        let (along, speed) = spline_at(t / self.duration);
        (along * self.distance, speed * self.distance / self.duration)
    }

    /// How fast it is going now, in dp a second.
    #[cfg(test)]
    pub fn speed(&self) -> f32 {
        self.at(self.elapsed).1
    }

    /// Flings on by `seconds`.
    pub fn advance(&mut self, seconds: f32) -> Advance {
        let (from, _) = self.at(self.elapsed);
        self.elapsed = (self.elapsed + seconds).min(self.duration);
        let (to, _) = self.at(self.elapsed);
        Advance {
            moved: to - from,
            done: self.elapsed >= self.duration,
        }
    }

    /// How fast it will be going, in dp a second, once it has gone `ahead`
    /// dp on from where it is (signed as its distance): where the spline,
    /// which only goes on, reaches that point. Past its end, none.
    pub fn speed_on_reaching(&self, ahead: f32) -> f32 {
        let (along, _) = self.at(self.elapsed);
        let reached = (along + ahead) / self.distance;
        // The hundredth of the duration the table reaches it in.
        let after = SPLINE_POSITION.partition_point(|&p| p <= reached);
        if after > NB_SAMPLES {
            return 0.0;
        }
        let index = after.max(1) - 1;
        let step = SPLINE_POSITION[index + 1] - SPLINE_POSITION[index];
        step * NB_SAMPLES as f32 * self.distance / self.duration
    }

    /// How far it goes in all, in dp.
    #[cfg(test)]
    fn distance(&self) -> f32 {
        self.at(self.duration).0
    }
}

/// `SplineOverScroller.DECELERATION_RATE`, `(float) (Math.log(0.78) /
/// Math.log(0.9))`.
fn deceleration_rate() -> f64 {
    (0.78f64.ln() / 0.9f64.ln()) as f32 as f64
}

/// `SplineOverScroller.INFLEXION`: the tension lines cross at
/// (`INFLEXION`, 1).
const INFLEXION: f32 = 0.35;
const START_TENSION: f32 = 0.5;
const END_TENSION: f32 = 1.0;
const P1: f32 = START_TENSION * INFLEXION;
const P2: f32 = 1.0 - END_TENSION * (1.0 - INFLEXION);

/// `ViewConfiguration.getScrollFriction()`: `SCROLL_FRICTION`.
const SCROLL_FRICTION: f32 = 0.015;

/// `SplineOverScroller.mPhysicalCoeff`, in dp: `SensorManager.
/// GRAVITY_EARTH * 39.37f * ppi * 0.84f`, the pixels per inch at
/// density 1 (`DisplayMetrics.density * 160.0f`).
const PHYSICAL_COEFF: f32 = 9.80665 * 39.37 * 160.0 * 0.84;

/// How far, in dp (signed), and for how long, in seconds, Android flings
/// at `velocity` dp a second (`SplineOverScroller.fling`,
/// `getSplineFlingDistance`, `getSplineFlingDuration`). The duration is
/// whole milliseconds, as the Java's `int`; the distance is left in
/// fractions of a dp, where Android truncates whole device pixels, which a
/// layout in dp doesn't have.
fn spline_fling(velocity: f32) -> (f32, f32) {
    let rate = deceleration_rate();
    let friction = SCROLL_FRICTION as f64 * PHYSICAL_COEFF as f64;
    // getSplineDeceleration
    let l = (INFLEXION as f64 * velocity.abs() as f64 / friction).ln();
    let distance = friction * (rate / (rate - 1.0) * l).exp();
    let millis = (1000.0 * (l / (rate - 1.0)).exp()).trunc();
    (
        (distance * velocity.signum() as f64) as f32,
        (millis / 1000.0) as f32,
    )
}

/// The number of steps of the spline's table: `NB_SAMPLES`.
const NB_SAMPLES: usize = 100;

/// `SplineOverScroller.SPLINE_POSITION`: how far along the fling is, from
/// 0 to 1, at each hundredth of its duration, built as its static
/// initializer builds it, in `float`.
const SPLINE_POSITION: [f32; NB_SAMPLES + 1] = spline_position();

const fn spline_position() -> [f32; NB_SAMPLES + 1] {
    let mut position = [0.0; NB_SAMPLES + 1];
    let mut x_min = 0.0f32;
    let mut i = 0;
    while i < NB_SAMPLES {
        let alpha = i as f32 / NB_SAMPLES as f32;
        let mut x_max = 1.0f32;
        let (mut x, mut coef);
        loop {
            x = x_min + (x_max - x_min) / 2.0;
            coef = 3.0 * x * (1.0 - x);
            let tx = coef * ((1.0 - x) * P1 + x * P2) + x * x * x;
            // `Math.abs(tx - alpha) < 1E-5`, compared as a double.
            if ((tx - alpha).abs() as f64) < 1e-5 {
                break;
            }
            if tx > alpha {
                x_max = x;
            } else {
                x_min = x;
            }
        }
        position[i] = coef * ((1.0 - x) * START_TENSION + x) + x * x * x;
        i += 1;
    }
    position[NB_SAMPLES] = 1.0;
    position
}

/// How far along a spline fling is at `t` of its duration (from 0 to 1),
/// and how fast, in its distance per its duration: the table's linear
/// interpolation, as `SplineOverScroller.update` reads it. Past the table
/// it is at its end, at rest.
fn spline_at(t: f32) -> (f32, f32) {
    let index = (NB_SAMPLES as f32 * t) as usize;
    if index >= NB_SAMPLES {
        return (1.0, 0.0);
    }
    let t_inf = index as f32 / NB_SAMPLES as f32;
    let t_sup = (index + 1) as f32 / NB_SAMPLES as f32;
    let d_inf = SPLINE_POSITION[index];
    let d_sup = SPLINE_POSITION[index + 1];
    let velocity = (d_sup - d_inf) / (t_sup - t_inf);
    (d_inf + (t - t_inf) * velocity, velocity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::picking::pointer::PointerId;

    const FINGER: Finger = Finger {
        pointer: PointerId::Touch(1),
    };

    fn flung(velocity: f32) -> Fling {
        fling(velocity).unwrap()
    }

    /// The frame at `time`, whose frame before was at `previous`.
    fn at(time: f64, previous: f64) -> Stamp {
        Stamp::new(time, previous)
    }

    /// Android's fling distance and duration at 1000, 2000, 5000 and 8000
    /// dp a second, from `SplineOverScroller.getSplineFlingDistance` and
    /// `getSplineFlingDuration` (`OverScroller.java`) at density 1, with
    /// `ViewConfiguration.SCROLL_FRICTION` 0.015: `friction * coeff *
    /// exp(DECELERATION_RATE / (DECELERATION_RATE - 1) * l)` and `(int)
    /// (1000 * exp(l / (DECELERATION_RATE - 1)))` ms, where `l = ln(0.35 *
    /// v / (friction * coeff))` and `coeff = 9.80665f * 39.37f * 160f *
    /// 0.84f`.
    ///
    /// Wrong-answer: the exponential glide (v / 2: 500 dp from 1000 dp/s,
    /// 4000 from 8000), the curve this replaces.
    /// Ruled-out-by: 194.3 dp from 1000, and 7186.4 from 8000: a gentle
    /// fling goes less than half as far, and a hard one nearly twice.
    /// Wrong-answer: the duration's milliseconds rounded, not truncated.
    /// Ruled-out-by: 1815 ms at 5000 (1815.78 exact) and 2566 at 8000.
    #[test]
    fn a_fling_goes_as_overscroller_flings() {
        for (velocity, distance, millis) in [
            (1000.0, 194.3136, 555.0),
            (2000.0, 647.3988, 924.0),
            (5000.0, 3177.622, 1815.0),
            (8000.0, 7186.363, 2566.0),
        ] {
            let fling = flung(velocity);
            let gone = fling.distance();
            assert!(
                (gone - distance).abs() < distance * 1e-5,
                "{velocity}: {gone}"
            );
            assert_eq!(fling.duration, millis / 1000.0, "{velocity}");
            assert_eq!(flung(-velocity).distance(), -gone, "{velocity} back");
        }
    }

    /// The spline's table is `SplineOverScroller`'s, built by its static
    /// initializer's bisection in `float`, which stops within 1e-5 and so
    /// leaves its first entry a little off zero.
    ///
    /// Wrong-answer: a table that starts at exactly 0, or the bisection's
    /// `x_min` reset for each entry.
    /// Ruled-out-by: the first entry, 2.2888184e-5, and the 51st,
    /// 0.8584112, as the Java builds them.
    #[test]
    fn the_spline_table_is_overscrollers() {
        assert_eq!(SPLINE_POSITION[0], 2.288_818_4e-5);
        assert_eq!(SPLINE_POSITION[1], 0.028_561);
        assert_eq!(SPLINE_POSITION[50], 0.858_411_2);
        assert_eq!(SPLINE_POSITION[99], 0.999_960_3);
        assert_eq!(SPLINE_POSITION[100], 1.0);
    }

    /// A fling moves along the spline (`SplineOverScroller.update`): at
    /// 1000 dp/s, 16.61 dp in its first 60th of a second at 984 dp/s,
    /// 88.76 dp by 100 ms at 700 dp/s, and 193.51 dp by 500 ms at 28.6
    /// dp/s, then rests at 194.31 at 555 ms.
    ///
    /// Wrong-answer: the spline's distance eased out exponentially, or
    /// linearly in time.
    /// Ruled-out-by: 88.76 dp at 100 ms (an exponential from the same
    /// speed to the same distance has gone 78.2 by then; a line, 35.0).
    #[test]
    fn a_fling_moves_along_the_spline() {
        let fling = flung(1000.0);
        for (t, along, speed) in [
            (1.0 / 60.0, 16.6087, 984.046),
            (0.1, 88.7585, 699.916),
            (0.5, 193.514, 28.5688),
        ] {
            let (gone, now) = fling.at(t);
            assert!((gone - along).abs() < 1e-3, "{t}: {gone}");
            assert!((now - speed).abs() < 1e-2, "{t}: {now}");
        }
        assert_eq!(fling.at(0.555), (fling.distance(), 0.0), "at rest");
    }

    /// A fling goes the same way at any frame rate: its position is a
    /// function of the time since the lift, so 60 short steps and 2 long
    /// ones reach the same place, and both end on the step that reaches
    /// its end.
    ///
    /// Wrong-answer: each frame's step taken from the speed at its start
    /// (Euler), which overshoots by more the longer the frame.
    /// Ruled-out-by: the same distance after 1 s in 60 steps and in 2.
    #[test]
    fn a_fling_goes_alike_at_any_frame_rate() {
        let mut fine = flung(3000.0);
        let mut coarse = fine;
        let fine_gone: f32 = (0..60).map(|_| fine.advance(1.0 / 60.0).moved).sum();
        let coarse_gone: f32 = (0..2).map(|_| coarse.advance(0.5).moved).sum();
        assert!((fine_gone - coarse_gone).abs() < 1e-2);
        assert!((fine.speed() - coarse.speed()).abs() < 1e-2);
        let mut rest = fine;
        let mut steps = 0;
        loop {
            steps += 1;
            if rest.advance(1.0 / 60.0).done {
                break;
            }
        }
        assert!(coarse.advance(60.0).done && steps > 1);
        assert_eq!(rest.elapsed, coarse.elapsed, "both at the end");
    }

    /// A fling reaches a point at the spline's speed there: the speed of
    /// the hundredth of its duration in which it gets there. From 2000
    /// dp/s (647.40 dp in 924 ms), 100 dp on is reached in the sixth
    /// hundredth, at `(SPLINE_POSITION[6] - SPLINE_POSITION[5]) * 100 *
    /// 647.40 / 0.924` = 1924.87 dp/s; from 80 dp/s (2.42 dp in 86 ms), 1
    /// dp on is reached in the sixteenth, at 61.49 dp/s. Back the other
    /// way, the same, negated; in its last hundredth, that one's speed;
    /// past its end, none.
    ///
    /// Wrong-answer: the speed at the end of the frame that reaches it.
    /// Ruled-out-by: 61.49 dp/s, where the 80 dp/s fling at the end of a
    /// 60th of a second goes at 54.46, and at the end of a tenth, at
    /// rest.
    #[test]
    fn a_fling_reaches_a_point_at_the_splines_speed_there() {
        let fast = flung(2000.0);
        assert!((fast.speed_on_reaching(100.0) - 1924.8749).abs() < 1e-2);
        assert!((flung(-2000.0).speed_on_reaching(-100.0) + 1924.8749).abs() < 1e-2);
        let slow = flung(80.0);
        assert!((slow.speed_on_reaching(1.0) - 61.4932).abs() < 1e-3);
        assert_eq!(slow.speed_on_reaching(3.0), 0.0, "past its end");
        // In its last hundredth, still the spline's speed there, not none.
        let d = fast.distance;
        let last = (1.0 - SPLINE_POSITION[99]) * 100.0 * d / fast.duration;
        let ahead = d * (SPLINE_POSITION[99] + 1.0) / 2.0 - fast.at(0.0).0;
        let reached = fast.speed_on_reaching(ahead);
        assert!(last > 0.0 && (reached - last).abs() < 1e-3, "{reached}");
        // The same point, from 10 ms on.
        let mut on = slow;
        on.advance(0.01);
        let ahead = slow.at(0.0).0 + 1.0 - on.at(0.01).0;
        assert!((on.speed_on_reaching(ahead) - 61.4932).abs() < 1e-3);
    }

    /// A release flings only faster than `ViewConfiguration.
    /// MINIMUM_FLING_VELOCITY`, 50 dp/s, as `ScrollView.onTouchEvent`
    /// compares it (`>`), either way.
    ///
    /// Wrong-answer: a release at exactly the threshold flinging.
    /// Ruled-out-by: 50 not flinging, 50.01 flinging.
    #[test]
    fn a_release_flings_only_faster_than_the_slowest_fling() {
        assert!(fling(50.0).is_none());
        assert!(fling(-50.0).is_none());
        assert!(fling(50.01).is_some());
        assert!(fling(-75.0).is_some());
    }

    /// A tracker fed `moves` (the frame's time in seconds, the time of the
    /// frame before it, position in dp along y).
    fn tracked(moves: &[(f64, f64, f32)]) -> VelocityTracker {
        let mut track = VelocityTracker::default();
        let mut y = 0.0;
        for &(time, previous, to) in moves {
            track.moved(FINGER, at(time, previous), Vec2::new(0.0, to - y));
            y = to;
        }
        track
    }

    /// Moves to `positions`, one a frame, `fps` frames a second, from 0 s.
    fn paced(fps: f64, positions: &[f32]) -> Vec<(f64, f64, f32)> {
        (0..positions.len())
            .map(|i| (i as f64 / fps, (i as f64 - 1.0) / fps, positions[i]))
            .collect()
    }

    /// A release is no faster than `MAXIMUM_FLING_VELOCITY`, 8000 dp/s,
    /// along each axis on its own, as `VelocityTracker.
    /// computeCurrentVelocity(1000, 8000)` clamps it.
    ///
    /// Wrong-answer: the release's length clamped, slowing the other axis
    /// with it; or no clamp.
    /// Ruled-out-by: 200 dp sideways and 30 down in 10 ms reading (8000,
    /// 3000) dp/s.
    #[test]
    fn a_release_is_no_faster_than_the_fastest_fling() {
        let mut track = VelocityTracker::default();
        track.moved(FINGER, at(0.0, -0.01), Vec2::ZERO);
        track.moved(FINGER, at(0.01, 0.0), Vec2::new(200.0, 30.0));
        let v = track.release(at(0.01, 0.0));
        assert!(
            (v - Vec2::new(8000.0, 3000.0)).abs().max_element() < 1e-2,
            "{v}"
        );
        track.moved(FINGER, at(0.02, 0.01), Vec2::new(-400.0, -60.0));
        assert_eq!(track.velocity().x, -8000.0);
    }

    /// A flick that speeds up as it lifts, one move a 60th of a second:
    /// 0, 2, 6, 12, 20, 30 dp (moves of 2, 4, 6, 8 and 10 dp, at a steady
    /// 7200 dp/s²). LSQ2 fits the parabola exactly and reads the speed at
    /// the last move: 660 dp/s
    /// (`LeastSquaresVelocityTrackerStrategy::getVelocity`).
    ///
    /// Wrong-answer: the plain mean of the last 100 ms (the estimate this
    /// replaces): 30 dp over 83.3 ms, 360 dp/s.
    /// Ruled-out-by: 660.
    #[test]
    fn a_speeding_flick_is_read_by_its_parabola() {
        let track = tracked(&paced(60.0, &[0.0, 2.0, 6.0, 12.0, 20.0, 30.0]));
        let v = track.release(at(5.0 / 60.0, 4.0 / 60.0));
        assert!((v.y - 660.0).abs() < 1e-2, "{v}");
        assert_eq!(v.x, 0.0);
    }

    /// The fit takes only the moves within 100 ms of the latest
    /// (`HORIZON`), and none from before a stop (a move after one clears
    /// the tracker, `VelocityTracker::addMovement`); two moves fit a line,
    /// and one tells nothing.
    ///
    /// Wrong-answer: the fit over every move kept.
    /// Ruled-out-by: a slow start, a move each 30 ms, before a flick of
    /// 10 dp each 60th of a second, leaving 600 dp/s, the flick's own (the
    /// slow moves are more than 100 ms behind its last); and a flick
    /// after a 47 ms stop of three frames whose moves before it are all
    /// within 100 ms, 600 dp/s too.
    #[test]
    fn the_fit_keeps_to_its_horizon_and_forgets_a_stop() {
        let flick = |start: f64, moves: usize| -> Vec<(f64, f64, f32)> {
            (0..moves)
                .map(|i| {
                    (
                        start + i as f64 / 60.0,
                        start + (i as f64 - 1.0) / 60.0,
                        5.0 + 10.0 * i as f32,
                    )
                })
                .collect()
        };
        // A move each 30 ms, a frame between each.
        let mut slow_start = vec![(0.0, -0.015, 0.0), (0.03, 0.015, 1.0), (0.06, 0.045, 2.0)];
        slow_start.extend(flick(0.09, 6));
        let track = tracked(&slow_start);
        let last = 0.09 + 5.0 / 60.0;
        let v = track.release(at(last, last - 1.0 / 60.0)).y;
        assert!((v - 600.0).abs() < 1e-2, "within the horizon: {v}");
        let mut stopped = vec![(0.03, 0.025, 0.0), (0.035, 0.03, 3.0), (0.04, 0.035, 4.0)];
        stopped.extend(flick(0.07, 4).into_iter().skip(1));
        let track = tracked(&stopped);
        let last = 0.07 + 3.0 / 60.0;
        let v = track.release(at(last, last - 1.0 / 60.0)).y;
        assert!((v - 600.0).abs() < 1e-2, "after the stop: {v}");
        let two = tracked(&[(0.0, -0.02, 0.0), (0.02, 0.0, 5.0)]);
        assert!((two.release(at(0.02, 0.0)).y - 250.0).abs() < 1e-3);
        let one = tracked(&[(0.0, -0.02, 5.0)]);
        assert_eq!(one.release(at(0.0, -0.02)), Vec2::ZERO);
    }

    /// A drag at 20 frames a second, 10 dp a frame, reads as 200 dp/s, and
    /// a lift in the frame after its last move, or in the same frame,
    /// flings at that: each move comes 50 ms after the last, longer than
    /// Android's 40 ms, but no frame passed without one.
    ///
    /// Wrong-answer: Android's rule by the time alone, which reads every
    /// move as after a stop, and the lift as one.
    /// Ruled-out-by: 200 dp/s at the lift.
    #[test]
    fn a_steady_drag_at_20_frames_a_second_flings_at_its_speed() {
        let track = tracked(&paced(20.0, &[0.0, 10.0, 20.0, 30.0, 40.0]));
        for (lift, previous) in [(0.25, 0.2), (0.2, 0.15)] {
            let v = track.release(at(lift, previous)).y;
            assert!((v - 200.0).abs() < 1e-2, "lifted at {lift}: {v}");
        }
    }

    /// A drag at 30 frames a second, 10 dp a frame (300 dp/s), across one
    /// dropped vsync (a frame of 66.7 ms, in which the finger moved 20
    /// dp), reads as 300 dp/s, whether the long frame comes mid-drag or
    /// is the one that reads the lift.
    ///
    /// Wrong-answer: the long frame taken for a stop.
    /// Ruled-out-by: 300 dp/s both ways.
    #[test]
    fn a_dropped_frame_is_no_stop() {
        let mid = [
            (0.0, -1.0 / 30.0, 0.0),
            (1.0 / 30.0, 0.0, 10.0),
            (3.0 / 30.0, 1.0 / 30.0, 30.0),
            (4.0 / 30.0, 3.0 / 30.0, 40.0),
        ];
        let v = tracked(&mid).release(at(5.0 / 30.0, 4.0 / 30.0)).y;
        assert!((v - 300.0).abs() < 1e-2, "mid-drag: {v}");
        let track = tracked(&paced(30.0, &[0.0, 10.0, 20.0, 30.0]));
        let v = track.release(at(5.0 / 30.0, 3.0 / 30.0)).y;
        assert!((v - 300.0).abs() < 1e-2, "before the lift: {v}");
    }

    /// A finger still for more than 40 ms, through whole frames that read
    /// no move of it, has stopped: it doesn't fling as it lifts. At
    /// exactly 40 ms it is still moving (`ASSUME_POINTER_STOPPED_TIME`,
    /// compared `>`, `VelocityTracker::addMovement`); and however long
    /// the gap, it is moving while no frame has passed between.
    ///
    /// Wrong-answer: 40 ms itself taken for a stop (`>=`); the 70 ms the
    /// kit waited before; or the time alone.
    /// Ruled-out-by: lifts 35 and 40 ms after the last move flinging and
    /// one 45 ms after not, two frames later; and one 45 ms after, in the
    /// next frame, flinging.
    #[test]
    fn a_finger_still_for_40_ms_through_a_frame_has_stopped() {
        let track = tracked(&[
            (-0.02, -0.03, 0.0),
            (-0.01, -0.02, 10.0),
            (0.0, -0.01, 20.0),
        ]);
        // Two frames on: the frame before came after the last move.
        assert!(track.release(at(0.035, 0.0175)).y > 0.0, "35 ms");
        assert!(track.release(at(0.04, 0.02)).y > 0.0, "40 ms");
        assert_eq!(track.release(at(0.045, 0.0225)), Vec2::ZERO, "45 ms");
        assert!(
            track.release(at(0.045, 0.0)).y > 0.0,
            "45 ms, the next frame"
        );
        let mut held = track.clone();
        held.hold_still(at(0.04, 0.02));
        assert!(held.velocity().y > 0.0, "held 40 ms");
        held.hold_still(at(0.045, 0.0225));
        assert_eq!(held.velocity(), Vec2::ZERO, "held 45 ms");
    }

    /// Where the finger pressed is the first sample, if the drag goes on
    /// to follow that finger (Android tracks from `ACTION_DOWN`): a press,
    /// then moves of 10 dp each 60th of a second, reads as 600 dp/s from
    /// the second move, where the moves alone would tell nothing yet.
    /// Moves in the same frame count as one.
    ///
    /// Wrong-answer: the press ignored; or another finger's press taken.
    /// Ruled-out-by: 600 dp/s after one move; and none after one move of
    /// a finger that pressed while another's press was kept.
    #[test]
    fn the_press_is_the_first_sample() {
        let mut track = VelocityTracker::default();
        let (pressed, next) = (at(0.0, -1.0 / 60.0), at(1.0 / 60.0, 0.0));
        track.press(FINGER, pressed, |_| true);
        track.moved(FINGER, next, Vec2::new(0.0, 4.0));
        track.moved(FINGER, next, Vec2::new(0.0, 6.0));
        let v = track.release(next);
        assert!((v.y - 600.0).abs() < 1e-2, "{v}");
        let other = Finger {
            pointer: PointerId::Touch(2),
        };
        let mut track = VelocityTracker::default();
        track.press(FINGER, pressed, |_| true);
        track.moved(other, next, Vec2::new(0.0, 10.0));
        assert_eq!(track.release(next), Vec2::ZERO);
    }

    /// A press is kept for each finger still down, the latest of each:
    /// the drag may go on to follow any of them, from where it last
    /// pressed. A finger that pressed, then another, then moved alone,
    /// reads 600 dp/s from its own press; one that pressed, lifted and
    /// pressed again a frame later reads 600 dp/s from its second press;
    /// a press of a finger lifted since is forgotten.
    ///
    /// Wrong-answer: only the latest press kept, of any finger; or a
    /// finger's first press kept over its next.
    /// Ruled-out-by: 600 dp/s from the first of two fingers' presses (its
    /// press forgotten, one move tells nothing); and 600 from a press
    /// again (300 from the first, two frames before the move).
    #[test]
    fn each_finger_down_keeps_its_latest_press() {
        let other = Finger {
            pointer: PointerId::Touch(2),
        };
        let (first, second, moved) = (
            at(0.0, -1.0 / 60.0),
            at(1.0 / 60.0, 0.0),
            at(2.0 / 60.0, 1.0 / 60.0),
        );
        let mut track = VelocityTracker::default();
        track.press(FINGER, second, |_| true);
        track.press(other, second, |_| true);
        track.moved(FINGER, moved, Vec2::new(0.0, 10.0));
        let v = track.release(moved).y;
        assert!((v - 600.0).abs() < 1e-2, "beside another's press: {v}");
        let mut track = VelocityTracker::default();
        track.press(FINGER, first, |_| true);
        track.press(FINGER, second, |_| true);
        track.moved(FINGER, moved, Vec2::new(0.0, 10.0));
        let v = track.release(moved).y;
        assert!((v - 600.0).abs() < 1e-2, "pressed again: {v}");
        let mut track = VelocityTracker::default();
        track.press(other, first, |_| true);
        track.press(FINGER, second, |finger| finger != other);
        assert_eq!(track.pressed, [(FINGER, second)], "the lifted one's gone");
    }
}
