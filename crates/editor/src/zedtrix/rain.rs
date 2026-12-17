use super::echo::Kind;
use super::motion::{ContextMap, Edge};
use super::signal::{Coverage, Path, smooth};
use super::symbols;
use super::{Library, Page, Preferences, Span};
use gpui::{
    Bounds, BoxShadow, FontId, GlyphId, Hsla, Pixels, TextRun, Window, font, point, px, rgb, size,
};
use std::{sync::Arc, time::Instant};
use util::ResultExt as _;
#[cfg(target_os = "macos")]
use {
    gpui_apple::rain::{self as metal, Layer, Mask},
    std::rc::Rc,
};

const CHARACTERS: &str = "0110101010100123456789876543210ﾊﾐﾋｰｳｼﾅﾓﾆｻﾜﾂｵﾘｱﾎﾃﾏｹﾒｴｶｷﾑﾕﾗｾﾈｽﾀﾇｲﾁﾄﾉﾌﾚｺﾏﾔﾖﾙﾝｸｿﾛﾍﾘｦﾃﾒﾖｾｷｼｱﾎ+/=*%:{}><[]ABCDEFabcdefZXY0123456789";
const EXTRA: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_.()!&|^~?#$@;-";
pub(super) const TONES: [[u32; 9]; 8] = [
    [
        0x07994a, 0x00dd60, 0x28f67b, 0x86ffb0, 0xe0fff0, 0x73ffab, 0xb7ffdb, 0x18ff79, 0x87fff2,
    ],
    [
        0x126793, 0x16b9ef, 0x44daff, 0x99eeff, 0xe6fbff, 0x79eaff, 0xb6faff, 0x28ccff, 0xb0edff,
    ],
    [
        0x97501a, 0xe7871a, 0xffb635, 0xffda8a, 0xfff8df, 0xffcf64, 0xffedbb, 0xffab0e, 0xffeb8b,
    ],
    [
        0x6942aa, 0x9e6aff, 0xc598ff, 0xe1beff, 0xf9eaff, 0xe4aaff, 0xf5ccff, 0xc373ff, 0xffafd9,
    ],
    [
        0x087f6b, 0x00d99c, 0x28ffe8, 0x8efff8, 0xeafffb, 0x59ffa9, 0xa9ffcf, 0x11ffc3, 0xcaffa1,
    ],
    [
        0xa82f35, 0xf7633b, 0xff9951, 0xffce7d, 0xfff8db, 0xffaf7e, 0xffdcaa, 0xff6741, 0xffefa2,
    ],
    [
        0x72858a, 0xb1c5cc, 0xcde5e9, 0xe0f7ff, 0xffffff, 0xe4edff, 0xffffff, 0xb3ecff, 0xe2ffff,
    ],
    [
        0x26608b, 0x14cbba, 0x54fcc4, 0xadfff9, 0xfbffff, 0xaaeaff, 0xe2fff2, 0x68ffdd, 0xdcbdff,
    ],
];
const KANA: &str = "ﾊﾐﾋｰｳｼﾅﾓﾆｻﾜﾂｵﾘｱﾎﾃﾏｹﾒｴｶｷﾑﾕﾗｾﾈｽﾀﾇｲﾁﾄﾉﾌﾚｺﾏﾔﾖﾙﾝｸｿﾛﾍﾘｦﾃﾒﾖｾｷｼｱﾎ";
fn sprite_index(ch: char) -> usize {
    let code = ch as usize;
    if code < 128 {
        code
    } else if (0xff60..0xffa0).contains(&code) {
        128 + code - 0xff60
    } else {
        0
    }
}
fn alpha(mut color: Hsla, opacity: f32) -> Hsla {
    color.a = opacity.clamp(0., 1.);
    color
}

fn hash(seed: u32) -> u32 {
    let n = seed.wrapping_add(12345);
    let n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    let n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
    n ^ (n >> 16)
}
fn random(seed: u32) -> f32 {
    (hash(seed) >> 8) as f32 / 16_777_216.
}
fn ink(color: u32, a: f32) -> Hsla {
    let mut c: Hsla = rgb(color).into();
    c.a = a.clamp(0., 1.);
    c
}

#[derive(Clone, Copy)]
struct Sprite {
    font: FontId,
    id: GlyphId,
    dx: f32,
    dy: f32,
}
#[derive(Default)]
pub(super) struct Atlas {
    #[cfg(target_os = "macos")]
    texture: Option<(u16, f32, Rc<metal::Atlas>)>,
    size: u16,
    letters: Vec<char>,
    alphabet: Option<u16>,
    glyphs: Vec<[Option<Sprite>; 2]>,
}
impl Atlas {
    fn prepare(&mut self, size: u16, alphabet: u16, window: &Window) {
        if self.alphabet != Some(alphabet) {
            self.alphabet = Some(alphabet);
            self.letters = match alphabet {
                1 => KANA,
                2 => "01",
                3 => "0123456789ABCDEF",
                _ => CHARACTERS,
            }
            .chars()
            .collect();
        }
        if self.size == size {
            return;
        }
        self.size = size;
        self.glyphs.clear();
        self.glyphs.resize(192, [None; 2]);
        let height = px(size as f32);
        for ch in CHARACTERS.chars().chain(EXTRA.chars()) {
            for bold in [false, true] {
                if self.glyphs[sprite_index(ch)][bold as usize].is_some()
                    || (bold && !ch.is_ascii())
                {
                    continue;
                }
                let family = font("Menlo");
                let text = ch.to_string();
                let run = TextRun {
                    len: text.len(),
                    font: if bold { family.bold() } else { family },
                    color: ink(0xffffff, 1.),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window.text_system().layout_line(text, height, &[run], None);
                if let Some(run) = line.runs.first()
                    && let Some(glyph) = run.glyphs.first()
                {
                    self.glyphs[sprite_index(ch)][bold as usize] = Some(Sprite {
                        font: run.font_id,
                        id: glyph.id,
                        dx: f32::from(line.width) * 0.5,
                        dy: f32::from(line.ascent - line.descent) * 0.5,
                    });
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    fn texture(&mut self, window: &Window) -> anyhow::Result<Rc<metal::Atlas>> {
        let scale = window.scale_factor();
        if let Some((size, old_scale, atlas)) = &self.texture
            && *size == self.size
            && *old_scale == scale
        {
            return Ok(atlas.clone());
        }
        // A transparent one-pixel gutter keeps linear filtering inside the tile.
        let tile = (self.size as f32 * scale * 1.6).ceil() as usize + 6;
        anyhow::ensure!((8..=256).contains(&tile), "unsupported rain glyph scale");
        let side = tile * 20;
        let mut pixels = vec![0; side * side];
        let mut metrics = vec![[0.; 4]; 384];
        for (code, variants) in self.glyphs.iter().enumerate() {
            for (weight, sprite) in variants.iter().enumerate() {
                let Some(sprite) = sprite else { continue };
                let id = code + weight * 192;
                let (bounds, bitmap) = window.text_system().rasterize_mask(
                    sprite.font,
                    sprite.id,
                    px(self.size as f32),
                    scale,
                )?;
                let width = i32::from(bounds.size.width) as usize;
                let height = i32::from(bounds.size.height) as usize;
                anyhow::ensure!(
                    width > 0
                        && width <= tile - 2
                        && height <= tile - 2
                        && bitmap.len() == width * height,
                    "invalid rain glyph size"
                );
                let first = (id / 20 * tile + 1) * side + (id % 20) * tile + 1;
                for (row, bytes) in bitmap.chunks_exact(width).enumerate() {
                    let start = first + row * side;
                    pixels[start..start + width].copy_from_slice(bytes);
                }
                metrics[id] = [
                    i32::from(bounds.origin.x) as f32 - sprite.dx * scale,
                    i32::from(bounds.origin.y) as f32 + sprite.dy * scale,
                    width as f32,
                    height as f32,
                ];
            }
        }
        let texture = Rc::new(metal::Atlas::new(side, pixels, metrics));
        self.texture = Some((self.size, scale, texture.clone()));
        Ok(texture)
    }
    fn paint(&self, window: &mut Window, ch: char, x: f32, y: f32, color: Hsla, bold: bool) {
        if color.a < 0.012 {
            return;
        }
        if let Some(g) = self.glyphs[sprite_index(ch)][bold as usize] {
            let origin = point(px((x - g.dx).round()), px(y + g.dy));
            window
                .paint_glyph(origin, g.font, g.id, px(self.size as f32), color)
                .log_err();
        }
    }
    fn glow(&self, window: &mut Window, x: f32, y: f32, w: f32, alpha: f32, color: u32) {
        if alpha < 0.028 {
            return;
        }
        let h = self.size as f32 * 0.73;
        let area = Bounds::new(point(px(x - w * 0.5), px(y - h * 0.5)), size(px(w), px(h)));
        window.paint_drop_shadows(
            area,
            px(h * 0.4).into(),
            &[BoxShadow::new(px(0.), px(0.), ink(color, alpha)).blur_radius(px(h * 0.85))],
        );
    }
}
#[derive(Default)]
pub(super) struct Field {
    phrases: Vec<Phrase>,
    echoes: Vec<Phrase>,
    pulses: Vec<[f32; 2]>,
    cover: Vec<f32>,
    #[cfg(target_os = "macos")]
    gpu_cover: Option<Rc<Mask>>,
    pub(super) accelerated: bool,
    coverage: Coverage,
    coverage_dirty: bool,
    quiet: bool,
    retry_at: f32,
    guides: Vec<f32>,

    edges: Vec<Edge>,
    rows: Vec<RowStyle>,
    spans: Vec<Span>,
    cell: (f32, f32),
    interference: Vec<f32>,
    grid: (usize, usize),
    epoch: Option<Instant>,
    counter: u32,
    last_word: Option<u64>,
    last_spark: f32,
    project_enabled: bool,
}
#[derive(Default, Clone, Copy)]
struct RowStyle {
    inside: f32,
    outside: f32,
    signal: f32,
    diagnostic: i8,
    sweep: f32,
    bend: f32,
    accent_offset: f32,
}
struct Phrase {
    name: Arc<str>,
    start: usize,
    y: f32,
    born: f32,
    life: f32,
    pace: f32,
    special: bool,
    kind: Option<Kind>,
    phase: u32,
}
impl Phrase {
    fn width(&self) -> usize {
        self.name.len() + if self.kind.is_some() { 0 } else { 2 }
    }
    fn age(&self, time: f32, clock: f32) -> f32 {
        (if self.kind.is_some() { clock } else { time }) - self.born
    }
    fn path(&self, time: f32, clock: f32) -> Path {
        Path {
            row: self.y,
            age: self.age(time, clock),
            life: self.life,
            pace: self.pace,
        }
    }
    fn row(&self, age: f32) -> f32 {
        let motion = (age - 0.42).max(0.) * self.pace;
        let fraction = motion.fract();
        self.y + motion.floor() + 0.24 * fraction + 0.76 * smooth((fraction - 0.23) / 0.77)
    }
}
impl Field {
    pub(super) fn clear_echoes(&mut self) {
        self.echoes.clear();
        self.pulses.clear();
    }
    pub(super) fn clear_words(&mut self) {
        self.phrases.clear();
        self.echoes.clear();
        self.last_word = None;
        self.retry_at = 0.;
        self.epoch = None;
    }
    fn choose(
        &mut self,
        page: &Page,
        lib: &Library,
        prefs: Preferences,
        cols: usize,
        index: usize,
    ) -> Option<Arc<str>> {
        let fits = |name: &Arc<str>| {
            name.len() + 4 <= cols
                && (symbols::has_word(&page.words, name)
                    || (prefs.project && lib.catalog.contains(name)))
        };

        for trial in 0..32 {
            let seed = self
                .counter
                .wrapping_mul(71)
                .wrapping_add((trial + index * 37) as u32);
            let roll = hash(seed) % 12;
            let pool = if !prefs.project
                || (roll < 5 && !page.words.is_empty())
                || lib.catalog.pool.is_empty()
            {
                &page.words
            } else {
                &lib.catalog.pool
            };
            let item = if trial == 0 && (index == 0 || roll == 0) && page.active.is_some() {
                page.active.as_ref()
            } else if trial < 4 && prefs.project && roll < 3 && !lib.recent.is_empty() {
                lib.recent.get(hash(seed + 134) as usize % lib.recent.len())
            } else {
                pool.get(hash(seed + 57) as usize % pool.len().max(1))
            };
            if let Some(word) = item.filter(|w| fits(w))
                && !self.phrases.iter().any(|p| p.name == *word)
            {
                return Some(word.clone());
            }
        }
        None
    }
    // The placement table is only needed when a new name or echo is
    // actually placed. Scrolling can invalidate it on every single frame.
    fn prepare_coverage(&mut self) {
        if self.coverage_dirty {
            self.coverage.update(&self.cover, self.grid.0, self.grid.1);
            self.coverage_dirty = false;
        }
    }
    fn arrange(
        &mut self,
        page: &Page,
        lib: &Library,
        s: Preferences,
        show: bool,
        busy: bool,
        t: f32,
        context: &ContextMap,
    ) {
        let (cols, rows) = self.grid;
        if self.project_enabled != s.project {
            self.phrases.clear();
            self.project_enabled = s.project;
        }
        if !show || cols < 8 || rows < 4 {
            self.phrases.clear();
            return;
        }
        self.phrases.retain(|phrase| {
            t - phrase.born < phrase.life
                && (symbols::has_word(&page.words, &phrase.name)
                    || (s.project && lib.catalog.contains(&phrase.name)))
        });
        if page.words.is_empty() && (!s.project || lib.catalog.pool.is_empty()) {
            return;
        }
        let count = ((cols * rows) as f32
            * (0.42 + s.density as f32 / 150.)
            * s.name_density.clamp(10, 200) as f32
            / 58000.)
            .round()
            .clamp(1., 24.) as usize;
        if self.phrases.len() > count + 2 {
            self.phrases.truncate(count + 2);
        }
        let hot = if self.last_word.is_none() || t - self.last_spark > 0.52 {
            page.fresh.iter().rev().find(|(word, at)| {
                self.last_word.is_none_or(|last| *at > last) && word.len() + 4 <= cols
            })
        } else {
            None
        };
        if let Some((word, at)) = hot {
            self.last_word = Some(*at);
            self.last_spark = t;
            self.phrases.retain(|p| p.name != *word);
            while self.phrases.iter().filter(|p| p.special).count() >= 3 {
                if let Some(n) = self.phrases.iter().position(|p| p.special) {
                    self.phrases.remove(n);
                } else {
                    break;
                }
            }
        }
        if hot.is_none() && t < self.retry_at {
            return;
        }
        let initial = self.epoch.is_none();
        if busy && initial && hot.is_none() {
            return;
        }
        self.epoch.get_or_insert_with(Instant::now);
        let mut needed = count
            .saturating_sub(self.phrases.len())
            .max(usize::from(hot.is_some()));
        if busy {
            // Keep recently added words live during long bursts without
            // running the full placement search on the input frame.
            needed = needed.min(1);
            self.retry_at = t + 0.18;
        }
        for i in 0..needed {
            let special = hot.is_some() && i == 0;
            let choice = if special {
                hot.map(|(name, _)| name.clone())
            } else {
                self.choose(page, lib, s, cols, self.phrases.len())
            };
            let Some(word) = choice else {
                self.counter = self.counter.wrapping_add(1);
                self.retry_at = t + 0.24;
                break;
            };
            self.counter = self.counter.wrapping_add(1);
            let seed = hash(self.counter).wrapping_rem(1_000_000);
            let length = word.len() + 2;
            let pace = if special {
                0.76 + random(seed + 8) * 0.32
            } else {
                0.88 + random(seed + 8) * 0.67
            };
            let life = if special {
                6.2
            } else {
                4.9 + random(seed + 10) * 1.6
            };
            let age = if initial && !special {
                1.3 + random(seed + 70) * 2.15
            } else {
                -(i as f32 * 0.34)
            };
            let travel = (pace * life).ceil() as usize;
            let mut best = None;
            let mut quality = f32::NEG_INFINITY;
            self.prepare_coverage();
            let candidates = if busy { 12 } else { 64 };
            for candidate in 0..candidates {
                let k = seed + candidate * 241;
                let x = 1 + hash(k) as usize % (cols - length - 1);
                let high = rows.saturating_sub(travel + 2).max(1);
                let mut y = 1 + hash(k + 1) as usize % high;
                let mut x = x;
                if special
                    && s.call_trace
                    && candidate < 12
                    && let Some((_, cy)) = context.cursor
                {
                    y = ((cy / self.cell.1) as usize + candidate as usize % 4)
                        .saturating_sub(2)
                        .clamp(1, high);
                    if let Some(edge) = self.edges.get(y) {
                        x = (edge.x as usize + 3 + candidate as usize / 4)
                            .min(cols - length - 1)
                            .max(1);
                    }
                }
                let mut score = random(k + 2) * 0.8;
                if special
                    && s.call_trace
                    && let Some((_, cy)) = context.cursor
                {
                    let goal = (cy / self.cell.1).min(rows as f32 - 3.);
                    score -= (goal - y as f32 - 1.7).abs() * 0.43;
                    if let Some(edge) = self.edges.get(y) {
                        score -= (x as f32 - edge.x - 6.).abs() * 0.042;
                    }
                }
                let covered = self.coverage.cost(x, y, length, travel + 1);
                score -= 0.47 * covered;
                score -= 0.96 * self.coverage.cost(x, y, length, 3);
                if let Some(region) = context.selection {
                    let mid = (y as f32 + 2.) * self.cell.1;
                    score -= 3. * (1. - smooth(region.distance(mid) / (self.cell.1 * 2.)));
                }
                let path = Path {
                    row: y as f32,
                    age,
                    life,
                    pace,
                };
                let mut collisions = 0;
                for other in &self.phrases {
                    if other.start + other.name.len() + 5 <= x || x + length + 3 <= other.start {
                        continue;
                    }
                    let other_path = Path {
                        row: other.y,
                        age: t - other.born,
                        life: other.life,
                        pace: other.pace,
                    };
                    let gap = path.separation(other_path);
                    if gap < 2.35 {
                        collisions += 1;
                    }
                    score -= 6. / (0.4 + gap);
                }
                if collisions > 0 {
                    if !special {
                        continue;
                    }
                    score -= 250. * collisions as f32;
                }
                if score > quality {
                    best = Some((x, y));
                    quality = score
                }
            }
            if let Some((x, y)) = best {
                if special && quality < -220. {
                    let path = Path {
                        row: y as f32,
                        age,
                        life,
                        pace,
                    };
                    self.phrases.retain(|other| {
                        other.start + other.name.len() + 5 <= x
                            || x + length + 3 <= other.start
                            || path.separation(Path {
                                row: other.y,
                                age: t - other.born,
                                life: other.life,
                                pace: other.pace,
                            }) >= 2.35
                    });
                }
                self.phrases.push(Phrase {
                    phase: seed,
                    name: word,
                    start: x,
                    y: y as f32,
                    born: t - age,
                    life,
                    pace,
                    special,
                    kind: None,
                });
            } else {
                self.retry_at = t + 0.20;
                break;
            }
        }
    }
    fn place_echoes(&mut self, page: &Page, s: Preferences, show: bool) {
        let (cols, rows) = self.grid;
        let now = page.motion.clock;
        let active = &page.echoes.live;
        if !show || !s.word_echoes || active.is_empty() || rows < 5 {
            self.echoes.clear();
            return;
        }
        self.echoes.retain_mut(|phrase| {
            if let Some(event) = active.iter().find(|event| event.serial == phrase.phase) {
                phrase.life = event.until - event.born;
                true
            } else {
                false
            }
        });
        for event in active {
            if self
                .echoes
                .iter()
                .any(|phrase| phrase.phase == event.serial)
            {
                continue;
            }
            let kind = event.site.kind;
            let width = event.text.len()
                + if matches!(kind, Kind::Selection | Kind::Match) {
                    2
                } else {
                    0
                };
            if width + 4 > cols {
                continue;
            }
            let pace = match kind {
                Kind::Selection => 0.,
                Kind::Completion => 1.32,
                Kind::Typed => 0.92,
                Kind::Match => 0.56,
            };
            let life = event.until - event.born;
            let travel = (pace * life).ceil() as usize;
            let last_row = rows.saturating_sub(2 + travel).max(1);
            let last_col = cols - width - 2;
            let center = ((event.y / self.cell.1).max(0.) as usize).min(rows - 1);
            let mut best = None;
            let mut best_cost = f32::INFINITY;
            self.prepare_coverage();
            // Place once on the grid. Favor negative space just beyond the code
            // and score the full falling path so the text stays legible.
            for offset in [0isize, -2, 2, -4, 4, -6, 6, -9, 9, -13, 13] {
                let y = center.saturating_add_signed(offset).clamp(1, last_row);
                let edge = (self.edges[y].x.ceil() as usize)
                    .saturating_add(5)
                    .clamp(2, last_col);
                for x in [
                    edge,
                    (edge + width + 3).min(last_col),
                    last_col,
                    (cols / 2).min(last_col),
                    2,
                ] {
                    let mut cost =
                        y.abs_diff(center) as f32 * 0.54 + x.abs_diff(edge) as f32 * 0.045;
                    if y.abs_diff(center) < 2 {
                        cost += 2.6;
                    }
                    cost += self.coverage.cost(x - 1, y, width + 2, travel + 1) * 4.;
                    cost += self.coverage.cost(x - 1, y, width + 2, 1) * 9.;
                    if cost >= best_cost {
                        continue;
                    }
                    let path = Path {
                        row: y as f32,
                        age: now - event.born,
                        life,
                        pace,
                    };
                    for other in self.echoes.iter().chain(&self.phrases) {
                        if other.start + other.width() + 2 <= x || x + width + 2 <= other.start {
                            continue;
                        }
                        let gap = path.separation(other.path(page.time, now));
                        if gap < 2.2 {
                            cost += if other.kind.is_some() { 1000. } else { 9. };
                        }
                    }
                    if cost < best_cost {
                        best_cost = cost;
                        best = Some((x, y));
                    }
                }
            }
            let Some((x, y)) = best else { continue };
            if best_cost >= 1000. {
                continue;
            }
            let name = match kind {
                Kind::Selection => Arc::from(format!("[{}]", event.text)),
                Kind::Match => Arc::from(format!("<{}>", event.text)),
                _ => event.text.clone(),
            };
            self.echoes.push(Phrase {
                name,
                start: x,
                y: y as f32,
                born: event.born,
                life,
                pace,
                special: true,
                phase: event.serial,
                kind: Some(kind),
            });
        }
        // A regular call may enter this lane after an echo has started.
        self.phrases.retain(|other| {
            !active.iter().any(|e| e.text == other.name)
                && !self.echoes.iter().any(|event| {
                    other.start + other.width() + 1 > event.start
                        && event.start + event.width() + 1 > other.start
                        && event
                            .path(page.time, now)
                            .separation(other.path(page.time, now))
                            < 1.8
                })
        });
    }

    fn dim(&mut self, spans: &[Span], dx: f32, dy: f32, quiet: bool) {
        let (cols, rows) = self.grid;
        self.interference.clear();
        self.interference.resize(cols * rows, 0.);
        if self.quiet == quiet
            && self.cell == (dx, dy)
            && self.spans == spans
            && self.cover.len() == cols * rows
        {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            self.gpu_cover = None;
        }
        self.quiet = quiet;
        self.spans.clear();
        self.spans.extend_from_slice(spans);
        self.cell = (dx, dy);
        self.cover.clear();
        self.cover.resize(cols * rows, 0.);
        self.edges.clear();
        self.edges.resize(rows, Edge::default());
        for span in spans {
            let center = (((span.top + span.bottom) * 0.5) / dy).floor() as usize;
            if let Some(edge) = self.edges.get_mut(center) {
                edge.x = edge.x.max((span.end / dx).ceil());
                if span.kind != 0 {
                    edge.accent = span.kind;
                }
            }
            let start = if quiet { 0. } else { span.start };
            let left = (((start - 46.) / dx).floor() as usize).min(cols);
            let right = (((span.end + 46.) / dx).ceil() as usize).min(cols);
            let top = (((span.top - dy) / dy).floor() as usize).min(rows);
            let bottom = (((span.bottom + dy) / dy).ceil() as usize).min(rows);
            for row in top..bottom {
                let y = (row as f32 + 0.5) * dy;
                let vertical =
                    1. - smooth(((y - span.bottom).max(span.top - y) - dy * 0.34) / (dy * 0.64));
                for col in left..right {
                    let x = (col as f32 + 0.5) * dx;
                    let level =
                        vertical * (1. - smooth(((x - span.end).max(start - x) - 10.) / 36.));
                    let cell = &mut self.cover[row * cols + col];
                    *cell = cell.max(level);
                }
            }
        }
        self.coverage_dirty = true;
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(
        &mut self,
        atlas: &mut Atlas,
        page: &Page,
        lib: &Library,
        s: Preferences,
        window_opacity: f32,
        show: bool,
        busy: bool,
        now: Instant,
        bounds: Bounds<Pixels>,
        spans: &[Span],
        context: &ContextMap,
        window: &mut Window,
        presentation: Option<std::time::Duration>,
    ) {
        self.accelerated = false;
        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        let ox = f32::from(bounds.origin.x);
        let oy = f32::from(bounds.origin.y);
        if !(w > 1. && h > 1.) {
            return;
        }
        let font_size = s.glyph.clamp(14, 28);
        atlas.prepare(font_size, s.alphabet, window);
        let tones = TONES[s.palette.min(7) as usize];
        let palette = tones.map(|color| ink(color, 1.));
        let dx = (font_size as f32 * 0.737).round();
        let dy = (font_size as f32 * 1.13).round();
        let cols = (w / dx).ceil().min(1200.) as usize;
        let rows = (h / dy).ceil().min(640.) as usize;
        if self.grid != (cols, rows) {
            self.grid = (cols, rows);
            self.retry_at = 0.;
            self.cell = (0., 0.);
            // Preserve the phase of names that still fit after a split or
            // resize. Glyph and mask storage is sized for the new grid below.
            let fits =
                |phrase: &Phrase| phrase.start + phrase.width() < cols && phrase.y < rows as f32;
            self.phrases.retain(fits);
            self.echoes.retain(fits);
            if self.phrases.is_empty() {
                self.epoch = None;
            }
        }
        let atmosphere = &page.atmosphere;
        let idle = if s.idle { atmosphere.idle } else { 0. };
        let bloom = s.bloom.min(150) as f32 * 0.01;
        let t = page.time;
        let motion = &page.motion;
        let flow = motion.flow as f32;
        let clock = motion.clock;
        let breath = if s.breathing {
            1. + (clock * 0.51).sin() * (0.032 + 0.018 * idle) * (1. - motion.activity)
        } else {
            1.
        };
        let strength = window_opacity
            * (s.opacity.min(100) as f32 / 100.)
            * (1. - 0.35 * motion.calm)
            * breath
            * (1. + idle * 0.11);
        let density = s.density as f32 / 100.;
        let dim = s.protection as f32 / 100.;
        let event = |start: Option<Instant>, length: f32| {
            if s.reactive {
                start.map_or(0., |ts| {
                    1. - smooth(now.duration_since(ts).as_secs_f32() / length)
                })
            } else {
                0.
            }
        };
        let burst = if s.task_burst { event(lib.run, 4.) } else { 0. };
        let pulse = event(page.pulse, 1.7);
        self.dim(spans, dx, dy, s.gutter_quiet);
        self.arrange(page, lib, s, show, busy, t, context);
        self.place_echoes(page, s, show);
        let echo_gain =
            (2.55 - 1.32 * strength.clamp(0., 1.)) * s.echo_strength.clamp(25, 180) as f32 * 0.01;
        let saved = motion
            .saved
            .map(|at| clock - at)
            .filter(|age| s.save_sweep && *age < 1.3);
        let wake = motion
            .wake
            .filter(|(_, _, at)| s.cursor_wake && clock - *at < 1.);
        let trace = motion
            .trace
            .filter(|(_, at)| show && s.call_trace && clock - *at < 2.);
        let language_set: &[u8] = match page.language {
            1 => b"@.:[]_%%=+*/()012",
            2 => b"::&<>|{};!=#*()",
            3 => b"$=>/[]{}?.#()&",
            4 => b"$|!@?-*/=%;~",
            _ => b"",
        };
        self.rows.resize(rows, RowStyle::default());
        for (index, style) in self.rows.iter_mut().enumerate() {
            let cy = (index as f32 + 0.5) * dy;
            let mut outside = 1.;
            let mut inside = 1.;
            let mut signal = 0.;
            if s.cursor_lane {
                let gain = atmosphere.row_gain(cy, dy);
                inside *= gain;
                outside *= gain;
            }
            if s.contrast {
                if let Some((_, cursor_y)) = context.cursor {
                    let band = 1. - smooth(((cy - cursor_y).abs() - dy * 0.3) / (dy * 1.9));
                    inside *= 1. - 0.96 * band;
                    outside *= 1. - 0.44 * band;
                }
                if let Some(selection) = context.selection {
                    let band = 1. - smooth(selection.distance(cy) / (dy * 1.5));
                    inside *= 1. - band;
                    outside *= 1. - 0.68 * band;
                }
            }
            if s.spotlight
                && let Some(scope) = context.scope
            {
                let field = 1. - smooth(scope.distance(cy) / (dy * 2.3));
                inside *= 1. - 0.66 * field;
                outside *= 1. - 0.16 * field;
                let boundary = (cy - scope.top).abs().min((cy - scope.bottom).abs());
                signal += (1. - smooth(boundary / (dy * 1.5))) * 0.31;
            }
            if let Some((y, at)) = trace {
                signal += (1. - smooth((cy - y).abs() / (dy * 1.4)))
                    * (1. - smooth((clock - at) / 2.))
                    * 0.62;
            }
            let sweep = saved.map_or(0., |age| {
                let front = (age / 1.3) * (h + 120.) - 60.;
                (1. - smooth((cy - front).abs() / 60.)) * 0.75
            });
            let edge = self.edges[index];
            let bend = if s.contours && edge.x > 0. {
                3.2 + 0.95 * (index as f32 * 0.34 - flow * 2.).sin()
            } else {
                0.
            };
            let accent_offset = if s.syntax && edge.accent != 0 && edge.x > 0. {
                (flow * 4.0 + (index % 7) as f32).rem_euclid(12.)
            } else {
                -1.
            };
            *style = RowStyle {
                bend,
                accent_offset,
                inside,
                outside,
                signal,
                sweep,
                diagnostic: 0,
            };
        }
        let echo = 0.56 + 0.24 * (clock * 2.8).sin();
        for &y in &context.highlights {
            if y >= 0.
                && let Some(style) = self.rows.get_mut((y / dy) as usize)
            {
                style.signal = style.signal.max(echo);
                style.inside *= 0.15;
            }
        }
        if s.reactive && s.radar {
            for &(y, error) in &context.diagnostics {
                if y < 0. {
                    continue;
                }
                if let Some(style) = self.rows.get_mut((y / dy) as usize) {
                    style.diagnostic = style.diagnostic.max(if error { 2 } else { 1 });
                }
            }
        }
        let violet = TONES[3].map(|color| ink(color, 1.));
        let jade = TONES[4].map(|color| ink(color, 1.));
        self.guides.clear();
        self.guides.resize(cols, 0.);
        self.pulses.clear();
        if !self.echoes.is_empty() && s.echo_pulses {
            self.pulses.resize(cols, [0., 0.]);
        }
        for p in self.phrases.iter().chain(&self.echoes) {
            let age = p.age(t, clock);
            if let Some(kind) = p.kind
                && s.echo_pulses
                && (0.0..1.48).contains(&age)
            {
                for (index, col) in (p.start..p.start + p.width()).enumerate() {
                    if let Some(slot) = self.pulses.get_mut(col) {
                        *slot = [age - kind.order(index, p.width()), p.y + 1.];
                    }
                }
            }
            if s.convergence && age > 0. && age < 1.55 {
                for (index, col) in (p.start..(p.start + p.width()).min(cols)).enumerate() {
                    let phase = age - index as f32 * 0.026;
                    let energy = smooth(phase / 0.17) * smooth((0.86 - phase) / 0.57);
                    self.guides[col] =
                        self.guides[col].max(energy * if p.special { 1. } else { 0.52 });
                }
            }
            if age < 0. {
                continue;
            }
            let y = p.row(age);
            let flick = smooth(age / 0.52) * smooth((p.life - age) / 0.53);
            for row in (y as usize).saturating_sub(2)..(y as usize + 4).min(rows) {
                for col in p.start - 1..(p.start + p.width() + 1).min(cols) {
                    let edge = if col == p.start - 1 || col == p.start + p.width() {
                        0.5
                    } else {
                        1.
                    };
                    let mask = edge * flick * (1. - smooth(((y - row as f32).abs() - 0.48) / 1.5));
                    let interference = &mut self.interference[row * cols + col];
                    *interference = interference.max(mask);
                }
            }
        }
        let lane = page.latest.as_ref().map(|(name, _)| {
            name.bytes()
                .fold(0u32, |a, c| a.wrapping_mul(31).wrapping_add(c as u32)) as usize
                % cols
        });
        let wave = page
            .wave
            .filter(|(_, _, born)| s.ripples && clock - *born < 1.22)
            .map(|(x, y, born)| {
                let age = (clock - born) / 1.22;
                (
                    x,
                    y,
                    age * (1.6 - 0.6 * age) * 480.,
                    (1. - smooth(age)) * 0.95,
                )
            });
        let accents = [0x95ffd3, 0x95ffd3, 0x73d9ff, 0xffda88, 0xc3b5ff].map(|c| ink(c, 1.));
        let beacon_brightness = 0.74 + 0.14 * (clock * 3.2).sin();
        #[cfg(target_os = "macos")]
        let mut layer = if s.metal && metal::available() {
            atlas.texture(window).log_err().map(|texture| {
                let mask = self
                    .gpu_cover
                    .get_or_insert_with(|| Rc::new(Mask::new(self.cover.clone())))
                    .clone();
                let mut layer = Layer::new(texture, mask, [cols, rows], now);
                layer.animate = !s.paused;
                let language = if show && s.language_glyphs {
                    language_set
                } else {
                    &[]
                };
                let tag = |value: bool| u8::from(value) as f32;
                layer.params[0] = [window.scale_factor(), dx, dy, strength];
                layer.params[1] = [
                    motion.flip,
                    s.flicker.min(300) as f32 * 0.01 * (1. - 0.65 * motion.calm),
                    s.name_speed.clamp(10, 200) as f32 * 0.01,
                    dim,
                ];
                layer.params[2] = [atlas.letters.len() as f32, language.len() as f32, 0., 0.];
                layer.params[3] = [density, bloom, tag(busy), if s.lead { 1.22 } else { 0.87 }];
                layer.params[4] = page
                    .wave
                    .filter(|_| wave.is_some())
                    .map_or([0., 0., -1., 0.], |(x, y, at)| [x, y, clock - at, 0.]);
                layer.params[5] = [
                    tag(s.cascades),
                    tag(s.convergence),
                    if s.cold_open && !s.paused {
                        atmosphere.launch
                    } else {
                        1.
                    },
                    t,
                ];
                layer.params[8][0] = echo_gain;
                layer.params[6][0] = wake.map_or(0., |(_, y, at)| y + (clock - at) * 355.);
                layer.params[7] = [
                    beacon_brightness,
                    (0.61 + idle * 0.26) * (1. - 0.8 * motion.activity),
                    0.,
                    0.,
                ];
                for (dest, source) in layer.palette.iter_mut().zip(
                    tones
                        .into_iter()
                        .chain(TONES[3])
                        .chain(TONES[4])
                        .chain([0x95ffd3, 0x95ffd3, 0x73d9ff, 0xffda88, 0xc3b5ff]),
                ) {
                    *dest = [
                        ((source >> 16) & 255) as f32 / 255.,
                        ((source >> 8) & 255) as f32 / 255.,
                        (source & 255) as f32 / 255.,
                        1.,
                    ];
                }
                layer.alphabet.resize(256, 0.);
                for (slot, ch) in layer.alphabet.iter_mut().zip(atlas.letters.iter()) {
                    *slot = sprite_index(*ch) as f32;
                }
                for (slot, ch) in layer.alphabet[192..].iter_mut().zip(language) {
                    *slot = *ch as f32;
                }
                for (style, edge) in self.rows.iter().zip(&self.edges) {
                    layer.rows.push([
                        [style.inside, style.outside, style.signal, style.sweep],
                        [edge.x, style.bend, style.accent_offset, edge.accent as f32],
                        [style.diagnostic as f32, 0., 0., 0.],
                    ]);
                }
                for (cell, value) in layer.cells.iter_mut().zip(&self.interference) {
                    cell[0] = *value;
                }
                layer
            })
        } else {
            None
        };
        for col in 0..cols {
            let seed = col as u32 * 7727 + 412;
            let x = ox + (col as f32 + 0.5) * dx;
            let drift = s.depth.min(100) as f32 * 0.01;
            let travel =
                motion.flow * 10.65 + motion.spread * f64::from((random(seed + 2) - 0.5) * 14.1);
            let band = (col as f32 * 0.077 + flow * 0.19).sin();
            let palette = if s.palette != 7 {
                &palette
            } else if band > 0.46 {
                &violet
            } else if band < -0.36 {
                &jade
            } else {
                &palette
            };
            let period = 22. + random(seed + 4) * 26.;
            let turns = (travel / f64::from(period)).floor();
            let head = period * random(seed + 1) + travel.rem_euclid(f64::from(period)) as f32;
            let shift = travel * f64::from(0.11 + 0.29 * random(seed + 5));
            let depth = 0.50 + (random(seed + 3) - 0.5) * drift;
            let group = 0.55
                + 0.45
                    * smooth(
                        0.4 + 0.38 * (col as f32 * 0.44 + flow * 0.86).sin()
                            + 0.31 * (col as f32 * 0.115 - flow * 0.47).cos(),
                    );
            let length = period * (0.23 + 0.78 * density) * s.trail.clamp(25, 180) as f32 / 100.;
            let wake_col = wake.map_or(0., |(cx, _, at)| {
                (1. - smooth(((x - ox - cx).abs() - dx) / (dx * 3.))) * (1. - smooth(clock - at))
            });
            let focus = lane.map_or(0., |lane| {
                pulse * (1. - smooth(col.abs_diff(lane) as f32 / 3.))
            });
            let wave_column = wave.and_then(|(cx, cy, radius, weight)| {
                let delta = (x - ox - cx).abs();
                (delta < radius + 42.).then_some((delta * delta, cy, radius, weight))
            });
            let vertical = show && seed % 6 == 0 && !page.words.is_empty();
            let offset = shift.fract() as f32;
            let mix = smooth(offset * 2.);
            let falloff = 1. / (0.41 * length);
            let diagnostic = s.radar
                && s.reactive
                && s.project
                && show
                && lib.diagnostic > 0
                && hash(seed + 37) % 29 == 1;
            let guide = self.guides[col];
            let [phase, origin] = self.pulses.get(col).copied().unwrap_or_default();
            let power = group * (0.15 + depth * 1.03) + burst * 0.32 + focus * 0.54 + guide * 0.12;
            let front = if s.cold_open && atmosphere.launch < 1. && !s.paused {
                (atmosphere.launch * 1.65 - random(seed + 31) * 0.42) * (rows as f32 + 6.)
            } else {
                rows as f32 + 8.
            };
            let shower = if s.showers && !busy && hash(seed + 447) % 5 < 2 {
                let span = rows as f32 + 20.;
                (flow * 24. + random(seed + 447) * span * 2.5).rem_euclid(span * 2.5)
            } else {
                -1.
            };
            let shower_power = (0.61 + idle * 0.26) * (1. - 0.8 * motion.activity);
            let head_boost = if s.lead { 1.22 } else { 0.87 };
            #[cfg(target_os = "macos")]
            if let Some(layer) = &mut layer {
                let rate = motion.velocity * (10.65 + drift * (random(seed + 2) - 0.5) * 14.1);
                let tone = if s.palette != 7 {
                    0.
                } else if band > 0.46 {
                    9.
                } else if band < -0.36 {
                    18.
                } else {
                    0.
                };
                layer.columns.push([
                    [period, head, offset, f32::from_bits(shift as u32)],
                    [rate, rate * (0.11 + 0.29 * random(seed + 5)), power, length],
                    [shower, wake_col, front, tone],
                    [
                        if diagnostic && context.diagnostics.is_empty() {
                            lib.diagnostic as f32
                        } else {
                            0.
                        },
                        if shower >= 0. {
                            motion.velocity * 24.
                        } else {
                            0.
                        },
                        phase,
                        origin,
                    ],
                ]);
                // Only columns containing live code need a per-row symbol lookup.
                if vertical {
                    for row in 0..rows {
                        let distance = head - row as f32 - offset;
                        let z = distance.rem_euclid(period);
                        let rotation = (turns as i64 + (distance / period).floor() as i64)
                            .unsigned_abs() as usize;
                        let name = &page.words[(seed as usize + rotation) % page.words.len()];
                        if name.len() + 3 < length as usize
                            && z >= 1.6
                            && z < name.len() as f32 + 3.6
                        {
                            let at = (z - 1.6) as usize;
                            let ch = match at {
                                0 => b')',
                                1 => b'(',
                                _ => name
                                    .as_bytes()
                                    .get(name.len() + 1 - at)
                                    .copied()
                                    .unwrap_or_default(),
                            };
                            layer.cells[row * cols + col][1] = ch as f32;
                        }
                    }
                }
                continue;
            }
            for k in -1..rows as i32 {
                let pos = k as f32 + offset;
                let y = oy + (pos + 0.5) * dy;
                let row = k.max(0) as usize;
                let slot = row * cols + col;
                let next = ((k + 1) as usize).min(rows - 1) * cols + col;
                let protection = self.cover[slot].max(self.cover[next] * mix);
                let style = self.rows[row];
                let edge = self.edges[row];
                let delta = col as f32 - edge.x;
                let clearance = if edge.x > 0. { delta } else { 0. };
                let outside = style.outside + (1. - style.outside) * smooth(clearance / 18.);
                let focus_dim = outside * (1. - protection) + style.inside * protection;
                let entrance = if pos + 5. < front {
                    1.
                } else {
                    smooth((front - pos) / 5.)
                };
                let fade = (1. - protection * dim)
                    * entrance
                    * (1. - self.interference[slot] * 0.985)
                    * strength
                    * focus_dim;
                if fade < 0.013 {
                    continue;
                }
                let z = (head - pos).rem_euclid(period);
                let id = seed.wrapping_add(((k - (shift as i32)) as u32).wrapping_mul(8191));
                let grain = random(id);
                let flicker =
                    motion.flip * (1.1 + random(id.wrapping_add(1)) * 3.85) + grain * 231.;
                let code = hash(id.wrapping_add((flicker as u32).wrapping_mul(483)));
                let mut ch = atlas.letters[code as usize % atlas.letters.len()];
                if show && s.language_glyphs && !language_set.is_empty() && grain > 0.83 {
                    ch = language_set[code as usize % language_set.len()] as char;
                }
                let tail = 0.53 * (-z * falloff).exp() + 0.47 * (1. - smooth((z - 0.9) / length));
                let bright = (1. - (z - 0.65).abs() * 1.42).max(0.);
                let mut level =
                    density * (0.012 + 0.082 * grain) + power * tail * (0.62 + 0.52 * grain);
                if flicker.fract() < 0.065 {
                    level *= 1.26
                }
                if vertical {
                    let name = &page.words[(seed as usize
                        + (turns as i64 + ((head - pos) / period).floor() as i64).unsigned_abs()
                            as usize)
                        % page.words.len()];
                    if name.len() + 3 < length as usize && z >= 1.6 && z < name.len() as f32 + 3.6 {
                        let at = (z - 1.6) as usize;
                        ch = match at {
                            0 => ')',
                            1 => '(',
                            _ => name
                                .as_bytes()
                                .get(name.len() + 1 - at)
                                .map_or(ch, |b| *b as char),
                        };
                        level += power * 0.21;
                    }
                }
                let streak = shower - pos;
                let second = if (0.0..10.0).contains(&streak) {
                    (1. - smooth(streak * 0.1)) * shower_power
                } else {
                    0.
                };
                let peak = bright * power * head_boost + second * (1. - smooth(streak / 1.6));
                level += peak * 0.92 + second * (0.15 + 0.40 * grain);
                let ripple = wave_column.map_or(0., |(xx, cy, radius, weight)| {
                    let delta_y = y - oy - cy;
                    let distance = (xx + delta_y * delta_y).sqrt();
                    let difference = distance - radius;
                    let main = 1. - smooth(difference.abs() / 34.);
                    let echo = 1. - smooth((difference + 65.).abs() / 27.);
                    (main + 0.32 * echo) * weight
                });
                level += ripple * (0.26 + grain * 0.7);
                let contour = if style.bend > 0. && (0.0..7.0).contains(&delta) {
                    let bend = style.bend;
                    (1. - smooth((delta - bend).abs() / 2.3)) * (0.14 + 0.37 * tail + 0.35 * bright)
                } else {
                    0.
                };
                let accent = if style.accent_offset >= 0. && (0.0..18.0).contains(&delta) {
                    let offset = style.accent_offset;
                    (1. - smooth((delta - offset - 3.).abs() / 2.3)) * (1. - offset / 14.)
                } else {
                    0.
                };
                let beacon = style.diagnostic > 0
                    && (cols - col <= 2 || (edge.x > 0. && (delta - 3.).abs() < 1.4));
                let wake = if let Some((_, cy, at)) = wake {
                    let d = (cy + (clock - at) * 355. - (y - oy)).abs();
                    wake_col * (1. - smooth(d / 92.))
                } else {
                    0.
                };
                let trace = style.signal * (1. - smooth((delta - 8.).abs() / 19.));
                let flare = if origin > 0. && (0.0..1.12).contains(&phase) && !busy {
                    let radius = phase * 16.;
                    let distance = (pos - origin + 1.).abs();
                    (1. - smooth((distance - radius).abs() / 2.4)) * (1. - smooth(phase / 1.12))
                } else {
                    0.
                };
                level += flare * 0.91;
                level += contour
                    + accent * 0.58
                    + trace
                    + wake * 0.75
                    + style.sweep * (0.18 + grain * 0.64);
                if beacon {
                    level = level.max(beacon_brightness);
                }
                if fade * level < if busy { 0.050 } else { 0.024 } {
                    continue;
                }
                let mut color = if flare > 0.34 {
                    palette[8]
                } else if accent > 0.48 {
                    accents[edge.accent.min(4) as usize]
                } else if ripple > 0.47 || wake > 0.43 || style.sweep > 0.53 || trace > 0.25 {
                    palette[8]
                } else if peak > 0.19 {
                    palette[4]
                } else if level > 0.8 {
                    palette[3]
                } else if level > 0.4 {
                    palette[2]
                } else if level > 0.15 {
                    palette[1]
                } else {
                    palette[0]
                };
                if beacon || (diagnostic && bright > 0.23 && context.diagnostics.is_empty()) {
                    color = ink(
                        if (beacon && style.diagnostic == 2) || (!beacon && lib.diagnostic == 2) {
                            0xff8383
                        } else {
                            0xffcf7a
                        },
                        1.,
                    );
                    level = level.max(0.68);
                }
                if peak > 0.18 && !busy && bloom > 0. {
                    atlas.glow(window, x, y, dx, fade * peak * 0.51 * bloom, tones[7]);
                    if s.lead && peak > 0.62 {
                        atlas.glow(
                            window,
                            x,
                            y - dy * 0.45,
                            dx * 1.5,
                            fade * peak * 0.22 * bloom,
                            tones[8],
                        );
                    }
                }
                atlas.paint(window, ch, x, y, alpha(color, fade * level.min(1.)), false);
            }
        }
        for p in self.phrases.iter().chain(&self.echoes) {
            let age = p.age(t, clock);
            if age < 0. {
                continue;
            }
            let row = p.row(age);
            if row >= rows as f32 {
                continue;
            }
            let y = oy + (row + 0.5) * dy;
            let stretch = (16. / p.name.len() as f32).min(1.);

            let suffix = ['(', ')'].into_iter().take(p.width() - p.name.len());
            for (j, ch) in p.name.chars().chain(suffix).enumerate() {
                let col = p.start + j;
                if col >= cols {
                    break;
                }
                let seed = (col as u32 + 1) * 107 + p.name.len() as u32 * 739;
                let mode = if p.special { 0 } else { p.phase % 3 };
                let order = match mode {
                    1 => (j as f32 - (p.name.len() + 1) as f32 * 0.5).abs() * 1.64,
                    2 => random(p.phase + j as u32) * p.name.len().min(14) as f32,
                    _ => j as f32,
                };
                let on = age
                    - p.kind.map_or_else(
                        || order * 0.041 * stretch + random(seed) * 0.16,
                        |kind| kind.order(j, p.width()) + random(seed) * 0.035,
                    );
                let off = p.life - age - random(seed + 11) * 0.54 - j as f32 * 0.014 * stretch;
                #[cfg(target_os = "macos")]
                if let Some(layer) = &mut layer {
                    layer.letters.push([
                        [
                            col as f32,
                            sprite_index(ch) as f32,
                            j as f32,
                            p.name.len() as f32,
                        ],
                        [p.y, age, p.life, p.pace],
                        [
                            on,
                            off,
                            p.kind.map_or(u8::from(p.special), |kind| kind as u8) as f32,
                            p.phase as f32,
                        ],
                    ]);
                    continue;
                }
                // The departing letters trail into their own grid columns. Reuse the
                // phrase lifetime so removing the symbol also cuts off its trails.
                if s.cascades && off < 0.71 && !busy {
                    let descent = (0.71 - off) * (4.1 + 5.8 * random(seed + 89));
                    let head = row + descent;
                    let energy = smooth(descent * 0.7) * smooth((p.life - age) * 2.2);
                    for n in 0..3 {
                        let trail_row = head - n as f32;
                        if trail_row < row + 0.9 || trail_row >= rows as f32 {
                            continue;
                        }
                        let mask = self.cover[(trail_row as usize) * cols + col];
                        let style = self.rows[trail_row as usize];
                        let protect = style.outside * (1. - mask) + style.inside * mask;
                        let opacity = strength
                            * energy
                            * (1. - dim * mask)
                            * (0.89 - n as f32 * 0.24)
                            * protect;
                        let code = hash(seed.wrapping_add((t * 13.) as u32).wrapping_add(n * 481));
                        let digit = atlas.letters[code as usize % atlas.letters.len()];
                        atlas.paint(
                            window,
                            digit,
                            ox + (col as f32 + 0.5) * dx,
                            oy + (trail_row + 0.5) * dy,
                            alpha(if n == 0 { palette[6] } else { palette[2] }, opacity),
                            false,
                        );
                    }
                }
                if s.convergence && !busy && (-0.06..0.55).contains(&on) {
                    let amount = smooth((on + 0.06) / 0.61);
                    let stream = row - (1. - amount) * (2.5 + random(seed + 25) * 3.8);
                    for lift in 0..3 {
                        let feed = stream - lift as f32;
                        if feed < 0. || feed >= rows as f32 || feed > row - 0.47 {
                            continue;
                        }
                        let index = feed.round().min((rows - 1) as f32) as usize;
                        let mask = self.cover[index * cols + col];
                        let style = self.rows[index];
                        let gain = style.outside * (1. - mask) + style.inside * mask;
                        let alpha_gain = amount.min(1. - amount) * 2. * (1. - lift as f32 * 0.34);
                        let opacity = strength * gain * alpha_gain * (1. - mask * dim);
                        let code = hash(
                            p.phase
                                .wrapping_add(j as u32 * 71)
                                .wrapping_add((age * 19.) as u32)
                                .wrapping_add(341 * lift),
                        );
                        let digit = if lift == 0 {
                            (b'0' + (code % 10) as u8) as char
                        } else {
                            atlas.letters[code as usize % atlas.letters.len()]
                        };
                        atlas.paint(
                            window,
                            digit,
                            ox + (col as f32 + 0.5) * dx,
                            oy + (feed + 0.5) * dy,
                            alpha(if lift == 0 { palette[4] } else { palette[2] }, opacity),
                            false,
                        );
                    }
                }
                let progress = on.min(off);
                if progress < 0. {
                    continue;
                }
                let x = ox + (col as f32 + 0.5) * dx;
                let reveal = if s.cold_open && !s.paused {
                    smooth((atmosphere.launch - 0.12 - row / (rows as f32) * 0.44) / 0.36)
                } else {
                    1.
                };
                let lit = smooth(progress / 0.18) * reveal;
                let mask = self.cover[row.round().min((rows - 1) as f32) as usize * cols + col];
                let style = self.rows[(row as usize).min(rows - 1)];
                let protection = style.outside * (1. - mask) + style.inside * mask;
                let opacity = (1. - mask * dim) * strength * lit * protection;
                let ch = if progress < 0.39 {
                    (b'0' + (hash(seed + (age * 20.) as u32) % 10) as u8) as char
                } else {
                    ch
                };
                let heat = 1. - smooth((progress - 0.4) / 0.5);
                let pulse = 1. - smooth((age * 5.8 - 9. - j as f32).abs() / 2.);
                let base = match p.kind {
                    Some(Kind::Selection | Kind::Match) => palette[8],
                    Some(Kind::Completion) => palette[4],
                    _ if p.special => palette[6],
                    _ => palette[5],
                };
                let color = if heat > 0.52 || pulse > 0.5 {
                    palette[4]
                } else {
                    base
                };
                let opacity = opacity
                    * (if p.kind.is_some() {
                        echo_gain
                    } else if p.special {
                        1.29
                    } else {
                        0.92 + 0.15 * random(p.phase)
                    })
                    * (if j >= p.name.len() { 0.81 } else { 1. });
                let flick = if progress < 0.4 {
                    0.79 + 0.21 * (age * 22. + j as f32).sin()
                } else {
                    1.
                };
                if j % 2 == 0 && !busy && bloom > 0. {
                    atlas.glow(
                        window,
                        x + dx * 0.34,
                        y,
                        dx * 1.85,
                        opacity * (0.28 + heat * 0.32 + pulse * 0.09) * bloom,
                        tones[7],
                    );
                }
                atlas.paint(window, ch, x, y, alpha(color, opacity * flick), true);
            }
        }
        #[cfg(target_os = "macos")]
        if let Some(layer) = layer {
            let input_interval = s.prioritize_typing.then_some(super::motion::INPUT_INTERVAL);
            window.paint_effect(bounds, Rc::new(layer), input_interval, presentation);
            self.accelerated = true;
        }
    }
}
