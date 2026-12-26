//! Timed vertical sync (Display sync, `timed`): strict vertical sync, with each frame begun just
//! in time for its refresh, for a screen of one fixed rate such as a 60 Hz TV. Nothing tears, and
//! a finished frame waits a few milliseconds for the screen where it could wait a whole refresh or
//! more behind others (docs/spec-notes/display-sync.md).
//!
//! - **Where it waits.** In the frame limiter's place, after a frame is handed to the render thread
//!   and before the next one's input is read (`frame_pace::wait_for_cap`): what is waited there is
//!   no part of the lag of anything, looking, moving or firing.
//! - **When the screen refreshes** comes from Windows ([`screen`], DWM's timing information). It is
//!   of the compositor's screen, which with several screens may not be the game's: a period that is
//!   not the window's own is not used. Elsewhere, or without it, this is strict vertical sync.
//! - **How long a frame takes** is measured: from its start to the GPU being done with it
//!   ([`watch_gpu`]). [`Timer`] plans with the third longest of the last [`KEPT`] and a margin: a
//!   hitch makes itself long and the frame behind it, and is no reason to begin early afterwards.
//! - **A frame that comes too late** has the one after it wait behind it, and with vertical sync
//!   that wait would never end by itself. [`Timer`] keeps count of the refresh each frame was
//!   shown at, and leaves one out when frames are waiting.
//! - **Too slow for the screen's rate**: waiting would only make fewer frames, so while more than
//!   [`SLOW`] of the refreshes go by without a new one nothing is timed, and this is strict vertical
//!   sync until every refresh has its frame again.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::render::renderer::{render_system, RenderQueue};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};

/// Frames whose time is remembered: a second and a half at 60 Hz [design].
const KEPT: usize = 90;
/// Before that many are measured nothing is timed.
const ENOUGH: usize = 20;
/// The share of refreshes without a new frame from which the game counts as too slow [design].
const SLOW: f64 = 0.05;
/// Kept free between a frame's planned end and the refresh: the GPU's end is seen up to a
/// millisecond late (gpu_poll.rs), the screen's hand-over takes a little [design, not measured].
const MARGIN: Duration = Duration::from_millis(2);
/// How often Windows is asked for the refresh.
const ASK: Duration = Duration::from_millis(250);

/// A refresh of the screen and the time between two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    at: Instant,
    period: Duration,
}

impl Screen {
    /// How many refreshes `t` lies after `self.at`, as a fraction.
    fn count(&self, t: Instant) -> f64 {
        let p = self.period.as_secs_f64();
        match t.checked_duration_since(self.at) {
            Some(d) => d.as_secs_f64() / p,
            None => -(self.at - t).as_secs_f64() / p,
        }
    }

    fn refresh(&self, n: f64) -> Instant {
        let d = self.period.mul_f64(n.abs());
        if n < 0.0 { self.at.checked_sub(d).unwrap_or(self.at) } else { self.at + d }
    }

    /// The first refresh at or after `t`; a sliver past one still counts as that one, as two
    /// readings of the same refresh differ by microseconds.
    fn next(&self, t: Instant) -> Instant {
        self.refresh((self.count(t) - 0.02).ceil())
    }

    /// The refresh nearest to `t`: one of an earlier reading, on this one's clock.
    fn nearest(&self, t: Instant) -> Instant {
        self.refresh(self.count(t).round())
    }

    fn after(&self, refresh: Instant, n: u32) -> Instant {
        refresh + self.period * n
    }
}

/// Decides when each frame begins.
#[derive(Default, Debug)]
pub struct Timer {
    took: VecDeque<Duration>,
    /// The refresh the last begun frame is meant for.
    aimed: Option<Instant>,
    /// The refresh the last finished frame was shown at.
    shown: Option<Instant>,
    /// Frames that began before this say nothing about waiting frames: a refresh was left out for
    /// them already.
    judged_from: Option<Instant>,
    /// Refreshes to leave out before the next frame.
    leave_out: u32,
    /// Refreshes from each of the last [`KEPT`] frames to the next.
    steps: VecDeque<u32>,
    /// The game does not reach the screen's rate.
    slow: bool,
}

impl Timer {
    /// The time planned for a frame; `None` until enough are measured.
    fn planned(&self) -> Option<Duration> {
        if self.took.len() < ENOUGH {
            return None;
        }
        let mut longest = [Duration::ZERO; 3];
        for d in &self.took {
            if let Some(place) = longest.iter().position(|l| d > l) {
                longest[place..].rotate_right(1);
                longest[place] = *d;
            }
        }
        Some(longest[2] + MARGIN)
    }

    /// A frame that began at `began`, meant for the refresh `aimed`, was done at `done`.
    pub fn finished(&mut self, frame: Frame, done: Instant, screen: &Screen) {
        if self.took.len() == KEPT {
            self.took.pop_front();
        }
        self.took.push_back(done.saturating_duration_since(frame.began));
        // Shown one a refresh, in order, none before it was done.
        let ready = screen.next(done);
        let at = self.shown.map_or(ready, |last| ready.max(screen.after(screen.nearest(last), 1)));
        if let Some(last) = self.shown {
            if self.steps.len() == KEPT {
                self.steps.pop_front();
            }
            self.steps.push_back((screen.count(at) - screen.count(last)).round().clamp(0.0, 1000.0) as u32);
        }
        self.shown = Some(at);
        if self.steps.len() == KEPT {
            let missed = f64::from(self.steps.iter().sum::<u32>()) / KEPT as f64 - 1.0;
            let slow = missed > if self.slow { 0.012 } else { SLOW };
            if slow != self.slow {
                self.slow = slow;
                self.steps.clear();
            }
        }
        let Some(aimed) = frame.aimed else { return };
        if self.judged_from.is_some_and(|from| frame.began < from) || self.leave_out > 0 {
            return;
        }
        // Later than meant only because of the frame before it: frames are waiting.
        let late = screen.count(at) - screen.count(aimed);
        if at > ready && late > 0.5 {
            self.leave_out = (late.round() as u32).min(2);
        }
    }

    /// When the next frame begins and the refresh it is meant for. `now`: it could begin.
    pub fn next(&mut self, now: Instant, screen: &Screen) -> (Instant, Option<Instant>) {
        // Far beyond the refresh rate's reach there is nothing to time.
        let Some(planned) = self.planned().filter(|p| !self.slow && *p < screen.period * 2) else {
            self.aimed = None;
            self.leave_out = 0;
            return (now, None);
        };
        let soonest = screen.next(now + planned);
        // Without a last frame, or after a long stop, the first refresh that can be reached.
        let turn = self.aimed.map(|last| screen.after(screen.nearest(last), 1 + self.leave_out)).filter(|t| *t + screen.period * 4 > now);
        if std::mem::take(&mut self.leave_out) > 0 {
            self.judged_from = Some(now);
        }
        let aimed = turn.map_or(soonest, |t| t.max(soonest));
        let start = match turn {
            // Its turn's refresh cannot be reached any more: at once, as strict vertical sync has it.
            Some(t) if t < soonest => now,
            _ => aimed.checked_sub(planned).map_or(now, |s| s.max(now)),
        };
        self.aimed = Some(aimed);
        (start, Some(aimed))
    }
}

/// A frame as the render world and the GPU's notice carry it.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    began: Instant,
    aimed: Option<Instant>,
}

/// The frame the main world is in; `None` while the choice is another.
#[derive(Resource, Clone, Copy, Default)]
struct Begun(Option<Frame>);

/// Frames the GPU is done with, until the main world takes them.
static DONE: Mutex<Vec<(Frame, Instant)>> = Mutex::new(Vec::new());

#[derive(Resource, Default)]
struct State {
    timer: Timer,
    screen: Option<Screen>,
    asked: Option<Instant>,
    said: Option<bool>,
}

/// Hold the next frame until it is time ([`Timer::next`]); how long. `millihertz`: the window's
/// screen's refresh rate, where known.
pub fn wait(world: &mut World, millihertz: Option<u32>) -> Duration {
    let now = Instant::now();
    let Some(mut state) = world.get_resource_mut::<State>() else { return Duration::ZERO };
    let state = &mut *state;
    if state.asked.is_none_or(|t| now.saturating_duration_since(t) >= ASK) {
        state.asked = Some(now);
        state.screen = screen().filter(|s| usable(s, now, millihertz));
        if state.said != Some(state.screen.is_some()) {
            state.said = Some(state.screen.is_some());
            match state.screen {
                Some(s) => info!("frame pace: timed vertical sync, {:.3} ms between refreshes", s.period.as_secs_f64() * 1000.0),
                None => info!("frame pace: timed vertical sync has no refresh times for this screen here; it is strict vertical sync"),
            }
        }
    }
    let done = std::mem::take(&mut *DONE.lock().unwrap_or_else(PoisonError::into_inner));
    let (start, aimed) = match state.screen {
        Some(screen) => {
            for (frame, at) in done {
                state.timer.finished(frame, at, &screen);
            }
            state.timer.next(now, &screen)
        }
        None => {
            state.timer = Timer::default();
            (now, None)
        }
    };
    // A wait longer than two refreshes is a mistake somewhere, never a plan.
    let start = state.screen.map_or(now, |s| start.min(now + s.period * 3));
    let waited = crate::frame_pace::sleep_until(start);
    world.insert_resource(Begun(Some(Frame { began: Instant::now(), aimed })));
    waited
}

/// Another choice, a frame cap or frame generation holds the frames.
pub fn stand_down(world: &mut World) {
    if world.get_resource::<Begun>().is_some_and(|b| b.0.is_some()) {
        world.insert_resource(Begun(None));
        world.insert_resource(State::default());
        DONE.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
}

/// Whether a reading is the window's screen's, and fresh: a compositor that stands still while a
/// full screen game shows its frames past it would leave an old one.
fn usable(s: &Screen, now: Instant, millihertz: Option<u32>) -> bool {
    let hz = 1.0 / s.period.as_secs_f64().max(1e-6);
    let own = millihertz.map_or(hz, |m| f64::from(m) / 1000.0);
    (20.0..=500.0).contains(&hz) && (hz / own - 1.0).abs() < 0.02 && s.count(now).abs() < hz
}

/// The screen's last refresh and its period, as Windows' compositor has them [documented: Microsoft
/// Learn, `DWM_TIMING_INFO`: `qpcVBlank`, `qpcRefreshPeriod`; `DwmGetCompositionTimingInfo` with no
/// window]. That it goes on while a full screen game is shown past the compositor is not
/// documented [hypothesis]; [`usable`] turns the timing off when it does not.
#[cfg(windows)]
fn screen() -> Option<Screen> {
    use windows_sys::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
    use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    // SAFETY: plain old data for which all zeros is a value.
    let mut info: DWM_TIMING_INFO = unsafe { std::mem::zeroed() };
    info.cbSize = u32::try_from(size_of::<DWM_TIMING_INFO>()).ok()?;
    let (mut ticks, mut rate) = (0i64, 0i64);
    // SAFETY: all three write only to the locals given, and the size is in `cbSize`.
    let ok = unsafe { DwmGetCompositionTimingInfo(std::ptr::null_mut(), &mut info) >= 0 && QueryPerformanceFrequency(&mut rate) != 0 && QueryPerformanceCounter(&mut ticks) != 0 };
    let now = Instant::now();
    if !ok || rate <= 0 {
        return None;
    }
    let seconds = |t: i64| t as f64 / rate as f64;
    let period = Duration::try_from_secs_f64(seconds(i64::try_from(info.qpcRefreshPeriod).ok()?)).ok().filter(|p| !p.is_zero())?;
    let ago = seconds(ticks - i64::try_from(info.qpcVBlank).ok()?);
    let d = Duration::try_from_secs_f64(ago.abs()).ok()?;
    let at = if ago < 0.0 { now.checked_add(d)? } else { now.checked_sub(d)? };
    Some(Screen { at, period })
}

#[cfg(not(windows))]
fn screen() -> Option<Screen> {
    None
}

/// After the frame's last work went to the GPU: note when it is done.
fn watch_gpu(begun: Res<Begun>, queue: Res<RenderQueue>) {
    let Some(frame) = begun.0 else { return };
    queue.on_submitted_work_done(move || {
        let mut done = DONE.lock().unwrap_or_else(PoisonError::into_inner);
        // Nobody takes them while the game stands still.
        if done.len() < KEPT {
            done.push((frame, Instant::now()));
        }
    });
}

pub struct TimedSyncPlugin;

impl Plugin for TimedSyncPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<State>().init_resource::<Begun>();
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .init_resource::<Begun>()
            .add_systems(ExtractSchedule, |begun: Extract<Res<Begun>>, mut here: ResMut<Begun>| *here = **begun)
            .add_systems(Render, watch_gpu.in_set(RenderSystems::Render).after(render_system));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HZ60: Duration = Duration::from_micros(16_667);

    fn ms(x: f64) -> Duration {
        Duration::from_secs_f64(x / 1000.0)
    }

    /// Plays `frames` frames against a screen: `work(n)` is what frame `n` takes from its start to
    /// the GPU's end, and a frame can begin `gap(n)` after the one before did (the main thread's or
    /// the render thread's share). Vertical sync shows them one a refresh, in order. Each frame's
    /// wait from its start to the screen, and the refresh it was shown at.
    fn play(frames: usize, timed: bool, work: impl Fn(usize) -> Duration, gap: impl Fn(usize) -> Duration) -> Vec<(Duration, f64)> {
        let zero = Instant::now() + Duration::from_secs(10);
        let screen = Screen { at: zero, period: HZ60 };
        let mut timer = Timer::default();
        let mut out = Vec::new();
        let mut can = zero + ms(3.0);
        let mut last_shown = zero;
        let mut gpu_free = zero;
        let mut pending: VecDeque<(Frame, Instant)> = VecDeque::new();
        for n in 0..frames {
            // What is done by now is known.
            while pending.front().is_some_and(|(_, done)| *done <= can) {
                let (f, done) = pending.pop_front().unwrap();
                timer.finished(f, done, &screen);
            }
            let (began, aimed) = if timed { timer.next(can, &screen) } else { (can, None) };
            assert!(began >= can);
            let done = (began + work(n)).max(gpu_free);
            gpu_free = done;
            let shown = screen.next(done).max(screen.after(last_shown, 1));
            last_shown = shown;
            pending.push_back((Frame { began, aimed }, done));
            out.push((shown - began, screen.count(shown).round()));
            // Two finished frames may wait; a third holds the game up until one is shown.
            can = (began + gap(n)).max(shown.checked_sub(HZ60 * 2).unwrap_or(began));
        }
        out
    }

    fn mean(v: &[(Duration, f64)]) -> f64 {
        v.iter().map(|x| x.0.as_secs_f64() * 1000.0).sum::<f64>() / v.len() as f64
    }

    fn refreshes(v: &[(Duration, f64)]) -> f64 {
        v.last().unwrap().1 - v[0].1
    }

    /// Frames of 8 ms on a 60 Hz screen: strict vertical sync lets two finished ones wait, timed
    /// ones reach the screen the margin after they are done, one at every refresh.
    #[test]
    fn a_frame_is_done_just_before_its_refresh() {
        let strict = &play(400, false, |_| ms(8.0), |_| ms(5.0))[100..];
        let timed = &play(400, true, |_| ms(8.0), |_| ms(5.0))[100..];
        assert!(mean(strict) > 33.0, "{}", mean(strict));
        assert!((9.9..10.2).contains(&mean(timed)), "{}", mean(timed));
        assert_eq!(refreshes(timed), 299.0, "none left out");
    }

    /// One frame of 30 ms: a refresh or two go by without a new frame, and soon after nothing
    /// waits behind another any more.
    #[test]
    fn a_hitch_leaves_no_frame_waiting() {
        let v = play(500, true, |n| if n == 200 { ms(30.0) } else { ms(8.0) }, |_| ms(5.0));
        assert!((9.9..10.2).contains(&mean(&v[215..])), "{}", mean(&v[215..]));
        assert!(refreshes(&v[100..]) <= 399.0 + 3.0, "{}", refreshes(&v[100..]));
    }

    /// Uneven frames: planned for the long ones, so nearly none misses its refresh.
    #[test]
    fn uneven_frames_keep_the_screens_rate() {
        let v = &play(900, true, |n| ms(7.0 + (n * 7919 % 50) as f64 / 10.0), |_| ms(6.0))[100..];
        assert!(refreshes(v) <= 799.0 + 1.0, "{}", refreshes(v));
        assert!(mean(v) < 16.0, "{}", mean(v));
    }

    /// Too slow for the screen, one frame every 20 ms: as many frames as strict vertical sync.
    #[test]
    fn slow_frames_come_no_slower_than_with_strict_vertical_sync() {
        for (work, gap) in [(20.0, 20.0), (18.0, 17.5), (26.0, 20.0), (45.0, 40.0)] {
            let strict = refreshes(&play(600, false, |_| ms(work), |_| ms(gap))[100..]);
            let timed = refreshes(&play(600, true, |_| ms(work), |_| ms(gap))[100..]);
            assert!(timed <= strict * 1.02, "{work} {gap}: {timed} against {strict}");
        }
    }

    /// Out of a slow place into a fast one: timed again, with nothing left waiting.
    #[test]
    fn the_timing_comes_back_when_the_game_is_fast_again() {
        let at = |n: usize, slow, fast| if n < 400 { ms(slow) } else { ms(fast) };
        let v = play(900, true, |n| at(n, 22.0, 8.0), |n| at(n, 20.0, 5.0));
        assert!((9.9..10.2).contains(&mean(&v[700..])), "{}", mean(&v[700..]));
    }

    /// Another screen's reading, an old one or a senseless one is not used.
    #[test]
    fn only_the_windows_own_fresh_refresh_counts() {
        let now = Instant::now() + Duration::from_secs(10);
        let s = |period, ago| Screen { at: now.checked_sub(ago).unwrap(), period };
        assert!(usable(&s(HZ60, ms(4.0)), now, Some(60_000)) && usable(&s(HZ60, ms(4.0)), now, Some(59_940)));
        assert!(usable(&s(HZ60, ms(4.0)), now, None));
        assert!(!usable(&s(ms(6.94), ms(4.0)), now, Some(60_000)), "a 144 Hz screen beside the TV");
        assert!(!usable(&s(HZ60, Duration::from_secs(3)), now, Some(60_000)), "stood still");
        assert!(!usable(&s(Duration::ZERO, ms(1.0)), now, None));
    }
}
