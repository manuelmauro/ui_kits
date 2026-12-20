//! How a drag lets go and how a fling slows, as each platform does it:
//! the [`ScrollFeel`] a [`Scroll`](crate::scroll::Scroll) flings with, and
//! that a [`PageSwipe`](crate::headless::PageSwipe) measures its flicks
//! with.
//!
//! Two parts, each per platform:
//!
//! - **The release velocity**: how fast the finger was going as it
//!   lifted, from the moves it made ([`VelocityTracker`]).
//! - **The fling**: how far a scroll goes on from there, and how it slows
//!   ([`Fling`]). Its position is a function of the time since the lift,
//!   so it goes as far, along the same curve, at any frame rate.
//!
//! Moves are stamped with the time of the frame that reads them: Bevy's
//! input carries no event time. Both platforms take a finger that hasn't
//! moved for 40 ms as stopped, so below 25 frames a second a lift in the
//! frame after the last move reads as a stop.

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::grip::Finger;

/// How the scrolls and page swipes of the kits let go and fling: as
/// Android does, or as Apple's platforms do. The kits put in the
/// [`ScrollFeel::NATIVE`] one; a game may insert its own.
///
/// - [`Android`](ScrollFeel::Android): the release velocity is Android's
///   default for a pointer's X and Y, a quadratic least-squares fit (LSQ2)
///   of the last 100 ms of moves (frameworks/native
///   `libs/input/VelocityTracker.cpp`, `DEFAULT_STRATEGY_BY_AXIS`,
///   `LeastSquaresVelocityTrackerStrategy`). A fling follows
///   `android.widget.OverScroller`'s spline (`SplineOverScroller`): it
///   goes `getSplineFlingDistance`, in `getSplineFlingDuration`, ending at
///   rest. Hard flicks go far and quickly stop; gentle ones go a little.
/// - [`Apple`](ScrollFeel::Apple): `UIScrollView`'s deceleration at its
///   `DecelerationRate.normal` (0.998 a millisecond): the speed falls
///   exponentially, and a fling goes about half its release speed, in dp.
///   UIKit doesn't publish how it measures a release, so the release
///   velocity is Flutter's approximation of it
///   (`IOSScrollViewFlingVelocityTracker`): a weighted mean of the last
///   three moves' speeds, the oldest weighing most.
///
/// Both stop measuring a finger that has been still for 40 ms, and fling
/// no faster than 8000 dp a second.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[reflect(Resource, Clone, Default, Debug, PartialEq)]
pub enum ScrollFeel {
    /// As `ScrollView` and `RecyclerView` fling on Android.
    Android,
    /// As `UIScrollView` flings on iOS.
    Apple,
}

impl Default for ScrollFeel {
    fn default() -> Self {
        Self::NATIVE
    }
}

/// The longest a finger may go without moving and still be moving, in
/// seconds: Android's `ASSUME_POINTER_STOPPED_TIME` (40 ms,
/// `libs/input/VelocityTracker.cpp`), which Flutter's iOS tracker takes
/// too (`VelocityTracker._assumePointerMoveStoppedMilliseconds`).
const STOPPED: f64 = 0.04;

/// How many moves are kept: Android's
/// `AccumulatingVelocityTrackerStrategy::HISTORY_SIZE`
/// (`include/input/VelocityTracker.h`), and Flutter's iOS
/// `_sampleSize`.
const HISTORY: usize = 20;

/// How old a move may be, behind the latest, and count for Android's fit,
/// in seconds: `LeastSquaresVelocityTrackerStrategy::HORIZON`
/// (`include/input/VelocityTracker.h`).
const HORIZON: f64 = 0.1;

/// The fastest fling, in dp a second: Android's `MAXIMUM_FLING_VELOCITY`
/// (`android.view.ViewConfiguration`, `config_viewMaxFlingVelocity`), and
/// Flutter's `kMaxFlingVelocity`, which its iOS physics keeps.
const MAX_FLING: f32 = 8000.0;

/// `android.view.ViewConfiguration`'s `MINIMUM_FLING_VELOCITY`
/// (`config_viewMinFlingVelocity`), in dp a second: `ScrollView` flings
/// only a release faster than this.
const ANDROID_MIN_FLING: f32 = 50.0;

/// The slowest release that flings on Apple's platforms, in dp a second.
/// UIKit publishes none; Flutter's iOS physics flings faster than
/// `kMinFlingVelocity * 2.0` (`BouncingScrollPhysics.minFlingVelocity`).
const APPLE_MIN_FLING: f32 = 100.0;

/// `UIScrollView.DecelerationRate.normal`: what a fling's speed is
/// multiplied by each millisecond. Apple's documentation names the rate
/// but not its value; Flutter's `BouncingScrollSimulation` gives it
/// ("UIScrollView.decelerationRate (.normal = 0.998)").
const APPLE_DECELERATION_RATE: f64 = 0.998;

/// Slower than this, in dp a second, an Apple fling has stopped: what is
/// left of it (a 200th of a dp a frame at 60 frames a second, 5 dp in
/// all) shows as no motion. UIKit publishes no threshold; Android's
/// spline needs none, as it ends at rest.
const APPLE_STOP: f32 = 10.0;

impl ScrollFeel {
    /// The feel of the platform the game is built for: Apple's on iOS,
    /// macOS, tvOS, visionOS and watchOS; Android's on Android and
    /// everywhere else. Desktops other than macOS and the web have no
    /// touch scrolling of their own to match (their wheels and trackpads
    /// scroll the kits as they always do); Android's is the one Flutter
    /// gives Linux, Windows and Fuchsia too, and the web can't tell which
    /// phone it runs on when the game is built.
    pub const NATIVE: ScrollFeel = if cfg!(any(
        target_os = "ios",
        target_os = "macos",
        target_os = "tvos",
        target_os = "visionos",
        target_os = "watchos"
    )) {
        ScrollFeel::Apple
    } else {
        ScrollFeel::Android
    };

    /// The slowest release that flings, in dp a second: a release must be
    /// faster than this.
    pub fn min_fling(self) -> f32 {
        match self {
            ScrollFeel::Android => ANDROID_MIN_FLING,
            ScrollFeel::Apple => APPLE_MIN_FLING,
        }
    }

    /// How fast the finger `track` follows was going as it lifted at
    /// `now`, in dp a second: none if it had stopped (not moved for
    /// [`STOPPED`]), or if there is too little to tell.
    pub(crate) fn release_velocity(self, track: &VelocityTracker, now: f64) -> Vec2 {
        let Some(&(last, _)) = track.samples.back() else {
            return Vec2::ZERO;
        };
        if now - last > STOPPED {
            return Vec2::ZERO;
        }
        match self {
            ScrollFeel::Android => track.least_squares(),
            ScrollFeel::Apple => track.weighted_recent(),
        }
    }

    /// The fling a release at `velocity` dp a second sets off, along one
    /// axis: none if it is no faster than [`min_fling`](Self::min_fling);
    /// no faster than [`MAX_FLING`].
    pub(crate) fn fling(self, velocity: f32) -> Option<Fling> {
        if velocity.abs() <= self.min_fling() {
            return None;
        }
        let velocity = velocity.clamp(-MAX_FLING, MAX_FLING);
        let curve = match self {
            ScrollFeel::Android => {
                let (distance, duration) = spline_fling(velocity);
                Curve::Spline { distance, duration }
            }
            ScrollFeel::Apple => Curve::Glide {
                velocity,
                duration: (velocity.abs() / APPLE_STOP).ln() / glide_rate(),
            },
        };
        Some(Fling {
            curve,
            elapsed: 0.0,
        })
    }
}

/// The moves of the finger a drag follows, to tell how fast it was going
/// as it lifts. Positions are where the finger is, in dp, from where it
/// was first seen; only differences count.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct VelocityTracker {
    /// Where the finger is.
    at: Vec2,
    /// The latest moves, oldest first, at most [`HISTORY`]: when, in
    /// seconds, and where the finger was then.
    samples: VecDeque<(f64, Vec2)>,
    /// When each finger still down pressed, while no move is tracked: the
    /// first sample of the finger the drag goes on to follow, as Android
    /// tracks the pointer from its `ACTION_DOWN`
    /// (`VelocityTracker::addMovement`) and Flutter from its down event.
    pressed: Vec<(Finger, f64)>,
}

impl VelocityTracker {
    /// `finger` pressed at `now`, while the drag follows none: if the drag
    /// goes on to follow it, its first sample is where it pressed, then.
    /// Presses of fingers no longer `down` are forgotten.
    pub fn press(&mut self, finger: Finger, now: f64, down: impl Fn(Finger) -> bool) {
        if !self.samples.is_empty() {
            return;
        }
        self.pressed.retain(|&(f, _)| f != finger && down(f));
        self.pressed.push((finger, now));
    }

    /// The finger the drag follows moved by `delta` dp at `now` seconds.
    /// Moves in the same frame count as one.
    pub fn moved(&mut self, finger: Finger, now: f64, delta: Vec2) {
        if self.samples.is_empty()
            && let Some(&(_, pressed)) = self.pressed.iter().find(|&&(f, _)| f == finger)
            && pressed < now
        {
            self.samples.push_back((pressed, self.at));
        }
        self.pressed.clear();
        self.at += delta;
        match self.samples.back_mut() {
            Some((at, position)) if *at == now => *position = self.at,
            _ => {
                if self.samples.len() == HISTORY {
                    self.samples.pop_front();
                }
                self.samples.push_back((now, self.at));
            }
        }
    }

    /// Forgets every move: the drag ended, or another finger carries it
    /// on, measured afresh (Android's `ScrollView` clears its tracker as
    /// the finger it follows lifts, `onSecondaryPointerUp`).
    pub fn clear(&mut self) {
        *self = VelocityTracker::default();
    }

    /// Android's LSQ2: a quadratic least-squares fit of the position over
    /// time, of the moves no more than [`HORIZON`] behind the latest and
    /// since the finger last stopped for [`STOPPED`], whose slope at the
    /// latest is the velocity (`LeastSquaresVelocityTrackerStrategy::
    /// getVelocity` and `solveUnweightedLeastSquaresDeg2`; a move after a
    /// stop clears what came before, `VelocityTracker::addMovement`). Two
    /// moves fit a line; one tells nothing. An axis the fit can't solve
    /// has no velocity.
    fn least_squares(&self) -> Vec2 {
        let Some(&(newest, _)) = self.samples.back() else {
            return Vec2::ZERO;
        };
        let mut used = 0;
        let mut later = newest;
        for &(at, _) in self.samples.iter().rev() {
            if newest - at > HORIZON || later - at > STOPPED {
                break;
            }
            later = at;
            used += 1;
        }
        let window = self.samples.range(self.samples.len() - used..);
        let points: Vec<(f64, Vec2)> = window.map(|&(at, p)| (at - newest, p)).collect();
        match points.len() {
            0 | 1 => Vec2::ZERO,
            2 => {
                let ((t0, p0), (t1, p1)) = (points[0], points[1]);
                (p1 - p0) / (t1 - t0) as f32
            }
            _ => Vec2::new(
                quadratic_slope(points.iter().map(|&(t, p)| (t, p.x as f64))),
                quadratic_slope(points.iter().map(|&(t, p)| (t, p.y as f64))),
            ),
        }
    }

    /// Flutter's approximation of UIKit's release velocity
    /// (`IOSScrollViewFlingVelocityTracker.getVelocityEstimate`): the
    /// speeds over the last three moves, weighted 0.6, 0.35 and 0.05 from
    /// the oldest to the latest. A move with no move before it counts as
    /// still.
    fn weighted_recent(&self) -> Vec2 {
        let n = self.samples.len();
        // The speed between the `back`-th latest sample and the one before.
        let speed = |back: usize| -> Vec2 {
            if n < back + 2 {
                return Vec2::ZERO;
            }
            let (t1, p1) = self.samples[n - 1 - back];
            let (t0, p0) = self.samples[n - 2 - back];
            if t1 > t0 {
                (p1 - p0) / (t1 - t0) as f32
            } else {
                Vec2::ZERO
            }
        };
        speed(2) * 0.6 + speed(1) * 0.35 + speed(0) * 0.05
    }
}

/// The slope, at time 0, of the parabola that fits `points` (time in
/// seconds, at or before 0; position) best by least squares: Android's
/// `solveUnweightedLeastSquaresDeg2`. Zero when the fit can't be solved
/// (its denominator is 0).
fn quadratic_slope(points: impl Iterator<Item = (f64, f64)> + Clone) -> f32 {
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

/// A fling under way: where it is along its curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fling {
    curve: Curve,
    /// How long it has flung, in seconds.
    elapsed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Curve {
    /// Android's: `distance` dp (signed) along `SplineOverScroller`'s
    /// spline in `duration` seconds.
    Spline { distance: f32, duration: f32 },
    /// Apple's: from `velocity` dp a second, slowing exponentially, for
    /// `duration` seconds, until it is down to [`APPLE_STOP`].
    Glide { velocity: f32, duration: f32 },
}

impl Fling {
    /// How far the fling has gone at `t` seconds, in dp, and how fast it
    /// is going then, in dp a second.
    fn at(&self, t: f32) -> (f32, f32) {
        match self.curve {
            Curve::Spline { distance, duration } => {
                let (along, speed) = spline_at(t / duration);
                (along * distance, speed * distance / duration)
            }
            Curve::Glide { velocity, duration } => {
                let t = t.min(duration);
                let k = glide_rate();
                let decay = (-k * t).exp();
                (velocity * (1.0 - decay) / k, velocity * decay)
            }
        }
    }

    fn duration(&self) -> f32 {
        match self.curve {
            Curve::Spline { duration, .. } | Curve::Glide { duration, .. } => duration,
        }
    }

    /// How fast it is going now, in dp a second.
    pub fn speed(&self) -> f32 {
        self.at(self.elapsed).1
    }

    /// Flings on by `seconds`: how far it moved, in dp, and whether it is
    /// over (it ends on the frame that draws its end).
    pub fn advance(&mut self, seconds: f32) -> (f32, bool) {
        let (from, _) = self.at(self.elapsed);
        self.elapsed = (self.elapsed + seconds).min(self.duration());
        let (to, _) = self.at(self.elapsed);
        (to - from, self.elapsed >= self.duration())
    }

    /// How far it goes in all, in dp.
    #[cfg(test)]
    fn distance(&self) -> f32 {
        self.at(self.duration()).0
    }
}

/// `UIScrollView`'s deceleration as a rate: the speed falls by a factor of
/// e every `1 / glide_rate()` seconds, `-1000 ln 0.998`, about 2.002.
fn glide_rate() -> f32 {
    (-1000.0 * APPLE_DECELERATION_RATE.ln()) as f32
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

    fn fling(feel: ScrollFeel, velocity: f32) -> Fling {
        feel.fling(velocity).unwrap()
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
    /// 4000 from 8000), the curve this replaces on Android.
    /// Ruled-out-by: 194.3 dp from 1000, and 7186.4 from 8000: a gentle
    /// fling goes less than half as far, and a hard one nearly twice.
    /// Wrong-answer: the duration's milliseconds rounded, not truncated.
    /// Ruled-out-by: 1815 ms at 5000 (1815.78 exact) and 2566 at 8000.
    #[test]
    fn an_android_fling_goes_as_overscroller_flings() {
        for (velocity, distance, millis) in [
            (1000.0, 194.3136, 555.0),
            (2000.0, 647.3988, 924.0),
            (5000.0, 3177.622, 1815.0),
            (8000.0, 7186.363, 2566.0),
        ] {
            let fling = fling(ScrollFeel::Android, velocity);
            let gone = fling.distance();
            assert!(
                (gone - distance).abs() < distance * 1e-5,
                "{velocity}: {gone}"
            );
            assert_eq!(fling.duration(), millis / 1000.0, "{velocity}");
            let back = self::fling(ScrollFeel::Android, -velocity);
            assert_eq!(back.distance(), -gone, "{velocity} back");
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

    /// An Android fling moves along the spline (`SplineOverScroller.
    /// update`): at 1000 dp/s, 16.61 dp in its first 60th of a second at
    /// 984 dp/s, 88.76 dp by 100 ms at 700 dp/s, and 193.51 dp by 500 ms
    /// at 28.6 dp/s, then rests at 194.31 at 555 ms.
    ///
    /// Wrong-answer: the spline's distance eased out exponentially, or
    /// linearly in time.
    /// Ruled-out-by: 88.76 dp at 100 ms (an exponential from the same
    /// speed to the same distance has gone 78.2 by then; a line, 35.0).
    #[test]
    fn an_android_fling_moves_along_the_spline() {
        let fling = fling(ScrollFeel::Android, 1000.0);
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

    /// An Apple fling goes its speed over `-1000 ln 0.998` (about 2.002),
    /// slowing by 0.998 a millisecond (`UIScrollView.DecelerationRate.
    /// normal`), until it is down to 10 dp a second: from 1000 dp/s,
    /// (1000 - 10) / 2.002 = 494.5 dp, in ln(100) / 2.002 = 2.3 s.
    ///
    /// Wrong-answer: the rate rounded to 2 (the curve before), or
    /// Flutter's 0.135 a second.
    /// Ruled-out-by: 494.5050, where a rate of 2 gives 495.0 and 0.135
    /// 494.38.
    #[test]
    fn an_apple_fling_glides_at_the_normal_rate() {
        let rate = -1000.0 * 0.998f64.ln();
        for velocity in [1000.0f64, 8000.0] {
            let fling = fling(ScrollFeel::Apple, velocity as f32);
            let distance = (velocity - 10.0) / rate;
            assert!(
                (fling.distance() as f64 - distance).abs() < 1e-3,
                "{velocity}: {}",
                fling.distance()
            );
            let duration = (velocity / 10.0).ln() / rate;
            assert!((fling.duration() as f64 - duration).abs() < 1e-5);
            assert!((fling.at(fling.duration()).1 - 10.0).abs() < 1e-3);
        }
        assert!((fling(ScrollFeel::Apple, 1000.0).distance() - 494.505).abs() < 1e-3);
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
        for feel in [ScrollFeel::Android, ScrollFeel::Apple] {
            let mut fine = fling(feel, 3000.0);
            let mut coarse = fine;
            let fine_gone: f32 = (0..60).map(|_| fine.advance(1.0 / 60.0).0).sum();
            let coarse_gone: f32 = (0..2).map(|_| coarse.advance(0.5).0).sum();
            assert!((fine_gone - coarse_gone).abs() < 1e-2, "{feel:?}");
            assert!((fine.speed() - coarse.speed()).abs() < 1e-2, "{feel:?}");
            let mut rest = fine;
            let mut steps = 0;
            loop {
                steps += 1;
                let (_, done) = rest.advance(1.0 / 60.0);
                if done {
                    break;
                }
            }
            let (_, done) = coarse.advance(60.0);
            assert!(done && steps > 1, "{feel:?}");
            assert_eq!(rest.elapsed, coarse.elapsed, "{feel:?}: both at the end");
        }
    }

    /// A release flings only faster than the platform's slowest fling
    /// (Android's `ViewConfiguration.MINIMUM_FLING_VELOCITY`, 50 dp/s, as
    /// `ScrollView.onTouchEvent` compares it, `>`; Flutter's iOS
    /// `minFlingVelocity`, 100), and no faster than 8000 dp/s
    /// (`MAXIMUM_FLING_VELOCITY`, `computeCurrentVelocity`'s clamp).
    ///
    /// Wrong-answer: one threshold for both, or a release at exactly the
    /// threshold flinging.
    /// Ruled-out-by: 75 dp/s flinging on Android and not on Apple's; 50
    /// not flinging on Android.
    #[test]
    fn a_release_flings_between_the_platforms_limits() {
        assert!(ScrollFeel::Android.fling(50.0).is_none());
        assert!(ScrollFeel::Android.fling(75.0).is_some());
        assert!(ScrollFeel::Apple.fling(-75.0).is_none());
        assert!(ScrollFeel::Apple.fling(-100.0).is_none());
        assert!(ScrollFeel::Apple.fling(-101.0).is_some());
        for feel in [ScrollFeel::Android, ScrollFeel::Apple] {
            let fastest = feel.fling(12000.0).unwrap();
            assert_eq!(fastest.speed(), fling(feel, MAX_FLING).speed());
            assert!(fastest.speed() > 7900.0, "{feel:?}");
        }
    }

    /// A tracker fed `moves` (time in seconds, position in dp along y).
    fn tracked(moves: &[(f64, f32)]) -> VelocityTracker {
        let mut track = VelocityTracker::default();
        let mut at = 0.0;
        for &(t, y) in moves {
            track.moved(FINGER, t, Vec2::new(0.0, y - at));
            at = y;
        }
        track
    }

    /// A flick that speeds up as it lifts, one move a 60th of a second:
    /// 0, 2, 6, 12, 20, 30 dp (moves of 2, 4, 6, 8 and 10 dp, at a steady
    /// 7200 dp/s²). Android's LSQ2 fits the parabola exactly and reads the
    /// speed at the last move: 660 dp/s
    /// (`LeastSquaresVelocityTrackerStrategy::getVelocity`). Flutter's
    /// iOS weighting gives 0.6 * 360 + 0.35 * 480 + 0.05 * 600 = 414
    /// dp/s.
    ///
    /// Wrong-answer: the plain mean of the last 100 ms (the estimate this
    /// replaces): 30 dp over 83.3 ms, 360 dp/s.
    /// Ruled-out-by: 660 on Android and 414 on Apple's.
    #[test]
    fn a_speeding_flick_is_read_as_each_platform_reads_it() {
        let moves: Vec<(f64, f32)> = [0.0, 2.0, 6.0, 12.0, 20.0, 30.0]
            .iter()
            .enumerate()
            .map(|(i, &y)| (i as f64 / 60.0, y))
            .collect();
        let track = tracked(&moves);
        let now = 5.0 / 60.0;
        let android = ScrollFeel::Android.release_velocity(&track, now);
        assert!((android.y - 660.0).abs() < 1e-2, "{android}");
        assert_eq!(android.x, 0.0);
        let apple = ScrollFeel::Apple.release_velocity(&track, now);
        assert!((apple.y - 414.0).abs() < 1e-2, "{apple}");
    }

    /// Android's fit takes only the moves within 100 ms of the latest
    /// (`HORIZON`), and none from before a 40 ms stop (a move after one
    /// clears the tracker, `VelocityTracker::addMovement`); two moves fit
    /// a line, and one tells nothing.
    ///
    /// Wrong-answer: the fit over every move kept.
    /// Ruled-out-by: a slow start, a move each 30 ms, before a flick of
    /// 10 dp each 60th of a second, leaving 600 dp/s, the flick's own (the
    /// slow moves are more than 100 ms behind its last); and a flick
    /// after a 47 ms stop whose moves before it are all within 100 ms,
    /// 600 dp/s too.
    #[test]
    fn androids_fit_keeps_to_its_horizon_and_forgets_a_stop() {
        let flick = |start: f64, moves: usize| -> Vec<(f64, f32)> {
            (0..moves)
                .map(|i| (start + i as f64 / 60.0, 5.0 + 10.0 * i as f32))
                .collect()
        };
        let mut slow_start = vec![(0.0, 0.0), (0.03, 1.0), (0.06, 2.0)];
        slow_start.extend(flick(0.09, 6));
        let track = tracked(&slow_start);
        let now = 0.09 + 5.0 / 60.0;
        let v = ScrollFeel::Android.release_velocity(&track, now).y;
        assert!((v - 600.0).abs() < 1e-2, "within the horizon: {v}");
        let mut stopped = vec![(0.03, 0.0), (0.035, 3.0), (0.04, 4.0)];
        stopped.extend(flick(0.07, 4).into_iter().skip(1));
        let track = tracked(&stopped);
        let now = 0.07 + 3.0 / 60.0;
        let v = ScrollFeel::Android.release_velocity(&track, now).y;
        assert!((v - 600.0).abs() < 1e-2, "after the stop: {v}");
        let two = tracked(&[(0.0, 0.0), (0.02, 5.0)]);
        assert!((ScrollFeel::Android.release_velocity(&two, 0.02).y - 250.0).abs() < 1e-3);
        let one = tracked(&[(0.0, 5.0)]);
        assert_eq!(ScrollFeel::Android.release_velocity(&one, 0.0), Vec2::ZERO);
    }

    /// A finger still for more than 40 ms before it lifts has stopped, on
    /// both platforms (Android's `ASSUME_POINTER_STOPPED_TIME`, checked as
    /// the pointer lifts in `VelocityTracker::addMovement`; Flutter's
    /// `_assumePointerMoveStoppedMilliseconds`).
    ///
    /// Wrong-answer: the 70 ms the kit waited before.
    /// Ruled-out-by: a lift 50 ms after the last move reading as still,
    /// beside one 35 ms after it, which flings.
    #[test]
    fn a_finger_still_for_40_ms_has_stopped() {
        let track = tracked(&[(0.0, 0.0), (0.01, 10.0), (0.02, 20.0)]);
        for feel in [ScrollFeel::Android, ScrollFeel::Apple] {
            assert!(feel.release_velocity(&track, 0.055).y > 0.0, "{feel:?}");
            assert_eq!(feel.release_velocity(&track, 0.07), Vec2::ZERO);
        }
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
        track.press(FINGER, 0.0, |_| true);
        track.moved(FINGER, 1.0 / 60.0, Vec2::new(0.0, 4.0));
        track.moved(FINGER, 1.0 / 60.0, Vec2::new(0.0, 6.0));
        let v = ScrollFeel::Android.release_velocity(&track, 1.0 / 60.0);
        assert!((v.y - 600.0).abs() < 1e-2, "{v}");
        let other = Finger {
            pointer: PointerId::Touch(2),
        };
        let mut track = VelocityTracker::default();
        track.press(FINGER, 0.0, |_| true);
        track.moved(other, 1.0 / 60.0, Vec2::new(0.0, 10.0));
        assert_eq!(
            ScrollFeel::Android.release_velocity(&track, 1.0 / 60.0),
            Vec2::ZERO
        );
    }

    /// The feel the kits put in is the platform's: Apple's on Apple's
    /// platforms, Android's elsewhere.
    #[test]
    fn the_native_feel_is_the_platforms() {
        let apple = cfg!(any(
            target_os = "ios",
            target_os = "macos",
            target_os = "tvos",
            target_os = "visionos",
            target_os = "watchos"
        ));
        let expected = if apple {
            ScrollFeel::Apple
        } else {
            ScrollFeel::Android
        };
        assert_eq!(ScrollFeel::default(), expected);
    }
}
