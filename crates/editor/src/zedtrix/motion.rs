use std::time::{Duration, Instant};

// Keep the stored choice independent of the display on which it was made.
pub(super) const DISPLAY_MAX: u16 = 0;
pub(super) const INPUT_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 12);

#[derive(Debug, PartialEq)]
pub(super) enum FramePacing {
    Display,
    Timed(Duration),
}

impl FramePacing {
    pub(super) fn for_rain(fps: u16, typing_priority: bool, quiet: bool) -> Self {
        let rate = match fps {
            _ if typing_priority => return Self::Timed(INPUT_INTERVAL),
            DISPLAY_MAX => return Self::Display,
            12 | 20 | 24 | 30 | 45 | 60 => fps,
            _ => 30,
        };
        let rate = if quiet { rate.min(20) } else { rate };
        Self::Timed(Duration::from_secs_f64(1. / f64::from(rate)))
    }
}

pub(super) fn limited_rate(requested: u16, battery: bool, constrained: bool) -> u16 {
    let limit = if constrained {
        20
    } else if battery {
        30
    } else {
        return requested;
    };
    if requested == DISPLAY_MAX {
        limit
    } else {
        requested.min(limit)
    }
}

// Metal animates the current snapshot at display cadence. The editor only
// updates the code-dependent inputs or resynchronizes the motion integrator.
pub(super) fn snapshot_interval(
    typing: bool,
    transient: bool,
    velocity: f32,
    quiet: bool,
    rate: u16,
) -> Duration {
    if typing {
        return INPUT_INTERVAL;
    }
    let updates = if transient {
        20
    } else if velocity > 1. {
        15
    } else if quiet {
        5
    } else {
        7
    };
    let updates = if rate == DISPLAY_MAX {
        updates
    } else {
        updates.min(rate)
    };
    Duration::from_secs_f64(1. / f64::from(updates))
}

#[derive(Default)]
pub(super) struct WindowFade {
    active: bool,
    phase: f32,
    updated: Option<Instant>,
}

pub(crate) struct RainFrame {
    pub(super) opacity: f32,
    pub(super) transitioning: bool,
}

impl RainFrame {
    pub(super) fn needs_redraw(&self, paused: bool) -> bool {
        self.transitioning || !paused
    }
}

impl WindowFade {
    pub(super) fn frame(&mut self, now: Instant, active: bool) -> Option<RainFrame> {
        // Advance toward the previous target before reversing. A rapid switch
        // then retraces the same curve instead of flashing a fully lit frame.
        if let Some(previous) = self.updated.replace(now) {
            let elapsed = now.saturating_duration_since(previous).as_secs_f32();
            self.phase = if self.active {
                (self.phase + elapsed / 0.36).min(1.)
            } else {
                (self.phase - elapsed / 0.24).max(0.)
            };
        }
        self.active = active;
        if !active && self.phase == 0. {
            return None;
        }
        Some(RainFrame {
            opacity: super::signal::smooth(self.phase),
            transitioning: !active || self.phase < 1.,
        })
    }
}

// Store fall speed in thousandths so a saved value and a fine adjustment
// round-trip exactly. The two independent character clocks use hundredths.
pub(super) const NORMAL_SPEED: u16 = 1_000;
pub(super) const MAX_SPEED: u16 = 3 * NORMAL_SPEED;

pub(super) fn from_hundredths(rate: u16) -> u16 {
    rate.saturating_mul(10).clamp(1, MAX_SPEED)
}

pub(super) fn nudge(speed: u16, amount: i16) -> u16 {
    speed.saturating_add_signed(amount).clamp(1, MAX_SPEED)
}

pub(super) fn speed_at(fraction: f32) -> u16 {
    (f32::from(MAX_SPEED).powf(fraction.clamp(0., 1.)).round() as u16).clamp(1, MAX_SPEED)
}

pub(super) fn position(speed: u16) -> f32 {
    f32::from(speed.clamp(1, MAX_SPEED)).ln() / f32::from(MAX_SPEED).ln()
}

pub(super) fn fall_pace(speed: u16) -> String {
    if speed.is_multiple_of(10) {
        pace(speed / 10)
    } else {
        format!("{}.{:03}×", speed / NORMAL_SPEED, speed % NORMAL_SPEED)
    }
}

pub(super) fn pace(rate: u16) -> String {
    format!("{}.{:02}×", rate / 100, rate % 100)
}

pub(super) fn approach(now: f32, target: f32, dt: f32, seconds: f32) -> f32 {
    now + (target - now) * (1. - (-dt / seconds).exp())
}

#[derive(Default)]
pub(super) struct Motion {
    pub flow: f64,
    pub spread: f64,
    pub flip: f32,
    pub clock: f32,
    pub velocity: f32,
    pub activity: f32,
    pub focus: f32,
    pub calm: f32,
    pub selection: f32,
    pub wake: Option<(f32, f32, f32)>,
    pub previous: Option<(f32, f32)>,
    pub saved: Option<f32>,
    pub trace: Option<(f32, f32)>,
}
pub(super) struct Step {
    pub dt: f32,
    pub speed: u16,
    pub depth: u16,
    pub flicker: u16,
    pub adaptive: bool,
    pub relaxation: u16,
    pub typing: bool,
    pub scrolling: bool,
    pub selected: bool,
    pub occupied: f32,
    pub cursor: Option<(f32, f32)>,
    pub awake: bool,
}
impl Motion {
    pub fn advance(&mut self, input: Step) {
        let dt = input.dt.clamp(0., 0.24);
        if input.typing {
            self.activity = 1.;
        }
        if input.scrolling {
            self.activity = self.activity.max(0.86);
            self.wake = None;
        }
        if let (Some((x, y)), Some((old_x, old_y))) = (input.cursor, self.previous)
            && !input.scrolling
            && !input.typing
            && ((old_x - x).abs() > 78. || (old_y - y).abs() > 26.)
        {
            self.wake = Some((x, y, self.clock));
        }
        if self.wake.is_some_and(|(_, _, at)| self.clock - at > 1.2) {
            self.wake = None;
        }
        self.previous = input.cursor;
        self.activity *= (-dt / 0.85).exp();
        self.clock += dt;
        self.selection = approach(
            self.selection,
            if input.selected { 1. } else { 0. },
            dt,
            0.13,
        );
        self.focus = approach(self.focus, input.occupied.clamp(0., 1.), dt, 0.35);
        let desired = if input.adaptive {
            (0.58 * self.activity
                + 0.37 * self.selection
                + 0.31 * self.focus
                + if input.awake { 0. } else { 0.5_f32 })
            .min(0.83)
                * (input.relaxation.min(100) as f32 / 100.)
        } else {
            0.
        };
        self.calm = approach(
            self.calm,
            desired,
            dt,
            if desired > self.calm { 0.084 } else { 0.54 },
        );
        let target =
            f32::from(input.speed.clamp(1, MAX_SPEED)) / f32::from(NORMAL_SPEED) * (1. - self.calm);
        self.velocity = if self.velocity == 0. {
            target
        } else {
            approach(self.velocity, target, dt, 0.23)
        };
        // Integrate the lane spread separately. Changing depth must not move
        // a column retroactively by the whole time the window has been open.
        let distance = f64::from(dt * self.velocity);
        self.flow += distance;
        self.spread += distance * f64::from(input.depth.min(100)) * 0.01;
        self.flip += dt * input.flicker.min(300) as f32 * 0.01 * (1. - 0.65 * self.calm);
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Region {
    pub top: f32,
    pub bottom: f32,
}
impl Region {
    pub fn distance(self, y: f32) -> f32 {
        (self.top - y).max(y - self.bottom).max(0.)
    }
}
pub(crate) struct EchoTarget {
    pub range: std::ops::Range<usize>,
    pub y: f32,
    pub selected: bool,
}

// These values come from layout. Tracking both selection ends also catches
// range changes that leave the cursor on the same cell.
#[derive(Default, Clone, Copy, PartialEq)]
pub(crate) struct ViewState {
    pub edits: usize,
    pub scroll: (f32, f32),
    pub cursor: Option<(f32, f32)>,
    pub selection: Option<[u32; 4]>,
    pub viewport: [f32; 4],
    pub matches: Option<(usize, u32, u32)>,
}

impl ViewState {
    pub(super) fn changes(self, previous: Option<Self>) -> (bool, bool, bool) {
        let Some(previous) = previous else {
            return (true, false, false);
        };
        (
            self != previous,
            self.edits != previous.edits,
            self.scroll != previous.scroll,
        )
    }
}

#[derive(Default)]
pub(crate) struct ContextMap {
    pub selection_range: Option<[u32; 4]>,
    pub matches: Option<(usize, u32, u32)>,
    pub cursor: Option<(f32, f32)>,
    pub scroll: (f32, f32),
    pub scope: Option<Region>,
    pub selection: Option<Region>,
    pub diagnostics: Vec<(f32, bool)>,
    pub highlights: Vec<f32>,
    pub echo_target: Option<EchoTarget>,
}
#[derive(Clone, Copy, Default)]
pub(super) struct Edge {
    pub x: f32,
    pub accent: u8,
}
pub(crate) fn classify(line: &str) -> u8 {
    let token = line
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or("");
    match token {
        "fn" | "def" | "func" | "class" | "function" | "async" | "impl" | "struct" | "trait"
        | "enum" | "pub" | "interface" | "type" => 1,
        "for" | "loop" | "while" | "switch" | "if" | "elif" | "match" | "case" | "else" | "try"
        | "catch" => 2,
        "return" | "yield" | "break" | "continue" | "throw" | "raise" | "await" => 3,
        "import" | "use" | "include" | "from" | "export" | "mod" | "package" => 4,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_is_activity_without_an_edit_or_scroll() {
        let resting = ViewState::default();
        assert_eq!(resting.changes(None), (true, false, false));
        for moved in [
            ViewState {
                cursor: Some((32., 12.)),
                ..resting
            },
            ViewState {
                selection: Some([4, 5, 4, 8]),
                ..resting
            },
            ViewState {
                matches: Some((5, 4, 8)),
                ..resting
            },
            ViewState {
                viewport: [0., 0., 150., 340.],
                ..resting
            },
        ] {
            assert_eq!(moved.changes(Some(resting)), (true, false, false));
            assert_eq!(moved.changes(Some(moved)), (false, false, false));
            assert_eq!(resting.changes(Some(moved)), (true, false, false));
        }
        let selected = ViewState {
            selection: Some([4, 5, 4, 8]),
            ..resting
        };
        let extended = ViewState {
            selection: Some([4, 3, 4, 8]),
            ..selected
        };
        assert_eq!(extended.changes(Some(selected)), (true, false, false));
        let edited = ViewState {
            edits: 1,
            ..resting
        };
        assert_eq!(edited.changes(Some(resting)), (true, true, false));
        let scrolled = ViewState {
            scroll: (0., 3.),
            ..resting
        };
        assert_eq!(scrolled.changes(Some(resting)), (true, false, true));
        assert_eq!(scrolled.changes(Some(edited)), (true, true, true));
    }

    #[test]
    fn power_limits_only_lower_the_requested_rate() {
        for (requested, battery, low_power) in [
            (DISPLAY_MAX, 30, 20),
            (12, 12, 12),
            (24, 24, 20),
            (30, 30, 20),
            (45, 30, 20),
            (60, 30, 20),
        ] {
            assert_eq!(limited_rate(requested, false, false), requested);
            assert_eq!(limited_rate(requested, true, false), battery);
            for unplugged in [true, false] {
                assert_eq!(limited_rate(requested, unplugged, true), low_power);
            }
        }
        assert_eq!(
            FramePacing::for_rain(20, false, false),
            FramePacing::Timed(Duration::from_millis(50))
        );
    }

    #[test]
    fn gpu_snapshots_are_independent_from_display_refresh() {
        for rate in [DISPLAY_MAX, 12, 20, 24, 30, 45, 60] {
            let typing = snapshot_interval(true, true, 1.4, false, rate);
            let slow = snapshot_interval(false, false, 0.001, true, rate);
            let launch = snapshot_interval(false, true, 0.001, false, rate);
            assert_eq!(slow, Duration::from_millis(200));
            assert_eq!(typing, Duration::from_secs_f64(1. / 12.));
            assert!(launch <= typing);
            if rate != DISPLAY_MAX {
                assert!(launch >= Duration::from_secs_f64(1. / f64::from(rate)));
            }
        }
    }

    #[test]
    fn display_max_uses_the_display_clock_even_at_slow_speeds() {
        for quiet in [false, true] {
            assert_eq!(
                FramePacing::for_rain(DISPLAY_MAX, false, quiet),
                FramePacing::Display
            );
            assert_eq!(
                FramePacing::for_rain(DISPLAY_MAX, true, quiet),
                FramePacing::Timed(Duration::from_secs_f64(1. / 12.))
            );
        }
    }

    #[test]
    fn saved_frame_limits_and_adaptive_timing_still_apply() {
        for rate in [12, 24, 30, 45, 60] {
            for (typing, quiet, expected) in [
                (false, false, rate),
                (false, true, rate.min(20)),
                (true, false, 12),
            ] {
                assert_eq!(
                    FramePacing::for_rain(rate, typing, quiet),
                    FramePacing::Timed(Duration::from_secs_f64(1. / f64::from(expected)))
                );
            }
        }
    }

    #[test]
    fn unfocused_windows_sleep_until_activated() {
        let mut fade = WindowFade::default();
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        assert!(fade.frame(start, false).is_none());
        assert!(
            fade.frame(at(100), true)
                .is_some_and(|f| f.opacity == 0. && f.needs_redraw(true))
        );
        assert!(
            fade.frame(at(280), true)
                .is_some_and(|f| (f.opacity - 0.5).abs() < 0.001)
        );
        assert!(
            fade.frame(at(461), true)
                .is_some_and(|f| f.opacity == 1. && !f.needs_redraw(true) && f.needs_redraw(false))
        );
        assert!(
            fade.frame(at(500), false)
                .is_some_and(|f| f.opacity == 1. && f.needs_redraw(true))
        );
        assert!(
            fade.frame(at(620), false)
                .is_some_and(|f| (f.opacity - 0.5).abs() < 0.001)
        );
        assert!(fade.frame(at(741), false).is_none());
        assert!(fade.frame(at(60_000), false).is_none());
        assert!(
            fade.frame(at(60_100), true)
                .is_some_and(|f| f.opacity == 0.)
        );
        assert!(
            fade.frame(at(60_500), true)
                .is_some_and(|f| f.opacity == 1.)
        );
    }

    #[test]
    fn rapid_switches_reverse_smoothly_and_windows_are_independent() {
        let mut first = WindowFade::default();
        let mut second = WindowFade::default();
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        assert!(first.frame(start, true).is_some());
        assert!(first.frame(at(400), false).is_some());
        assert!(second.frame(at(400), true).is_some());
        let before = first.frame(at(460), false).map(|f| f.opacity);
        assert!(before.is_some_and(|v| v > 0.8 && v < 0.9));
        assert_eq!(first.frame(at(460), true).map(|f| f.opacity), before);
        assert!(
            second
                .frame(at(460), false)
                .is_some_and(|f| f.opacity < 0.1)
        );
        assert!(second.frame(at(501), false).is_none());
        assert!(first.frame(at(560), true).is_some_and(|f| f.opacity == 1.));
    }

    #[test]
    fn track_round_trips_every_speed() {
        for n in 1..=MAX_SPEED {
            assert_eq!(speed_at(position(n)), n);
        }
        assert_eq!(speed_at(-0.01), 1);
        assert_eq!(speed_at(1.4), 3_000);
        assert!((0.28..0.30).contains(&position(10)));
        assert!((0.56..0.59).contains(&position(100)));
        assert_eq!(fall_pace(1), "0.001×");
        assert_eq!(fall_pace(9), "0.009×");
        assert_eq!(fall_pace(10), "0.01×");
        assert_eq!(fall_pace(1012), "1.012×");
        assert_eq!(fall_pace(NORMAL_SPEED), "1.00×");
        assert_eq!(fall_pace(MAX_SPEED), "3.00×");
        assert_eq!(pace(1), "0.01×");
    }
    #[test]
    fn existing_speeds_keep_their_value_and_nudges_stop_at_the_ends() {
        for old in 1..=300 {
            assert_eq!(fall_pace(from_hundredths(old)), pace(old));
        }
        assert_eq!(nudge(10, -1), 9);
        assert_eq!(nudge(9, 1), 10);
        assert_eq!(nudge(10, -100), 1);
        assert_eq!(nudge(2999, 10), MAX_SPEED);
    }
    fn step() -> Step {
        Step {
            dt: 1. / 60.,
            speed: 1,
            depth: 70,
            flicker: 100,
            adaptive: true,
            relaxation: 100,
            typing: false,
            scrolling: false,
            selected: false,
            occupied: 0.,
            cursor: None,
            awake: true,
        }
    }
    #[test]
    fn drift_is_independent() {
        let mut m = Motion::default();
        for _ in 0..600 {
            m.advance(step());
        }
        assert!((m.flow - 0.010).abs() < 0.00001 && (m.flip - 10.).abs() < 0.001);
        let at = m.flow;
        m.advance(Step {
            dt: 0.,
            speed: 2300,
            ..step()
        });
        assert_eq!(m.flow, at);
    }
    #[test]
    fn typing_slows_then_recovers() {
        let mut m = Motion::default();
        for _ in 0..120 {
            m.advance(Step {
                typing: true,
                speed: NORMAL_SPEED,
                ..step()
            });
        }
        assert!(m.velocity < 0.5);
        let t = m.flow;
        for _ in 0..480 {
            m.advance(Step {
                speed: NORMAL_SPEED,
                ..step()
            });
        }
        assert!(m.velocity > 0.99 && m.flow > t);
    }
    #[test]
    fn scroll_wont_launch_cursor_ripple() {
        let mut m = Motion::default();
        m.advance(Step {
            cursor: Some((40., 40.)),
            ..step()
        });
        m.advance(Step {
            scrolling: true,
            cursor: Some((40., 540.)),
            ..step()
        });
        assert!(m.wake.is_none());
        m.advance(Step {
            cursor: Some((600., 640.)),
            ..step()
        });
        assert!(m.wake.is_some());
    }
    #[test]
    fn slow_after_storm_retains_subpixel_motion() {
        let mut m = Motion {
            flow: 86400.,
            spread: 43200.,
            ..Default::default()
        };
        m.advance(Step { depth: 0, ..step() });
        assert!(m.flow > 86400. && m.flow < 86400.001);
        assert_eq!(m.spread, 43200.);
        let before = m.flow;
        m.advance(Step {
            depth: 100,
            ..step()
        });
        assert!((m.flow - before - (m.spread - 43200.)).abs() < 0.00001);
    }
    #[test]
    fn selection_and_occupancy_are_optional() {
        let mut m = Motion::default();
        for _ in 0..300 {
            m.advance(Step {
                speed: NORMAL_SPEED,
                selected: true,
                occupied: 0.8,
                flicker: 0,
                ..step()
            });
        }
        assert!(m.velocity < 0.45 && m.flip == 0.);
        for _ in 0..360 {
            m.advance(Step {
                speed: NORMAL_SPEED,
                selected: true,
                occupied: 0.8,
                adaptive: false,
                ..step()
            });
        }
        assert!(m.velocity > 0.99);
    }
    #[test]
    fn syntax_edges() {
        assert_eq!(classify("async def train(seq):"), 1);
        assert_eq!(classify("match value {"), 2);
        assert_eq!(classify("return torch.bmm(q,k)"), 3);
        assert_eq!(classify("from torch import nn"), 4);
        assert_eq!(classify("# def hidden()"), 0);
    }
}
