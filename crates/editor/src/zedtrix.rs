mod echo;
pub(crate) mod motion;
mod rain;
mod signal;
mod studio;
mod symbols;

use crate::{
    Anchor, Editor, EditorSnapshot, MultiBufferOffset, MultiBufferSnapshot, ToOffset as _,
};
use db::kvp::KeyValueStore;
use gpui::{
    App, AppContext as _, Bounds, Entity, EntityId, Global, Menu, MenuItem, Pixels, Window,
};
use language::{Buffer, BufferEvent};
use motion::{DISPLAY_MAX, FramePacing};
use multi_buffer::ToPoint as _;
use project::{Project, trusted_worktrees::TrustedWorktrees};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use symbols::{Catalog, FileIndex, Words};
use theme::ActiveTheme as _;
use util::ResultExt as _;

const KEY: &str = "zedtrix.rain.v3";
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    enabled: bool,
    paused: bool,
    speed: u16,
    bloom: u16,
    relaxation: u16,
    cold_open: bool,
    convergence: bool,
    follow: bool,
    idle: bool,
    showers: bool,
    gutter_quiet: bool,
    lead: bool,
    cursor_lane: bool,

    flicker: u16,
    name_speed: u16,
    adaptive: bool,
    contours: bool,
    spotlight: bool,
    cursor_wake: bool,
    save_sweep: bool,
    radar: bool,
    word_echoes: bool,
    echo_typed: bool,
    echo_completion: bool,
    echo_selection: bool,
    echo_matches: bool,
    echo_pulses: bool,
    echo_strength: u16,
    echo_duration: u16,
    match_echo: bool,
    task_burst: bool,
    call_trace: bool,
    syntax: bool,
    contrast: bool,
    language_glyphs: bool,
    breathing: bool,
    trail: u16,
    name_density: u16,
    depth: u16,
    opacity: u16,
    density: u16,
    glyph: u16,
    protection: u16,
    project: bool,
    words: bool,
    reactive: bool,
    ripples: bool,
    cascades: bool,
    prioritize_typing: bool,
    metal: bool,
    battery_saver: bool,
    fps: u16,
    alphabet: u16,
    palette: u16,
}
impl Global for Preferences {}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            enabled: true,
            paused: false,
            speed: 120,
            bloom: 82,
            relaxation: 80,
            cold_open: true,
            convergence: true,
            follow: true,
            idle: true,
            showers: true,
            gutter_quiet: true,
            lead: true,
            cursor_lane: true,
            flicker: 65,
            name_speed: 80,
            adaptive: true,
            contours: true,
            spotlight: true,
            cursor_wake: true,
            save_sweep: true,
            radar: true,
            word_echoes: true,
            echo_typed: true,
            echo_completion: true,
            echo_selection: true,
            echo_matches: true,
            echo_pulses: true,
            echo_strength: 100,
            echo_duration: 32,
            match_echo: true,
            task_burst: true,
            call_trace: true,
            syntax: true,
            contrast: true,
            language_glyphs: true,
            breathing: true,
            trail: 135,
            name_density: 145,
            depth: 88,
            opacity: 68,
            density: 95,
            glyph: 22,
            protection: 100,
            project: true,
            words: true,
            reactive: true,
            ripples: true,
            cascades: true,
            prioritize_typing: true,
            metal: true,
            battery_saver: true,
            fps: 30,
            alphabet: 0,
            palette: 0,
        }
    }
}
fn load_preferences(cx: &App, key: &str, previous: &str) -> Option<Preferences> {
    let db = KeyValueStore::global(cx);
    let read = |key: &str| {
        let text = db.read_kvp(key).log_err().flatten()?;
        serde_json::from_str::<Preferences>(&text).log_err()
    };
    read(key).or_else(|| {
        let mut saved = read(previous)?;
        saved.speed = motion::from_hundredths(saved.speed);
        Some(saved)
    })
}

fn change(cx: &mut App, f: impl FnOnce(&mut Preferences)) {
    let mut settings = *cx.global::<Preferences>();
    f(&mut settings);
    cx.set_global(settings);
    if (!settings.words || !settings.enabled || !settings.word_echoes) && cx.has_global::<Runtime>()
    {
        for page in cx.global_mut::<Runtime>().buffers.values_mut() {
            page.pending_echo = None;
            page.echoes = echo::State::default();
            page.field.clear_echoes();
        }
    }
    if let Some(text) = serde_json::to_string(&settings).log_err() {
        let db = KeyValueStore::global(cx);
        db::write_and_log(
            cx,
            move || async move { db.write_kvp(KEY.into(), text).await },
        );
    }
    cx.refresh_windows();
}
gpui::actions!(
    zedtrix,
    [
        RainStudio,
        Signal,
        Midnight,
        AuroraDrift,
        ToggleSequence,
        ToggleFocusLane,
        Slower,
        Faster,
        ToggleAdaptive,
        ToggleContours,
        ToggleSpotlight,
        ToggleCursorWake,
        ToggleSaveSweep,
        ToggleRadar,
        ToggleWordEchoes,
        ToggleEchoTyped,
        ToggleEchoCompletion,
        ToggleEchoSelection,
        ToggleEchoMatches,
        ToggleEchoPulses,
        ToggleMatches,
        ToggleTasks,
        ToggleCallTrace,
        ToggleSyntax,
        ToggleContrast,
        ToggleLanguageGlyphs,
        ToggleBreathing,
        StillWater,
        Drift,
        Storm,
        ToggleRain,
        PauseRain,
        ToggleProject,
        ToggleNames,
        ToggleReactions,
        ToggleRipples,
        ToggleCascades,
        ToggleTypingPriority,
        ToggleMetalRain,
        ToggleBatterySaver,
        ResetRain,
        Focus,
        Immersive,
        Downpour
    ]
);
macro_rules! choices{
    ($($field:ident $title:literal {$($action:ident $value:tt $label:literal),+}),*)=>{
        gpui::actions!(zedtrix,[$($($action,)+)*]);
        fn register_choices(cx:&mut App){
            $($(cx.on_action::<$action>(|_,cx|change(cx,|s|s.$field=$value));)+)*
        }
        fn choices(settings:Preferences)->Vec<MenuItem>{
            vec![$(MenuItem::submenu(Menu::new($title).items([$(MenuItem::action($label,$action).checked(settings.$field==$value)),+])),)*]
        }
    };
}
choices! {
 speed "Speed" {
    SpeedThousandth 1 "0.001×", SpeedTwoThousandths 2 "0.002×", SpeedFiveThousandths 5 "0.005×",
    SpeedOne 10 "0.01×", SpeedTwo 20 "0.02×", SpeedFive 50 "0.05×", SpeedTen 100 "0.10×",
    SpeedDrift 120 "0.12×", SpeedFifteen 150 "0.15×", SpeedFifth 200 "0.20×", SpeedQuarter 250 "0.25×",
    SpeedThird 330 "0.33×", SpeedForty 400 "0.40×", SpeedHalf 500 "0.5×", SpeedThreeQuarters 750 "0.75×",
    SpeedNormal 1000 "1×", SpeedFast 1500 "1.5×", SpeedDouble 2000 "2×", SpeedTriple 3000 "3×"
 },
 opacity "Opacity" {OpacityLow 20 "20%",OpacitySoft 35 "35%",OpacityHalf 50 "50%",OpacityBright 65 "65%",OpacityHigh 80 "80%",OpacityFull 100 "100%"},
 density "Density" {DensitySparse 25 "25%",DensityMedium 55 "55%",DensityRich 75 "75%",DensityHeavy 88 "88%",DensityMax 100 "100%"},
 glyph "Character Size" {GlyphSmall 14 "14 px",GlyphMedium 16 "16 px",GlyphLarge 19 "19 px",GlyphXL 22 "22 px",GlyphXXL 25 "25 px",GlyphJumbo 28 "28 px"},
 fps "Frame Rate" {FpsQuiet 12 "12 fps", FpsFilm 24 "24 fps", FpsNormal 30 "30 fps", FpsSmooth 45 "45 fps", FpsFluid 60 "60 fps", FpsDisplayMax DISPLAY_MAX "Display Max"},
 alphabet "Alphabet" {Mixed 0 "Matrix", Kana 1 "Katakana", Binary 2 "Binary", Hex 3 "Hexadecimal"},
 palette "Color" {Green 0 "Matrix Green", Glacier 1 "Glacier Blue", Amber 2 "Amber", Violet 3 "Ultraviolet", Cyan 4 "Jade and Cyan", Solar 5 "Solar Flare",Ghost 6 "Ghost White", Aurora 7 "Northern Lights"},
 protection "Dim Under Code" {NoDim 0 "Off",DimSoft 55 "55%", DimMedium 75 "75%",DimStrong 92 "92%",DimFull 100 "100%"}
}
pub fn menu(cx: &App) -> Menu {
    let s = cx.try_global::<Preferences>().copied().unwrap_or_default();
    let mut menu = vec![
        MenuItem::action(
            format!("Rain Studio…   {}", motion::fall_pace(s.speed)),
            RainStudio,
        ),
        MenuItem::action("Slower  −0.001×", Slower),
        MenuItem::action("Faster  +0.001×", Faster),
        MenuItem::separator(),
        MenuItem::action("Show Rain", ToggleRain).checked(s.enabled),
        MenuItem::action("Pause Rain", PauseRain).checked(s.paused),
        MenuItem::separator(),
        MenuItem::action("Signal", Signal).checked(s.is_scene(6)),
        MenuItem::action("Midnight", Midnight).checked(s.is_scene(7)),
        MenuItem::action("Aurora Drift", AuroraDrift).checked(s.is_scene(8)),
        MenuItem::action("Still Water", StillWater),
        MenuItem::action("Drift", Drift),
        MenuItem::action("Focus", Focus),
        MenuItem::action("Immersive", Immersive),
        MenuItem::action("Downpour", Downpour),
        MenuItem::action("Storm", Storm),
        MenuItem::separator(),
    ];
    menu.push(MenuItem::submenu(Menu::new("Word Echoes").items([
        MenuItem::action("Enable Word Echoes", ToggleWordEchoes).checked(s.word_echoes),
        MenuItem::separator(),
        MenuItem::action("Typed Words", ToggleEchoTyped).checked(s.echo_typed),
        MenuItem::action("Accepted Completions", ToggleEchoCompletion).checked(s.echo_completion),
        MenuItem::action("Selected Words", ToggleEchoSelection).checked(s.echo_selection),
        MenuItem::action("Highlighted Matches", ToggleEchoMatches).checked(s.echo_matches),
        MenuItem::separator(),
        MenuItem::action("Column Pulses", ToggleEchoPulses).checked(s.echo_pulses),
    ])));
    menu.push(MenuItem::submenu(Menu::new("Code Reactions").items([
        MenuItem::action("Adaptive Motion", ToggleAdaptive).checked(s.adaptive),
        MenuItem::action("Protect Cursor and Selection", ToggleContrast).checked(s.contrast),
        MenuItem::action("Function Spotlight", ToggleSpotlight).checked(s.spotlight),
        MenuItem::action("Call Sequences", ToggleSequence).checked(s.follow),
        MenuItem::action("Cursor Spotlight", ToggleFocusLane).checked(s.cursor_lane),
        MenuItem::action("Follow Method Calls", ToggleCallTrace).checked(s.call_trace),
        MenuItem::action("Trace Code Edges", ToggleContours).checked(s.contours),
        MenuItem::action("Syntax Accents", ToggleSyntax).checked(s.syntax),
        MenuItem::action("Cursor Wake", ToggleCursorWake).checked(s.cursor_wake),
        MenuItem::action("Save Sweep", ToggleSaveSweep).checked(s.save_sweep),
        MenuItem::action("Match Echoes", ToggleMatches).checked(s.match_echo),
        MenuItem::action("Task Bursts", ToggleTasks).checked(s.task_burst),
        MenuItem::action("Diagnostic Beacons", ToggleRadar).checked(s.radar),
        MenuItem::action("Language Glyphs", ToggleLanguageGlyphs).checked(s.language_glyphs),
        MenuItem::action("Idle Breathing", ToggleBreathing).checked(s.breathing),
    ])));
    menu.extend(choices(s));
    menu.extend([
        MenuItem::separator(),
        #[cfg(target_os = "macos")]
        MenuItem::action("Metal Rain", ToggleMetalRain).checked(s.metal),
        MenuItem::action("Limit Rain on Battery", ToggleBatterySaver).checked(s.battery_saver),
        MenuItem::action("Prioritize Editor Input", ToggleTypingPriority)
            .checked(s.prioritize_typing),
        MenuItem::action("Cursor Ripples", ToggleRipples).checked(s.ripples),
        MenuItem::action("Dissolve Names into Trails", ToggleCascades).checked(s.cascades),
        MenuItem::action("Materialize Function Names", ToggleNames).checked(s.words),
        MenuItem::action("Include Project Files", ToggleProject).checked(s.project),
        MenuItem::action("React to Edits, Tasks and Diagnostics", ToggleReactions)
            .checked(s.reactive),
        MenuItem::separator(),
        MenuItem::action("Restore Defaults", ResetRain),
    ]);
    Menu::new("Rain").items(menu)
}
pub fn init(cx: &mut App) {
    let settings = load_preferences(cx, KEY, "zedtrix.rain.v2").unwrap_or_default();
    cx.set_global(settings);
    cx.set_global(Runtime::default());
    cx.on_window_closed(|cx, id| {
        if cx.has_global::<Runtime>() {
            cx.global_mut::<Runtime>().windows.remove(&id);
        }
    })
    .detach();
    register_choices(cx);
    studio::init(cx);
    cx.bind_keys([gpui::KeyBinding::new(
        "cmd-alt-shift-r",
        RainStudio,
        Some("Workspace"),
    )]);
    cx.on_action::<Slower>(|_, cx| change(cx, |s| s.speed = motion::nudge(s.speed, -1)));
    cx.on_action::<Faster>(|_, cx| change(cx, |s| s.speed = motion::nudge(s.speed, 1)));
    macro_rules! toggle {
        ($action:ident,$key:ident) => {
            cx.on_action::<$action>(|_, cx| change(cx, |s| s.$key = !s.$key));
        };
    }
    toggle!(ToggleAdaptive, adaptive);
    toggle!(ToggleMetalRain, metal);
    toggle!(ToggleBatterySaver, battery_saver);
    toggle!(ToggleSequence, follow);
    toggle!(ToggleFocusLane, cursor_lane);
    toggle!(ToggleContours, contours);
    toggle!(ToggleSpotlight, spotlight);
    toggle!(ToggleCursorWake, cursor_wake);
    toggle!(ToggleSaveSweep, save_sweep);
    toggle!(ToggleRadar, radar);
    toggle!(ToggleWordEchoes, word_echoes);
    toggle!(ToggleEchoTyped, echo_typed);
    toggle!(ToggleEchoCompletion, echo_completion);
    toggle!(ToggleEchoSelection, echo_selection);
    toggle!(ToggleEchoMatches, echo_matches);
    toggle!(ToggleEchoPulses, echo_pulses);
    toggle!(ToggleMatches, match_echo);
    toggle!(ToggleTasks, task_burst);
    toggle!(ToggleCallTrace, call_trace);
    toggle!(ToggleSyntax, syntax);
    toggle!(ToggleContrast, contrast);
    toggle!(ToggleLanguageGlyphs, language_glyphs);
    toggle!(ToggleBreathing, breathing);
    cx.on_action::<ToggleRain>(|_, cx| change(cx, |s| s.enabled = !s.enabled));
    cx.on_action::<PauseRain>(|_, cx| change(cx, |s| s.paused = !s.paused));
    cx.on_action::<ToggleProject>(|_, cx| change(cx, |s| s.project = !s.project));
    cx.on_action::<ToggleNames>(|_, cx| change(cx, |s| s.words = !s.words));
    cx.on_action::<ToggleCascades>(|_, cx| change(cx, |s| s.cascades = !s.cascades));
    cx.on_action::<ToggleRipples>(|_, cx| change(cx, |s| s.ripples = !s.ripples));
    cx.on_action::<ToggleTypingPriority>(|_, cx| {
        change(cx, |s| s.prioritize_typing = !s.prioritize_typing)
    });
    cx.on_action::<ToggleReactions>(|_, cx| change(cx, |s| s.reactive = !s.reactive));
    cx.on_action::<Signal>(|_, cx| change(cx, |s| s.scene(6)));
    cx.on_action::<Midnight>(|_, cx| change(cx, |s| s.scene(7)));
    cx.on_action::<AuroraDrift>(|_, cx| change(cx, |s| s.scene(8)));
    cx.on_action::<StillWater>(|_, cx| change(cx, |s| s.scene(0)));
    cx.on_action::<Drift>(|_, cx| change(cx, |s| s.scene(1)));
    cx.on_action::<Storm>(|_, cx| change(cx, |s| s.scene(5)));
    cx.on_action::<Focus>(|_, cx| change(cx, |s| s.scene(2)));
    cx.on_action::<Immersive>(|_, cx| change(cx, |s| s.scene(3)));
    cx.on_action::<Downpour>(|_, cx| change(cx, |s| s.scene(4)));
    cx.on_action::<ResetRain>(|_, cx| change(cx, |s| *s = Preferences::default()));
}
impl Preferences {
    fn echo_sources(&self) -> [bool; 4] {
        [
            self.echo_typed,
            self.echo_completion,
            self.echo_selection,
            self.echo_matches,
        ]
    }
    fn is_scene(&self, index: usize) -> bool {
        let mut next = *self;
        next.scene(index);
        next.enabled = self.enabled;
        next.paused = self.paused;
        next == *self
    }
    fn scene(&mut self, index: usize) {
        // Keep names and project access independent from all visual presets.
        if index >= 6 {
            self.palette = match index {
                7 => 4,
                8 => 7,
                _ => 0,
            };
            self.alphabet = 0;
            self.bloom = match index {
                7 => 48,
                8 => 98,
                _ => 82,
            };
            self.relaxation = match index {
                7 => 100,
                8 => 65,
                _ => 80,
            };
        }

        let (
            speed,
            flicker,
            names,
            opacity,
            density,
            glyph,
            protection,
            trail,
            depth,
            name_density,
        ) = match index {
            0 => (3, 9, 55, 30, 52, 16, 100, 142, 32, 55),
            1 => (12, 28, 65, 50, 75, 19, 100, 130, 50, 85),
            2 => (25, 25, 65, 35, 55, 16, 100, 95, 35, 60),
            4 => (100, 100, 100, 100, 100, 22, 100, 106, 80, 105),
            5 => (135, 165, 105, 93, 100, 16, 100, 145, 100, 144),
            6 => (12, 65, 80, 68, 95, 22, 100, 135, 88, 145),
            7 => (5, 18, 58, 39, 82, 19, 100, 142, 58, 76),
            8 => (20, 58, 74, 71, 96, 20, 100, 125, 96, 120),
            _ => (75, 75, 75, 65, 88, 19, 92, 100, 70, 100),
        };
        self.enabled = true;
        self.paused = false;
        self.speed = motion::from_hundredths(speed);
        self.flicker = flicker;
        self.name_speed = names;
        self.opacity = opacity;
        self.density = density;
        self.glyph = glyph;
        self.protection = protection;
        self.trail = trail;
        self.depth = depth;
        self.name_density = name_density;
    }
}

#[derive(Default)]
struct Runtime {
    #[cfg(target_os = "macos")]
    power_checked: Option<Instant>,
    battery: bool,
    windows: HashMap<gpui::WindowId, RainWindow>,
    projects: HashMap<EntityId, Library>,
    buffers: HashMap<EntityId, Page>,
    fonts: rain::Atlas,
    pending: HashSet<EntityId>,
}
impl Global for Runtime {}
struct RainWindow {
    fade: motion::WindowFade,
    _visibility_listener: gpui::Subscription,
}
#[derive(Default)]
struct Library {
    generation: Vec<(EntityId, usize)>,
    scanned: Option<Instant>,
    deferred_scan: Option<Instant>,
    catalog: Catalog,
    sources: HashMap<EntityId, LiveSource>,
    retired: HashSet<PathBuf>,
    recent: VecDeque<Arc<str>>,
    busy: bool,
    run: Option<Instant>,
    diagnostic: u8,
}
#[derive(Default)]
struct Page {
    echoes: echo::State,
    pending_echo: Option<(Anchor, usize, echo::Kind, Instant)>,
    source: Option<EntityId>,
    save_listener: Option<(EntityId, gpui::Subscription)>,
    cursor: Option<(u32, u32, usize)>,
    view: Option<motion::ViewState>,
    frame_interval: Option<Duration>,
    wave: Option<(f32, f32, f32)>,
    words: Words,
    active: Option<Arc<str>>,
    latest: Option<(Arc<str>, Instant)>,
    fresh: VecDeque<(Arc<str>, u64)>,
    sequence: u64,
    pulse: Option<Instant>,
    last: Option<Instant>,
    time: f32,
    field: rain::Field,
    motion: motion::Motion,
    atmosphere: signal::Atmosphere,
    follow: signal::Follow,
    follow_name: Option<Arc<str>>,
    follow_row: Option<u32>,
    follow_on: bool,

    language: u8,
    focused: Option<Arc<str>>,
    focus_since: f32,
    anchor_row: Option<u32>,
}

pub fn task_started(project: EntityId, cx: &mut App) {
    if cx.has_global::<Runtime>()
        && let Some(lib) = cx.global_mut::<Runtime>().projects.get_mut(&project)
    {
        lib.run = Some(Instant::now())
    }
}
fn track_project(project: &Entity<Project>, cx: &mut App) {
    let id = project.entity_id();
    if !cx.global::<Runtime>().projects.contains_key(&id) {
        cx.global_mut::<Runtime>()
            .projects
            .insert(id, Library::default());
        cx.observe_release(project, move |_, cx| {
            if cx.has_global::<Runtime>() {
                cx.global_mut::<Runtime>().projects.remove(&id);
            }
        })
        .detach();
    }
}
fn refresh_index(project: &Entity<Project>, now: Instant, busy: bool, cx: &mut App) {
    let id = project.entity_id();
    let Some(library) = cx.global_mut::<Runtime>().projects.get_mut(&id) else {
        return;
    };
    if library.busy
        || library
            .scanned
            .is_some_and(|last| now.duration_since(last) < Duration::from_millis(850))
    {
        return;
    }
    // Avoid starting a worktree scan during a short burst, but don't
    // starve updates from other files during continuous input.
    if busy
        && now.duration_since(*library.deferred_scan.get_or_insert(now)) < Duration::from_secs(2)
    {
        return;
    }
    library.deferred_scan = None;
    let p = project.read(cx);
    let diagnostic = p.diagnostic_summary(false, cx);
    let roots = p
        .visible_worktrees(cx)
        .filter(|t| t.read(cx).is_local())
        .collect::<Vec<_>>();
    let generation = roots
        .iter()
        .map(|r| (r.entity_id(), r.read(cx).completed_scan_id()))
        .collect::<Vec<_>>();
    let library = cx.global_mut::<Runtime>().projects.entry(id).or_default();
    library.scanned = Some(now);
    library.diagnostic = if diagnostic.error_count != 0 {
        2
    } else if diagnostic.warning_count != 0 {
        1
    } else {
        0
    };
    if library.generation == generation {
        return;
    }
    library.generation = generation;
    library.busy = true;
    let old = library.catalog.files.clone();
    let retired = std::mem::take(&mut library.retired);
    let snapshots = roots
        .iter()
        .map(|t| t.read(cx).snapshot())
        .collect::<Vec<_>>();
    let indexing = cx.background_spawn(async move {
        let mut files = FileIndex::new();

        for tree in snapshots {
            let Ok(root) = std::fs::canonicalize(tree.abs_path()) else {
                continue;
            };
            for entry in tree.files(false, 0) {
                if entry.is_private
                    || entry.is_external
                    || entry.is_ignored
                    || entry.is_fifo
                    || entry.is_hidden
                    || entry.canonical_path.is_some()
                    || entry.size > symbols::MAX_BYTES
                {
                    continue;
                }
                let relative = entry.path.as_std_path();
                if !symbols::source(relative) {
                    continue;
                }
                let path = tree.abs_path().join(relative);
                let stamp = entry.mtime.map(|s| s.timestamp_for_user());
                let cached = old.get(&path).filter(|(time, size, _)| {
                    stamp.is_some() && time == &stamp && *size == entry.size
                });
                let Some(words) = cached
                    .map(|v| v.2.clone())
                    .or_else(|| symbols::read_source(&root, &root.join(relative)))
                else {
                    continue;
                };
                files.insert(path, (stamp, entry.size, words));
            }
        }
        Catalog::from_disk(files)
    });
    cx.spawn(async move |cx| {
        let catalog = indexing.await;
        cx.update(|cx| {
            let state = cx.global_mut::<Runtime>();
            if let Some(library) = state.projects.get_mut(&id) {
                for path in retired {
                    if !library
                        .sources
                        .values()
                        .any(|s| s.path.as_ref() == Some(&path))
                    {
                        library.catalog.close(&path);
                    }
                }
                let outdated = library.catalog.replace_disk(catalog);
                library.prune_recent();
                library.busy = false;
                let ids: Vec<_> = state
                    .buffers
                    .iter()
                    .filter_map(|(&id, page)| {
                        page.source
                            .filter(|source| library.sources.contains_key(source))
                            .map(|_| id)
                    })
                    .collect();
                // Releasing a large repository's symbol table can take longer than a frame.
                cx.background_spawn(async move { drop(outdated) }).detach();
                for id in ids {
                    cx.notify(id);
                }
            }
        });
    })
    .detach();
}

#[derive(Default)]
struct LiveSource {
    path: Option<PathBuf>,
    words: Words,
    revision: u64,
    loaded: bool,
    allowed: bool,
    stale: bool,
    pending: bool,
    scan_window: Option<symbols::ScanWindow>,
}

fn can_read(project: &Entity<Project>, cx: &App) -> bool {
    enabled(cx)
        && cx.global::<Preferences>().words
        && project.read(cx).is_local()
        && !TrustedWorktrees::has_restricted_worktrees(&project.read(cx).worktree_store(), cx)
}

fn source_info(buffer: &Buffer, project: &Project, cx: &App) -> Option<(Option<PathBuf>, bool)> {
    let Some(file) = buffer.file() else {
        return Some((None, true));
    };
    if file.is_private() || !file.is_local() || file.disk_state().is_deleted() {
        return None;
    }
    let path = file.file_system_abs_path(cx)?;
    if !symbols::source(file.path().as_std_path())
        && !file.path().as_std_path().as_os_str().is_empty()
    {
        return None;
    }
    if let Some(tree) = project.worktree_for_id(file.worktree_id(cx), cx)
        && let Some(entry) = tree.read(cx).snapshot().entry_for_path(file.path())
        && (entry.is_ignored
            || entry.is_private
            || entry.is_external
            || entry.is_hidden
            || entry.is_fifo
            || entry.canonical_path.is_some())
    {
        return None;
    }
    let python = path
        .extension()
        .is_some_and(|ext| matches!(ext.to_str(), Some("py" | "pyi" | "pyw" | "pyx")));
    Some((Some(path), python))
}

fn watch_source(buffer: &Entity<Buffer>, project: &Entity<Project>, cx: &mut App) {
    let id = buffer.entity_id();
    let pid = project.entity_id();
    let Some(library) = cx.global_mut::<Runtime>().projects.get_mut(&pid) else {
        return;
    };
    if let Some(source) = library.sources.get(&id) {
        if source.stale && !source.pending {
            queue_source(buffer, project, false, cx);
        }
        return;
    }
    library.sources.insert(id, LiveSource::default());
    let weak = project.downgrade();
    cx.subscribe(buffer, move |buffer, event: &BufferEvent, cx| {
        if matches!(
            event,
            BufferEvent::Edited { .. }
                | BufferEvent::FileHandleChanged
                | BufferEvent::Reloaded
                | BufferEvent::Saved
        ) && let Some(project) = weak.upgrade()
        {
            queue_source(
                &buffer,
                &project,
                matches!(event, BufferEvent::Edited { .. }),
                cx,
            );
        }
    })
    .detach();
    cx.observe_release(buffer, move |buffer, cx| {
        if !cx.has_global::<Runtime>() {
            return;
        }
        if let Some(library) = cx.global_mut::<Runtime>().projects.get_mut(&pid)
            && let Some(source) = library.sources.remove(&id)
            && let Some(path) = source.path
        {
            // On a saved close the disk watcher may still see the old version.
            // Hold the live overlay until the next complete worktree scan.
            if !buffer.is_dirty() && source.loaded {
                library.retired.insert(path);
                library.generation.clear();
            } else {
                library.catalog.close(&path);
            }
            library.prune_recent();
        }
    })
    .detach();
    queue_source(buffer, project, false, cx);
}

impl Library {
    fn prune_recent(&mut self) {
        self.recent.retain(|word| self.catalog.contains(word));
    }
}

// A single worker per real buffer serves all split panes. Edits are coalesced
// before taking a rope snapshot and a late completion can never win a race.
fn queue_source(buffer: &Entity<Buffer>, project: &Entity<Project>, edited: bool, cx: &mut App) {
    if !cx.has_global::<Runtime>() {
        return;
    }
    let id = buffer.entity_id();
    let pid = project.entity_id();
    let bytes = buffer.read(cx).len();
    let Some(source) = cx
        .global_mut::<Runtime>()
        .projects
        .get_mut(&pid)
        .and_then(|lib| lib.sources.get_mut(&id))
    else {
        return;
    };
    source.revision = source.revision.wrapping_add(1);
    source.stale = true;
    source.scan_window =
        edited.then(|| symbols::ScanWindow::edit(source.scan_window, Instant::now(), bytes));
    if source.pending {
        return;
    }
    source.pending = true;
    let weak = buffer.downgrade();
    let weak_project = project.downgrade();
    cx.spawn(async move |cx| {
        loop {
            loop {
                let wait = cx.update(|cx| {
                    let source = cx
                        .global_mut::<Runtime>()
                        .projects
                        .get_mut(&pid)?
                        .sources
                        .get_mut(&id)?;
                    let deadline = source.scan_window?.deadline;
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        source.scan_window = None;
                        None
                    } else {
                        Some(remaining)
                    }
                });
                let Some(wait) = wait else { break };
                cx.background_executor().timer(wait).await;
            }
            let input = cx.update(|cx| {
                let project = weak_project.upgrade()?;
                if !can_read(&project, cx) {
                    if let Some(source) = cx
                        .global_mut::<Runtime>()
                        .projects
                        .get_mut(&pid)
                        .and_then(|lib| lib.sources.get_mut(&id))
                    {
                        source.pending = false;
                    }
                    return None;
                }
                let handle = weak.upgrade()?;
                let buffer = handle.read(cx);
                let info = source_info(buffer, project.read(cx), cx);
                let snapshot = info.as_ref().map(|_| buffer.text_snapshot());
                let source = cx
                    .global::<Runtime>()
                    .projects
                    .get(&pid)?
                    .sources
                    .get(&id)?;
                Some((
                    source.revision,
                    info,
                    snapshot,
                    source.words.clone(),
                    source.loaded,
                ))
            });
            let Some((revision, info, snapshot, old, loaded)) = input else {
                break;
            };
            let allowed = info.is_some();
            let (path, python) = info.unwrap_or_default();
            let (words, added) = cx
                .background_spawn(async move {
                    let words = snapshot
                        .filter(|s| s.len() <= symbols::MAX_BYTES as usize)
                        .map(|s| symbols::sorted_names(&s.text(), python))
                        .unwrap_or_default();
                    let added = if loaded {
                        words
                            .iter()
                            .filter(|word| !symbols::has_word(&old, word))
                            .take(6)
                            .cloned()
                            .collect::<Vec<_>>()
                    } else {
                        Vec::new()
                    };
                    (words, added)
                })
                .await;
            let retry = cx.update(|cx| {
                let paused = cx.global::<Preferences>().paused;
                let state = cx.global_mut::<Runtime>();
                let Some(library) = state.projects.get_mut(&pid) else {
                    return false;
                };
                let Some(source) = library.sources.get_mut(&id) else {
                    return false;
                };
                if source.revision != revision {
                    return true;
                }
                let changed =
                    source.words != words || source.allowed != allowed || source.path != path;
                if path != source.path
                    && let Some(old) = source.path.take()
                {
                    library.catalog.close(&old);
                }
                if changed && let Some(path) = path.as_ref() {
                    library.retired.remove(path);
                    library.catalog.overlay(path.clone(), words.clone());
                }
                source.path = path;
                source.loaded = true;
                source.stale = false;
                source.pending = false;
                source.allowed = allowed;
                if !changed {
                    return false;
                }
                source.words = words.clone();
                library.prune_recent();
                let now = Instant::now();
                let mut updates = Vec::new();
                for (&editor, page) in &mut state.buffers {
                    if page.source != Some(id) {
                        if paused
                            && page
                                .source
                                .is_some_and(|s| library.sources.contains_key(&s))
                        {
                            updates.push(editor);
                        }
                        continue;
                    }
                    page.update_names(words.clone());
                    for name in &added {
                        remember(page, library, name.clone(), now);
                    }
                    updates.push(editor);
                }
                for editor in updates {
                    cx.notify(editor);
                }
                false
            });
            if !retry {
                break;
            }
        }
    })
    .detach();
}

impl Page {
    fn update_names(&mut self, words: Words) {
        self.words = words;
        let valid = |word: &Arc<str>| symbols::has_word(&self.words, word);
        self.fresh.retain(|(word, _)| valid(word));
        if self.latest.as_ref().is_some_and(|(word, _)| !valid(word)) {
            self.latest = None;
        }
        if self.active.as_ref().is_some_and(|word| !valid(word)) {
            self.active = None;
        }
        self.cursor = None;
    }
}

fn analyze(
    editor: &Entity<Editor>,
    snapshot: &EditorSnapshot,
    project: &Entity<Project>,
    defer_focus: bool,
    cx: &mut App,
) -> bool {
    let id = editor.entity_id();
    let pid = project.entity_id();
    let Some(handle) = editor.read(cx).buffer().read(cx).as_singleton() else {
        return false;
    };
    watch_source(&handle, project, cx);
    let state = cx.global_mut::<Runtime>();
    let Some(source) = state
        .projects
        .get(&pid)
        .and_then(|lib| lib.sources.get(&handle.entity_id()))
    else {
        return false;
    };
    let page = state.buffers.entry(id).or_default();
    if page.source != Some(handle.entity_id()) {
        page.source = Some(handle.entity_id());
        page.echoes = echo::State::default();
        page.pending_echo = None;
        page.fresh.clear();
        page.follow = signal::Follow::default();
        page.follow_name = None;
        page.follow_row = None;
        page.latest = None;
        page.field.clear_words();
        page.update_names(source.words.clone());
    }
    if !source.allowed {
        return false;
    }
    page.language = match source
        .path
        .as_ref()
        .and_then(|path| path.extension())
        .and_then(|ext| ext.to_str())
    {
        Some("py" | "pyi" | "pyw" | "pyx" | "jl" | "r") => 1,
        Some("rs" | "c" | "cpp" | "h" | "go" | "swift" | "java") => 2,
        Some("js" | "jsx" | "ts" | "tsx" | "vue" | "html" | "css") => 3,
        Some("sql" | "sh" | "zsh" | "bash") => 4,
        _ => 0,
    };
    // Keep the live source subscription and deletion checks active. The
    // per-line parser and up to 8192 characters of call tracing can wait.
    if defer_focus {
        return true;
    }
    let buffer = snapshot.buffer_snapshot();
    let point = editor
        .read(cx)
        .selections
        .newest_anchor()
        .head()
        .to_point(buffer);
    let cursor = (point.row, point.column, buffer.edit_count());
    let anchor_row = editor
        .read(cx)
        .outline_symbols_at_cursor
        .as_ref()
        .and_then(|(_, symbols)| symbols.last())
        .filter(|item| item.range.start.is_valid(buffer))
        .map(|item| item.range.start.to_point(buffer).row);
    let before = &cx.global::<Runtime>().buffers[&id];
    let follow_on = cx.global::<Preferences>().follow && cx.global::<Preferences>().call_trace;
    if before.cursor == Some(cursor)
        && before.anchor_row == anchor_row
        && before.follow_on == follow_on
    {
        return true;
    }
    let python = buffer
        .as_singleton()
        .and_then(|b| b.file())
        .is_none_or(|file| {
            file.path()
                .as_std_path()
                .extension()
                .is_some_and(|s| matches!(s.to_str(), Some("py" | "pyw" | "pyi" | "pyx")))
        });
    let line = buffer
        .chars_at(language::Point::new(point.row, 0))
        .take(4096)
        .take_while(|ch| *ch != '\n')
        .collect::<String>();
    let calls = if line.contains('(') {
        symbols::names(&line, python)
    } else {
        Vec::new()
    };
    let outline = editor
        .read(cx)
        .outline_symbols_at_cursor
        .as_ref()
        .and_then(|(_, symbols)| symbols.last())
        .and_then(|symbol| {
            symbol
                .name_ranges
                .last()
                .and_then(|range| symbol.text.get(range.clone()))
        });
    let words = &cx.global::<Runtime>().buffers[&id].words;
    let active = calls
        .into_iter()
        .filter(|word| symbols::has_word(words, word))
        .min_by_key(|word| {
            line.rfind(word.as_ref())
                .map(|start| (start + word.len()).abs_diff(point.column as usize))
                .unwrap_or(usize::MAX)
        })
        .or_else(|| {
            outline
                .filter(|name| symbols::has_word(words, name))
                .map(Arc::from)
        });
    let scope_row = anchor_row.unwrap_or(point.row);
    let reset = active != before.follow_name
        || Some(scope_row) != before.follow_row
        || before.follow_on != follow_on;
    let sequence = if reset && follow_on && active.is_some() {
        let scope = editor
            .read(cx)
            .outline_symbols_at_cursor
            .as_ref()
            .and_then(|(_, items)| items.last())
            .filter(|symbol| {
                symbol.range.start.is_valid(buffer) && symbol.range.end.is_valid(buffer)
            })
            .filter(|symbol| {
                symbol.range.start.to_point(buffer) <= point
                    && symbol.range.end.to_point(buffer) >= point
            })
            .map(|symbol| {
                buffer
                    .text_for_range(symbol.range.clone())
                    .flat_map(str::chars)
                    .take(8192)
                    .collect::<String>()
            });
        signal::sequence(
            scope.as_deref().unwrap_or(&line),
            python,
            words,
            active.as_deref(),
        )
    } else {
        Vec::new()
    };
    let page = cx.global_mut::<Runtime>().buffers.entry(id).or_default();
    if reset {
        page.follow.prepare(sequence, page.motion.clock);
        page.follow_name = active.clone();
        page.follow_row = Some(scope_row);
        page.follow_on = follow_on;
    }
    page.cursor = Some(cursor);
    page.anchor_row = anchor_row;
    page.active = active;
    true
}

fn remember(page: &mut Page, library: &mut Library, name: Arc<str>, now: Instant) {
    if page
        .latest
        .as_ref()
        .is_some_and(|(last, t)| last == &name && now.duration_since(*t) < Duration::from_secs(4))
    {
        return;
    }
    if library.catalog.contains(&name) {
        library.recent.retain(|word| word != &name);
        library.recent.push_front(name.clone());
        library.recent.truncate(32);
    }
    page.fresh.retain(|(word, _)| word != &name);
    page.sequence = page.sequence.wrapping_add(1);
    page.fresh.push_front((name.clone(), page.sequence));
    page.fresh.truncate(5);
    page.latest = Some((name, now));
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Span {
    pub top: f32,
    pub bottom: f32,
    pub start: f32,
    pub end: f32,
    pub kind: u8,
}

pub(crate) fn word_boundary(input: &str, cx: &App) -> bool {
    echo::boundary(input)
        && cx
            .try_global::<Preferences>()
            .is_some_and(|s| s.enabled && s.word_echoes && s.echo_typed && s.words && !s.paused)
}
pub(crate) fn note_input(position: Anchor, edits: usize, cx: &mut gpui::Context<Editor>) {
    queue_echo(echo::Kind::Typed, position, edits, cx);
}

pub(crate) fn note_completion(
    position: Anchor,
    snapshot: &MultiBufferSnapshot,
    cx: &mut gpui::Context<Editor>,
) {
    if snapshot.is_singleton()
        && cx.try_global::<Preferences>().is_some_and(|s| {
            s.enabled && s.words && s.word_echoes && s.echo_completion && !s.paused
        })
    {
        queue_echo(
            echo::Kind::Completion,
            snapshot.anchor_before(position),
            snapshot.edit_count(),
            cx,
        );
    }
}

fn queue_echo(kind: echo::Kind, position: Anchor, edits: usize, cx: &mut gpui::Context<Editor>) {
    let id = cx.entity_id();
    if let Some(page) = cx.global_mut::<Runtime>().buffers.get_mut(&id)
        && page.source.is_some()
    {
        // Resolve at the next edit paint, after snippets and auto-pairs have
        // landed. Never capture the input string or the completion payload.
        page.pending_echo = Some((position, edits, kind, Instant::now()));
    }
}

fn input_site(buffer: &MultiBufferSnapshot, at: Anchor, kind: echo::Kind) -> Option<echo::Site> {
    if !at.is_valid(buffer) {
        return None;
    }
    let offset = at.to_offset(buffer);
    let before = buffer
        .reversed_chars_at(offset)
        .take(echo::LIMIT + 1)
        .take_while(|ch| echo::identifier(*ch))
        .map(char::len_utf8)
        .sum::<usize>();
    let after = if kind == echo::Kind::Completion {
        buffer
            .chars_at(offset)
            .take(echo::LIMIT + 1)
            .take_while(|ch| echo::identifier(*ch))
            .map(char::len_utf8)
            .sum()
    } else {
        0
    };
    let range = offset.0.saturating_sub(before)..offset.0.saturating_add(after);
    (range.len() <= echo::LIMIT && !range.is_empty()).then_some(echo::Site { range, kind })
}

fn echo_text(buffer: &MultiBufferSnapshot, site: &echo::Site, python: bool) -> Option<String> {
    let start = MultiBufferOffset(site.range.start);
    let end = MultiBufferOffset(site.range.end);
    if !(2..=echo::LIMIT).contains(&site.range.len())
        || end > buffer.len()
        || buffer.clip_offset(start, crate::Bias::Left) != start
        || buffer.clip_offset(end, crate::Bias::Left) != end
        || buffer
            .reversed_chars_at(start)
            .next()
            .is_some_and(echo::identifier)
        || buffer.chars_at(end).next().is_some_and(echo::identifier)
    {
        return None;
    }
    let word = buffer.text_for_range(start..end).collect::<String>();
    if !word.is_ascii()
        || !word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
    {
        return None;
    }
    let point = buffer.offset_to_point(start);
    if point.column > 512 {
        return None;
    }
    let prefix = buffer
        .text_for_range(MultiBufferOffset(start.0.saturating_sub(point.column as usize))..start)
        .collect::<String>();
    if !echo::plain_prefix(&prefix, python) {
        return None;
    }
    if let Some((node, _)) = buffer.syntax_ancestor(start..start + 1usize) {
        for ancestor in std::iter::successors(Some(node), |node| node.parent()).take(32) {
            let kind = ancestor.kind();
            if [
                "comment",
                "string",
                "char_literal",
                "regex",
                "heredoc",
                "template_text",
            ]
            .iter()
            .any(|s| kind.contains(s))
            {
                return None;
            }
        }
    }
    Some(word)
}

fn update_echoes(
    page: &mut Page,
    buffer: &MultiBufferSnapshot,
    context: &motion::ContextMap,
    settings: Preferences,
    visible: bool,
    edited: bool,
    scrolled: bool,
    now: Instant,
) {
    let pending = page.pending_echo.take();
    if !visible
        || !settings.word_echoes
        || scrolled
        || page
            .last
            .is_none_or(|last| now.saturating_duration_since(last) > Duration::from_secs(1))
    {
        page.echoes = echo::State::default();
        page.field.clear_echoes();
        // A newline can scroll the viewport and complete a word in the same edit.
        if !visible || !settings.word_echoes || !edited {
            return;
        }
    }
    let clock = page.motion.clock;
    let sources = settings.echo_sources();
    let python = page.language == 1;
    let state = &mut page.echoes;
    // Retire a stale word on the very paint that shows a deletion, even
    // before the project's asynchronous symbol index catches up.
    state.prune(clock, sources, |entry| {
        !edited || echo_text(buffer, &entry.site, python).as_deref() == Some(entry.text.as_ref())
    });
    if settings.paused {
        return;
    }
    let duration = settings.echo_duration.clamp(16, 60) as f32 * 0.1;
    if let Some((anchor, edits, kind, at)) = pending
        && buffer.edit_count() != edits
        && now.saturating_duration_since(at) < Duration::from_millis(600)
        && kind.enabled(sources)
        && let Some((_, y)) = context.cursor
        && let Some(site) = input_site(buffer, anchor, kind)
        && let Some(name) = echo_text(buffer, &site, python)
    {
        state.launch(site, &name, y, clock, duration);
    }
    let target = if edited {
        None
    } else {
        context.echo_target.as_ref()
    };
    let site = target
        .map(|target| echo::Site {
            range: target.range.clone(),
            kind: if target.selected {
                echo::Kind::Selection
            } else {
                echo::Kind::Match
            },
        })
        .filter(|site| site.kind.enabled(sources));
    if let Some(site) = state.observe(site, clock)
        && let Some(target) = target
        && let Some(name) = echo_text(buffer, &site, python)
    {
        state.launch(site, &name, target.y, clock, duration);
    }
}

pub(crate) fn echo_targets(cx: &App) -> (bool, bool) {
    let s = cx.global::<Preferences>();
    if !s.word_echoes || !s.words || s.paused {
        return (false, false);
    }
    (s.echo_selection, s.echo_matches)
}

pub(crate) fn show_matches(cx: &App) -> bool {
    cx.global::<Preferences>().match_echo
}
pub(crate) fn show_diagnostics(cx: &App) -> bool {
    let s = cx.global::<Preferences>();
    s.radar && s.reactive
}
pub(crate) fn enabled(cx: &App) -> bool {
    cx.try_global::<Preferences>().is_some_and(|s| s.enabled)
        && cx.theme().name.as_ref() == "Matrix Signal"
}

pub(crate) fn window_frame(window: &Window, cx: &mut App) -> Option<motion::RainFrame> {
    let id = window.window_handle().window_id();
    let rain = cx
        .global_mut::<Runtime>()
        .windows
        .entry(id)
        .or_insert_with(|| {
            // GPUI refreshes on key-window changes, but an occluded window can
            // miss both ends of a focus change while it is not drawing.
            let listener = window.observe_window_visibility(move |_, window, cx| {
                if !window.is_visible() {
                    if cx.has_global::<Runtime>()
                        && let Some(rain) = cx.global_mut::<Runtime>().windows.get_mut(&id)
                    {
                        rain.fade = motion::WindowFade::default();
                    }
                } else if enabled(cx) {
                    window.refresh();
                }
            });
            RainWindow {
                fade: motion::WindowFade::default(),
                _visibility_listener: listener,
            }
        });
    if !window.is_visible() {
        return None;
    }
    rain.fade.frame(Instant::now(), window.is_window_active())
}

pub(crate) fn paint(
    editor: &Entity<Editor>,
    snapshot: &EditorSnapshot,
    frame: motion::RainFrame,
    bounds: Bounds<Pixels>,
    spans: &[Span],
    context: motion::ContextMap,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(project) = editor.read(cx).project().cloned() else {
        return;
    };
    let pid = project.entity_id();
    let id = editor.entity_id();
    let mut settings = *cx.global::<Preferences>();
    let now = Instant::now();
    let cursor = context.cursor;
    let scroll = context.scroll;
    track_project(&project, cx);
    if !cx.global::<Runtime>().buffers.contains_key(&id) {
        cx.global_mut::<Runtime>()
            .buffers
            .insert(id, Page::default());
        cx.observe_release(editor, move |_, cx| {
            if cx.has_global::<Runtime>() {
                let state = cx.global_mut::<Runtime>();
                state.buffers.remove(&id);
                state.pending.remove(&id);
            }
        })
        .detach();
    }
    if settings.save_sweep
        && let Some(handle) = editor.read(cx).buffer().read(cx).as_singleton()
        && cx.global::<Runtime>().buffers[&id]
            .save_listener
            .as_ref()
            .is_none_or(|(buffer, _)| *buffer != handle.entity_id())
    {
        let subscription = cx.subscribe(&handle, move |_, event: &BufferEvent, cx| {
            if matches!(event, BufferEvent::Saved)
                && cx.has_global::<Runtime>()
                && cx.global::<Preferences>().save_sweep
                && !cx.global::<Preferences>().paused
                && enabled(cx)
                && let Some(page) = cx.global_mut::<Runtime>().buffers.get_mut(&id)
            {
                page.motion.saved = Some(page.motion.clock);
            }
        });
        if let Some(page) = cx.global_mut::<Runtime>().buffers.get_mut(&id) {
            page.save_listener = Some((handle.entity_id(), subscription));
        }
    }
    let view = motion::ViewState {
        edits: snapshot.buffer_snapshot().edit_count(),
        scroll,
        cursor,
        selection: context.selection_range,
        matches: context.matches,
        viewport: [
            bounds.origin.x.into(),
            bounds.origin.y.into(),
            bounds.size.width.into(),
            bounds.size.height.into(),
        ],
    };
    let page = cx.global_mut::<Runtime>().buffers.entry(id).or_default();
    let (interacted, changed, scrolled) = view.changes(page.view.replace(view));
    let entering = page
        .last
        .is_none_or(|last| now.duration_since(last) > Duration::from_millis(400));
    let protect = settings.prioritize_typing && !settings.paused && window.is_window_active();
    if protect && (interacted || entering) {
        window.note_input_activity();
    }
    let busy = protect && window.input_priority_active();
    let allowed = can_read(&project, cx);
    if allowed && settings.project {
        refresh_index(&project, now, busy, cx)
    }
    let file_allowed = allowed && analyze(editor, snapshot, &project, busy, cx);
    #[cfg(target_os = "macos")]
    if settings.battery_saver
        && !settings.paused
        && cx
            .global::<Runtime>()
            .power_checked
            .is_none_or(|previous| now.duration_since(previous) > Duration::from_secs(10))
    {
        cx.global_mut::<Runtime>().power_checked = Some(now);
        let power = cx.background_spawn(async { gpui_apple::process_info::on_battery() });
        cx.spawn(async move |cx| {
            let battery = power.await;
            cx.update(|cx| {
                if cx.has_global::<Runtime>() {
                    cx.global_mut::<Runtime>().battery = battery;
                }
            });
        })
        .detach();
    }
    let constrained = cx.power_mode() == gpui::PowerMode::LowPower
        || matches!(
            cx.thermal_state(),
            gpui::ThermalState::Serious | gpui::ThermalState::Critical
        );
    settings.fps = motion::limited_rate(
        settings.fps,
        settings.battery_saver && cx.global::<Runtime>().battery,
        constrained,
    );
    let mut metadata_interval = None;
    let runtime = cx.global_mut::<Runtime>();
    let mut quiet = false;
    if let (Some(page), Some(library)) =
        (runtime.buffers.get_mut(&id), runtime.projects.get_mut(&pid))
    {
        if changed {
            page.pulse = Some(now);
            if settings.ripples
                && !settings.paused
                && let Some((x, y)) = cursor
                && page
                    .wave
                    .is_none_or(|(_, _, start)| page.motion.clock - start > 0.38)
            {
                page.wave = Some((x, y, page.motion.clock));
            }
            if !busy
                && file_allowed
                && let Some(word) = page.active.clone()
            {
                remember(page, library, word, now);
            }
        }
        if scrolled || !settings.ripples {
            page.wave = None;
        }
        if frame.opacity == 0. {
            page.last = None;
        }
        if !settings.paused {
            let dt = page
                .last
                .map_or(0., |t| now.duration_since(t).as_secs_f32().min(0.24));
            let area = (f32::from(bounds.size.height) * f32::from(bounds.size.width)).max(1.);
            let occupied = spans
                .iter()
                .map(|span| (span.end - span.start).max(0.) * (span.bottom - span.top))
                .sum::<f32>()
                / area;
            let moved = page.motion.previous != cursor;
            page.atmosphere.advance(
                dt,
                changed,
                scrolled,
                cursor,
                moved,
                window.is_window_active(),
            );
            page.motion.advance(motion::Step {
                dt,
                speed: settings.speed,
                depth: settings.depth,
                flicker: settings.flicker,
                adaptive: settings.adaptive,
                relaxation: settings.relaxation,
                typing: changed,
                scrolling: scrolled,
                selected: context.selection.is_some(),
                occupied,
                cursor,
                awake: window.is_window_active(),
            });
            page.time += dt * settings.name_speed.clamp(10, 200) as f32 / 100.;
            if settings.follow
                && settings.call_trace
                && file_allowed
                && !busy
                && !changed
                && !scrolled
                && cursor.is_some()
                && page.motion.trace.is_some()
                && page.active == page.focused
                && let Some(next) = page.follow.take(page.motion.clock, &page.words)
            {
                remember(page, library, next, now);
            }
            if !settings.cursor_wake {
                page.motion.wake = None;
            }
            if settings.call_trace && file_allowed {
                if page.active != page.focused {
                    page.focused = page.active.clone();
                    page.focus_since = page.motion.clock;
                    page.motion.trace = None;
                } else if page.motion.trace.is_none()
                    && !busy
                    && page.motion.clock - page.focus_since > 0.32
                    && let Some(word) = page.active.clone()
                    && let Some((_, y)) = cursor
                {
                    page.motion.trace = Some((y, page.motion.clock));
                    remember(page, library, word, now);
                }
            } else {
                page.focused = None;
                page.motion.trace = None;
            }
            if scrolled {
                page.motion.trace = None;
                page.focus_since = page.motion.clock;
            }
            quiet = settings.adaptive
                && page.motion.velocity < 0.15
                && settings.flicker < 40
                && page.motion.wake.is_none()
                && !changed;
        }
        update_echoes(
            page,
            snapshot.buffer_snapshot(),
            &context,
            settings,
            file_allowed && window.is_window_active(),
            changed,
            scrolled,
            now,
        );
        page.last = Some(now);
        let mut field = std::mem::take(&mut page.field);
        field.draw(
            &mut runtime.fonts,
            page,
            library,
            settings,
            frame.opacity,
            file_allowed,
            busy,
            now,
            bounds,
            spans,
            &context,
            window,
            if settings.paused || frame.transitioning {
                None
            } else {
                // GPUI applies priority across the composed window, even
                // when another pane reuses a cached full-rate scene.
                Some(match FramePacing::for_rain(settings.fps, false, quiet) {
                    FramePacing::Timed(interval) => interval,
                    FramePacing::Display => Duration::ZERO,
                })
            },
        );
        if field.accelerated && !frame.transitioning {
            let transient = page
                .echoes
                .live
                .iter()
                .any(|echo| page.motion.clock - echo.born < 0.8)
                || page.atmosphere.launch < 1.
                || page.motion.wake.is_some()
                || page
                    .motion
                    .saved
                    .is_some_and(|saved| page.motion.clock - saved < 1.3);
            metadata_interval = Some(motion::snapshot_interval(
                busy,
                transient,
                page.motion.velocity,
                quiet,
                settings.fps,
            ));
        }
        page.field = field;
    }
    if !frame.needs_redraw(settings.paused) {
        return;
    }
    let FramePacing::Timed(frame) = metadata_interval
        .map(FramePacing::Timed)
        .unwrap_or_else(|| FramePacing::for_rain(settings.fps, busy, quiet))
    else {
        // GPUI follows the window's current display link, including variable
        // refresh. A wall-clock timer here can miss every other refresh.
        window.request_animation_frame();
        return;
    };
    if let Some(page) = runtime.buffers.get_mut(&id) {
        page.frame_interval = Some(frame);
    }
    if runtime.pending.insert(id) {
        let weak = editor.downgrade();
        let timer = cx
            .background_executor()
            .timer(frame.saturating_sub(now.elapsed()));
        cx.spawn(async move |cx| {
            timer.await;
            // If the editor already painted for input, don't invalidate its view
            // again until the next animation deadline. Keep one timer per pane.
            loop {
                let wait = cx.update(|cx| {
                    let display_max = metadata_interval.is_none()
                        && cx.global::<Preferences>().fps == DISPLAY_MAX;
                    let runtime = cx.global_mut::<Runtime>();
                    if !display_max
                        && let Some(page) = runtime.buffers.get(&id)
                        && let Some(last) = page.last
                        && last > now
                        && let Some(interval) = page.frame_interval
                        && last.elapsed() < interval.mul_f32(0.8)
                    {
                        return Some(interval.saturating_sub(last.elapsed()));
                    }
                    runtime.pending.remove(&id);
                    if weak.upgrade().is_some() {
                        cx.notify(id)
                    }
                    None
                });
                let Some(wait) = wait else { break };
                cx.background_executor().timer(wait).await;
            }
        })
        .detach();
    }
}
