use super::symbols::{self, Words};
use std::sync::Arc;

pub(super) fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

// A partial outline may start inside a comment or string. Only replay names
// that also passed the full-file extractor, including its identifier filters.
pub(super) fn sequence(
    source: &str,
    python: bool,
    valid: &Words,
    active: Option<&str>,
) -> Vec<Arc<str>> {
    let mut calls = symbols::names(source, python);
    calls.retain(|word| symbols::has_word(valid, word));
    if let Some(current) = active
        && let Some(index) = calls.iter().position(|word| word.as_ref() == current)
    {
        calls.drain(..=index);
    }
    calls.truncate(4);
    calls
}

#[derive(Default)]
pub(super) struct Follow {
    pub calls: Vec<Arc<str>>,
    cursor: usize,
    due: f32,
}
impl Follow {
    pub fn prepare(&mut self, calls: Vec<Arc<str>>, now: f32) {
        self.calls = calls;
        self.cursor = 0;
        self.due = now + 1.05;
    }
    pub fn take(&mut self, now: f32, valid: &Words) -> Option<Arc<str>> {
        if now < self.due {
            return None;
        }
        while let Some(next) = self.calls.get(self.cursor) {
            self.cursor += 1;
            if symbols::has_word(valid, next) {
                self.due = now + 1.28;
                return Some(next.clone());
            }
        }
        None
    }
}

#[derive(Default)]
pub(super) struct Atmosphere {
    pub still: f32,
    pub idle: f32,
    pub focus: f32,
    pub launch: f32,
    pub current_row: Option<f32>,
    pub tail: Option<f32>,
}
impl Atmosphere {
    pub fn advance(
        &mut self,
        dt: f32,
        typing: bool,
        scrolling: bool,
        cursor: Option<(f32, f32)>,
        moved: bool,
        active: bool,
    ) {
        let dt = dt.clamp(0., 0.24);
        if typing || scrolling || moved || !active {
            self.still = 0.;
        } else {
            self.still += dt;
        }
        let target = smooth((self.still - 4.5) / 5.5);
        self.idle = super::motion::approach(
            self.idle,
            target,
            dt,
            if self.idle > target { 0.32 } else { 1.2 },
        );
        self.focus = super::motion::approach(
            self.focus,
            if typing || scrolling { 1. } else { 0. },
            dt,
            if typing || scrolling { 0.07 } else { 0.65 },
        );
        self.launch = (self.launch + dt / 1.4).min(1.);
        self.current_row = cursor.map(|(_, y)| y);
        if scrolling || cursor.is_none() {
            self.tail = None;
        }
        if let Some(y) = self.current_row {
            self.tail = Some(super::motion::approach(self.tail.unwrap_or(y), y, dt, 0.14));
        }
    }
    pub fn row_gain(&self, cy: f32, cell_height: f32) -> f32 {
        let Some(y) = self.current_row else { return 1. };
        let delta = (cy - y).abs() / cell_height.max(1.);
        let trail = self
            .tail
            .map_or(0., |old| (old - y).abs() / cell_height.max(1.));
        let near = 1. - smooth((delta - 0.45) / (2.1 + 1.2 * self.focus + trail.min(2.)));
        1. - near * (0.36 + self.focus * 0.47)
    }
}

// Prefix sums make the collision cost for a candidate word independent of
// identifier length. A clear route for the whole lifetime earns priority.
#[derive(Default)]
pub(super) struct Coverage {
    sums: Vec<f32>,
    stride: usize,
    height: usize,
}
impl Coverage {
    pub fn update(&mut self, mask: &[f32], width: usize, height: usize) {
        self.stride = width + 1;
        self.height = height;
        self.sums.clear();
        self.sums.resize((height + 1) * self.stride, 0.);
        for row in 0..height {
            let mut total = 0.;
            let prev = row * self.stride;
            for col in 0..width {
                total += mask[row * width + col];
                self.sums[prev + self.stride + col + 1] = total + self.sums[prev + col + 1];
            }
        }
    }
    pub fn cost(&self, x: usize, y: usize, width: usize, height: usize) -> f32 {
        if self.stride == 0 || x >= self.stride || y >= self.height {
            return 0.;
        }
        let right = (x + width).min(self.stride - 1);
        let bottom = (y + height).min(self.height) * self.stride;
        let top = y * self.stride;
        (self.sums[bottom + right] - self.sums[bottom + x] - self.sums[top + right]
            + self.sums[top + x])
            .max(0.)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Path {
    pub row: f32,
    pub age: f32,
    pub life: f32,
    pub pace: f32,
}
impl Path {
    fn linear(self, dt: f32) -> f32 {
        self.row + (self.age + dt - 0.42).max(0.) * self.pace
    }
    pub fn separation(self, other: Self) -> f32 {
        let start = (-self.age).max(-other.age).max(0.);
        let end = (self.life - self.age).min(other.life - other.age);
        if end <= start {
            return f32::INFINITY;
        }
        let gap = |time| self.linear(time) - other.linear(time);
        let mut low = gap(start);
        let mut high = low;
        // The relative position is piecewise linear with two possible corners.
        for time in [
            (0.42 - self.age).clamp(start, end),
            (0.42 - other.age).clamp(start, end),
            end,
        ] {
            let value = gap(time);
            low = low.min(value);
            high = high.max(value);
        }
        low.max(-high).max(0.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crossing_trajectories_and_delayed_entries() {
        let slow = Path {
            row: 9.,
            pace: 0.7,
            age: 0.,
            life: 6.,
        };
        let fast = Path {
            row: 6.,
            pace: 1.6,
            ..slow
        };
        assert_eq!(slow.separation(fast), 0.);
        assert!(slow.separation(Path { age: -8., ..fast }).is_infinite());
        assert!(slow.separation(Path { row: 3., ..slow }) > 5.9);
        assert_eq!(fast.separation(slow), slow.separation(fast));
    }
    #[test]
    fn coverage_matches_visual_footprint() {
        let mut table = Coverage::default();
        let mask = (0..187).map(|i| (i % 5) as f32 * 0.25).collect::<Vec<_>>();
        table.update(&mask, 17, 11);
        for x in 0..17 {
            for y in 0..11 {
                let expected = mask
                    .chunks(17)
                    .skip(y)
                    .take(6)
                    .map(|r| r.iter().skip(x).take(9).sum::<f32>())
                    .sum::<f32>();
                assert_eq!(expected, table.cost(x, y, 9, 6));
            }
        }
    }
    #[test]
    fn replay_skips_deleted_calls_and_stops() {
        let code = "def fwd(x):\n    return torch.mm(encode(x), decode(x)) + finish(x)";
        let words = symbols::sorted_names(code, true);
        let mut follow = Follow::default();
        follow.prepare(sequence(code, true, &words, Some("torch.mm")), 0.);
        assert!(follow.take(0.5, &words).is_none());
        let kept = symbols::sorted_names("decode(x);finish(x)", true);
        assert_eq!(follow.take(1.5, &kept).as_deref(), Some("decode"));
        assert_eq!(follow.take(3., &kept).as_deref(), Some("finish"));
        assert!(follow.take(5., &kept).is_none());
    }
    #[test]
    fn protected_call_names_never_replayed() {
        let code =
            "def test_name():\n    key = password_lookup(x)\n    # bogus(x)\n    return a.b(x)";
        let words = symbols::sorted_names(code, true);
        let calls = sequence(code, true, &words, Some("test_name"));
        assert_eq!(calls.len(), 1);
        assert_eq!(calls.first().map(|value| value.as_ref()), Some("a.b"));
    }
    #[test]
    fn idle_gives_way_to_typing() {
        let mut state = Atmosphere::default();
        for _ in 0..1000 {
            state.advance(0.02, false, false, Some((0., 120.)), false, true);
        }
        assert!(state.idle > 0.99);
        for _ in 0..50 {
            state.advance(0.02, true, false, Some((0., 120.)), true, true);
        }
        assert!(state.idle < 0.05 && state.row_gain(120., 20.) < 0.2);
        assert_eq!(state.row_gain(350., 20.), 1.);
    }
}
