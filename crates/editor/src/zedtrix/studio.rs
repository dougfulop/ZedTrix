use super::{Preferences, RainStudio, change, motion, rain};
use gpui::{
    DismissEvent, EventEmitter, FocusHandle, Focusable, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, canvas, rgb,
};
use std::{cell::Cell, rc::Rc};
use ui::prelude::*;
use workspace::{ModalView, Workspace};

use db::kvp::KeyValueStore;
use util::ResultExt as _;

const MIX_KEY: &str = "zedtrix.favorite.v2";
struct Favorite(Option<Preferences>);
impl gpui::Global for Favorite {}

fn save_mix(s: Preferences, cx: &mut App) {
    if let Some(text) = serde_json::to_string(&s).log_err() {
        cx.set_global(Favorite(Some(s)));
        let db = KeyValueStore::global(cx);
        db::write_and_log(cx, move || async move {
            db.write_kvp(MIX_KEY.into(), text).await
        });
    }
}
fn recall(saved: Preferences, current: Preferences) -> Preferences {
    // Keep the current project access and visibility choices across recalls.
    Preferences {
        enabled: current.enabled,
        paused: current.paused,
        project: current.project,
        words: current.words,
        ..saved
    }
}
pub(super) fn init(cx: &mut App) {
    let mix = super::load_preferences(cx, MIX_KEY, "zedtrix.favorite.v1");
    cx.set_global(Favorite(mix));
    cx.observe_new(|workspace: &mut Workspace, _, _| {
        workspace.register_action(|workspace, _: &RainStudio, window, cx| {
            workspace.toggle_modal(window, cx, |window, cx| {
                let display_listener = cx.observe_window_display(window, |_, _, cx| cx.notify());
                Studio {
                    focus: cx.focus_handle(),
                    drag: None,
                    tab: 0,
                    _display_listener: display_listener,
                }
            });
        });
    })
    .detach();
}

const LIVE: u32 = 0x85f6bc;
const INK: u32 = 0xe5f7ef;
const SOFT: u32 = 0xa6c3b7;
const TRACK: u32 = 0x294139;
const BASE: u32 = 0x091912;
const CHIP: u32 = 0x152d23;
const PALETTES: [&str; 8] = [
    "Matrix Green",
    "Glacier Blue",
    "Amber",
    "Ultraviolet",
    "Jade and Cyan",
    "Solar Flare",
    "Ghost White",
    "Northern Lights",
];

#[derive(Clone, Copy, PartialEq)]
enum Dial {
    Speed,
    Flip,
    Names,
    Spread,
    Trail,
    Depth,
    Density,
    Opacity,
    Size,
    Shield,
    Glow,
    Calm,
    EchoStrength,
    EchoDuration,
}
impl Dial {
    fn spec(self, s: &mut Preferences) -> (&'static str, &mut u16, u16, u16) {
        match self {
            Self::Speed => ("Fall speed", &mut s.speed, 1, motion::MAX_SPEED),
            Self::Flip => ("Glyph changes", &mut s.flicker, 0, 300),
            Self::Names => ("Name animation", &mut s.name_speed, 10, 200),
            Self::Spread => ("Name frequency", &mut s.name_density, 10, 200),
            Self::Trail => ("Trail length", &mut s.trail, 25, 180),
            Self::Depth => ("Depth", &mut s.depth, 0, 100),
            Self::Density => ("Density", &mut s.density, 15, 100),
            Self::Opacity => ("Opacity", &mut s.opacity, 1, 100),
            Self::Size => ("Glyph size", &mut s.glyph, 14, 28),
            Self::Glow => ("Glow", &mut s.bloom, 0, 150),
            Self::EchoStrength => ("Echo brightness", &mut s.echo_strength, 25, 180),
            Self::EchoDuration => ("Echo duration", &mut s.echo_duration, 16, 60),
            Self::Calm => ("Slowdown", &mut s.relaxation, 0, 100),
            Self::Shield => ("Dim under code", &mut s.protection, 0, 100),
        }
    }
}

struct Studio {
    focus: FocusHandle,
    drag: Option<(Dial, f32, f32)>,
    tab: usize,
    _display_listener: gpui::Subscription,
}
impl Focusable for Studio {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl EventEmitter<DismissEvent> for Studio {}
impl ModalView for Studio {}

fn chip(id: impl Into<ElementId>, title: &'static str, active: bool) -> gpui::Stateful<Div> {
    h_flex()
        .id(id)
        .justify_center()
        .cursor_pointer()
        .rounded_md()
        .h(px(27.))
        .px(px(9.))
        .text_size(px(12.))
        .text_color(rgb(if active { BASE } else { INK }))
        .bg(rgb(if active { LIVE } else { CHIP }))
        .hover(move |style| style.bg(rgb(if active { 0xb9ffdc } else { TRACK })))
        .child(title)
}

impl Studio {
    fn slide(&self, x: f32, cx: &mut Context<Self>) {
        let Some((field, left, width)) = self.drag else {
            return;
        };
        let frac = ((x - left) / width.max(1.)).clamp(0., 1.);
        let mut s = *cx.global::<Preferences>();
        let (_, value, lo, hi) = field.spec(&mut s);
        let next = if field == Dial::Speed {
            motion::speed_at(frac)
        } else {
            lo + (frac * (hi - lo) as f32).round() as u16
        };
        if *value != next {
            *value = next;
            cx.set_global(s);
            cx.refresh_windows();
            cx.notify();
        }
    }
    fn finish(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            change(cx, |_| {});
        }
    }
    fn dial(field: Dial, mut settings: Preferences, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, current, lo, hi) = field.spec(&mut settings);
        let val = (*current).clamp(lo, hi);
        let frac = if field == Dial::Speed {
            motion::position(val)
        } else {
            (val - lo) as f32 / (hi - lo) as f32
        };
        let text = match field {
            Dial::Speed => motion::fall_pace(val),
            Dial::Flip | Dial::Names => motion::pace(val),
            Dial::EchoDuration => format!("{:.1} s", val as f32 / 10.),
            Dial::Size => format!("{val} px"),
            _ => format!("{val}%"),
        };
        let coords = Rc::new(Cell::new((0., 0.)));
        let measure = coords.clone();
        let track = div()
            .relative()
            .flex_1()
            .h(px(24.))
            .cursor_pointer()
            .child(
                div()
                    .absolute()
                    .top(px(10.))
                    .h(px(4.))
                    .w_full()
                    .rounded_full()
                    .bg(rgb(TRACK)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(10.))
                    .h(px(4.))
                    .w(relative(frac))
                    .rounded_full()
                    .bg(rgb(LIVE)),
            )
            .child(
                div()
                    .absolute()
                    .left(relative(frac))
                    .ml(px(-6.))
                    .top(px(6.))
                    .size(px(12.))
                    .rounded_full()
                    .bg(rgb(INK)),
            )
            .child(
                canvas(
                    move |bounds, _, _| {
                        measure.set((f32::from(bounds.left()), f32::from(bounds.size.width)));
                    },
                    |_, _, _, _| {},
                )
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let (left, width) = coords.get();
                    this.drag = Some((field, left, width));
                    this.slide(event.position.x.into(), cx);
                }),
            );
        h_flex()
            .w_full()
            .gap_3()
            .child(div().w(px(118.)).child(title))
            .child(track)
            .child(
                div()
                    .w(px(58.))
                    .text_right()
                    .text_color(rgb(LIVE))
                    .child(text),
            )
    }
    fn switch(
        title: &'static str,
        flag: fn(&mut Preferences) -> &mut bool,
        mut s: Preferences,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let on = *flag(&mut s);
        h_flex()
            .id(title)
            .flex_1()
            .h(px(28.))
            .gap_2()
            .rounded_md()
            .px_1()
            .hover(|style| style.bg(rgb(CHIP)))
            .cursor_pointer()
            .child(
                h_flex()
                    .w(px(24.))
                    .h(px(14.))
                    .px(px(2.))
                    .rounded_full()
                    .bg(rgb(if on { LIVE } else { TRACK }))
                    .when(on, |el| el.justify_end())
                    .child(div().size(px(10.)).rounded_full().bg(rgb(if on {
                        BASE
                    } else {
                        SOFT
                    }))),
            )
            .text_color(rgb(if on { INK } else { SOFT }))
            .child(title)
            .on_click(cx.listener(move |_, _, _, cx| {
                change(cx, |s| {
                    let v = flag(s);
                    *v = !*v;
                });
                cx.notify();
            }))
    }
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = *cx.global::<Preferences>();
        let favorite = cx.global::<Favorite>().0.map(|saved| recall(saved, s));
        let playing = s.enabled && !s.paused;
        let display_hz = window
            .refresh_interval(cx)
            .filter(|interval| !interval.is_zero())
            .map(|interval| interval.as_secs_f64().recip().round() as u32);
        let mut panel = v_flex().gap_1().w_full();
        macro_rules! pair {
            ($a:literal,$x:ident,$b:literal,$y:ident) => {
                h_flex()
                    .gap_2()
                    .child(Self::switch($a, |s| &mut s.$x, s, cx))
                    .child(Self::switch($b, |s| &mut s.$y, s, cx))
            };
        }
        match self.tab {
            0 => {
                for dial in [
                    Dial::Flip,
                    Dial::Names,
                    Dial::Spread,
                    Dial::Trail,
                    Dial::Depth,
                ] {
                    panel = panel.child(Self::dial(dial, s, cx));
                }
                panel = panel
                    .child(pair!(
                        "Adaptive motion",
                        adaptive,
                        "Idle breathing",
                        breathing
                    ))
                    .child(pair!(
                        "Prioritize input",
                        prioritize_typing,
                        "Dissolve names",
                        cascades
                    ))
                    .child(pair!(
                        "Metal rain",
                        metal,
                        "Limit on battery",
                        battery_saver
                    ));
            }
            1 => {
                for dial in [Dial::Opacity, Dial::Shield, Dial::Density, Dial::Size] {
                    panel = panel.child(Self::dial(dial, s, cx));
                }
                panel = panel
                    .child(
                        h_flex()
                            .gap_2()
                            .h(px(34.))
                            .justify_between()
                            .child(div().child(PALETTES[s.palette.min(7) as usize]))
                            .children(rain::TONES.iter().enumerate().map(|(i, colors)| {
                                h_flex()
                                    .id(("tone", i))
                                    .size(px(25.))
                                    .justify_center()
                                    .rounded_full()
                                    .cursor_pointer()
                                    .border_1()
                                    .border_color(rgb(if i == s.palette as usize {
                                        INK
                                    } else {
                                        BASE
                                    }))
                                    .hover(|el| el.border_color(rgb(SOFT)))
                                    .child(div().size(px(17.)).rounded_full().bg(rgb(colors[2])))
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        change(cx, |s| s.palette = i as u16);
                                        cx.notify();
                                    }))
                            })),
                    )
                    .child(
                        h_flex().gap_1().children(
                            ["Matrix", "Katakana", "Binary", "Hex"]
                                .into_iter()
                                .enumerate()
                                .map(|(i, title)| {
                                    chip(("abc", i), title, i == s.alphabet as usize)
                                        .flex_1()
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            change(cx, |s| s.alphabet = i as u16);
                                            cx.notify();
                                        }))
                                }),
                        ),
                    );
            }
            3 => {
                panel =
                    panel
                        .child(Self::dial(Dial::Glow, s, cx))
                        .child(Self::dial(Dial::Calm, s, cx))
                        .child(pair!(
                            "Gather letters",
                            convergence,
                            "Call sequences",
                            follow
                        ))
                        .child(pair!("Bright heads", lead, "Fast trails", showers))
                        .child(pair!("Curtain reveal", cold_open, "Idle glow", idle))
                        .child(pair!(
                            "Cursor spotlight",
                            cursor_lane,
                            "Quiet indents",
                            gutter_quiet
                        ))
                        .child(div().text_color(rgb(SOFT)).text_size(px(12.)).pt_1().child(
                            "Slowdown sets how strongly Adaptive motion responds to editing.",
                        ));
            }
            4 => {
                panel = panel
                    .child(pair!(
                        "Word echoes",
                        word_echoes,
                        "Column pulses",
                        echo_pulses
                    ))
                    .child(Self::dial(Dial::EchoStrength, s, cx))
                    .child(Self::dial(Dial::EchoDuration, s, cx))
                    .child(pair!(
                        "Typed words",
                        echo_typed,
                        "Completions",
                        echo_completion
                    ))
                    .child(pair!(
                        "Selections",
                        echo_selection,
                        "Highlights",
                        echo_matches
                    ))
                    .child(div().text_color(rgb(SOFT)).text_size(px(12.)).pt_1().child(
                        if !s.words {
                            "Turn on Names to show identifiers in the rain."
                        } else if !s.word_echoes {
                            "Word echoes are off. Your choices above are saved."
                        } else {
                            "Finish a word or select a name to see it in the rain."
                        },
                    ));
            }
            _ => {
                panel = panel
                    .child(pair!(
                        "Function spotlight",
                        spotlight,
                        "Follow method calls",
                        call_trace
                    ))
                    .child(pair!(
                        "Trace code edges",
                        contours,
                        "Syntax accents",
                        syntax
                    ))
                    .child(pair!(
                        "Protect selections",
                        contrast,
                        "Cursor wake",
                        cursor_wake
                    ))
                    .child(pair!("Save sweep", save_sweep, "Diagnostic beacons", radar))
                    .child(pair!(
                        "Language glyphs",
                        language_glyphs,
                        "Edit ripples",
                        ripples
                    ))
                    .child(pair!(
                        "Materialize names",
                        words,
                        "Include project files",
                        project
                    ))
                    .child(pair!("Match echoes", match_echo, "Task bursts", task_burst))
                    .child(pair!("React to activity", reactive, "Show rain", enabled));
            }
        }
        let mut presets = v_flex().gap_1();
        let scenes = [
            [
                (6, "Signal", 0x69fda1),
                (7, "Midnight", 0x68cece),
                (8, "Aurora Drift", 0xb2a1ff),
            ],
            [
                (0, "Still Water", 0x95baae),
                (1, "Drift", 0x9be5c5),
                (2, "Focus", 0x7fceb1),
            ],
            [
                (3, "Immersive", 0x67e995),
                (4, "Downpour", 0x34fa92),
                (5, "Storm", 0x9dffbe),
            ],
        ];
        for row in scenes {
            presets =
                presets.child(h_flex().gap_1().children(row.into_iter().map(
                    |(index, title, hue)| {
                        let active = s.is_scene(index);
                        let mut preset = s;
                        preset.scene(index);
                        let shape = match index {
                            0 | 7 => [3., 6., 4., 8.],
                            1 | 6 | 8 => [6., 11., 6., 9.],
                            2 | 3 => [9., 14., 7., 11.],
                            _ => [14., 8., 16., 12.],
                        };
                        h_flex()
                            .id(("preset", index))
                            .flex_1()
                            .gap(px(6.))
                            .rounded_md()
                            .h(px(31.))
                            .px(px(8.))
                            .bg(rgb(if active { 0x173e2c } else { 0x12271f }))
                            .border_1()
                            .border_color(rgb(if active { hue } else { 0x1b3329 }))
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(0x214335)))
                            .child(h_flex().items_start().gap(px(2.)).children(
                                shape.into_iter().map(|height| {
                                    div().h(px(height)).w(px(2.)).rounded_full().bg(rgb(hue))
                                }),
                            ))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(if active { LIVE } else { INK }))
                                    .child(title),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(rgb(if active { LIVE } else { SOFT }))
                                    .child(motion::fall_pace(preset.speed)),
                            )
                            .on_click(cx.listener(move |_, _, _, cx| {
                                change(cx, |s| s.scene(index));
                                cx.notify();
                            }))
                    },
                )));
        }
        v_flex()
            .elevation_3(cx)
            .id("rain-studio")
            .w(px(514.))
            .max_w(window.viewport_size().width - px(24.))
            .max_h((window.viewport_size().height - px(110.)).max(px(100.)))
            .overflow_y_scroll()
            .rounded_xl()
            .border_1()
            .border_color(rgb(TRACK))
            .bg(rgb(BASE))
            .p_4()
            .gap_3()
            .text_size(px(13.))
            .text_color(rgb(INK))
            .track_focus(&self.focus)
            .key_context("RainStudio")
            .on_action(cx.listener(|_, _: &menu::Cancel, _, cx| cx.emit(DismissEvent)))
            .on_key_down(cx.listener(|_, event: &gpui::KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if key.modifiers.control || key.modifiers.platform {
                    return;
                }
                let step = if key.modifiers.alt {
                    100
                } else if key.modifiers.shift {
                    10
                } else {
                    1
                };
                let amount = match key.key.as_str() {
                    "left" => -step,
                    "right" => step,
                    _ => return,
                };
                change(cx, |s| s.speed = motion::nudge(s.speed, amount));
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if event.dragging() {
                    this.slide(event.position.x.into(), cx)
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::finish))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::finish))
            .child(
                h_flex()
                    .gap_2()
                    .child(h_flex().gap(px(3.)).items_start().children(
                        [15., 23., 10., 18., 7.].into_iter().map(|height| {
                            div().w(px(3.)).h(px(height)).rounded_full().bg(rgb(LIVE))
                        }),
                    ))
                    .child(div().text_size(px(19.)).child("Rain Studio"))
                    .child(
                        div()
                            .text_color(rgb(SOFT))
                            .text_size(px(11.))
                            .child(if !s.enabled {
                                "Hidden"
                            } else if s.paused {
                                "Paused"
                            } else if s.adaptive {
                                "Adaptive"
                            } else {
                                "Steady"
                            }),
                    )
                    .child(div().flex_1())
                    .child(
                        chip(
                            "privacy",
                            if s.words { "Names on" } else { "Names off" },
                            false,
                        )
                        .on_click(cx.listener(|_, _, _, cx| {
                            change(cx, |s| s.words = !s.words);
                            cx.notify();
                        })),
                    )
                    .child(
                        chip("run", if playing { "Pause" } else { "Play" }, false).on_click(
                            cx.listener(move |_, _, _, cx| {
                                change(cx, |s| {
                                    s.enabled = true;
                                    s.paused = playing;
                                });
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        chip("done", "Done", true)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                    ),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(Self::dial(Dial::Speed, s, cx))
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                div()
                                    .w(px(118.))
                                    .text_color(rgb(SOFT))
                                    .text_size(px(11.))
                                    .child("Fine tune   ←  →"),
                            )
                            .children(
                                [
                                    ("slower", "−0.01", -10),
                                    ("fine-slower", "−0.001", -1),
                                    ("fine-faster", "+0.001", 1),
                                    ("faster", "+0.01", 10),
                                ]
                                .into_iter()
                                .map(|(id, label, amount)| {
                                    chip(id, label, false).on_click(cx.listener(
                                        move |_, _, _, cx| {
                                            change(cx, |s| {
                                                s.speed = motion::nudge(s.speed, amount)
                                            });
                                            cx.notify();
                                        },
                                    ))
                                }),
                            )
                            .child(div().flex_1())
                            .child(chip("normal", "1×", false).on_click(cx.listener(
                                |_, _, _, cx| {
                                    change(cx, |s| s.speed = motion::NORMAL_SPEED);
                                    cx.notify();
                                },
                            ))),
                    ),
            )
            .child(presets)
            .child(
                h_flex()
                    .gap_1()
                    .border_t_1()
                    .pt_3()
                    .border_color(rgb(TRACK))
                    .children(
                        ["Motion", "Appearance", "Code", "Effects", "Echoes"]
                            .into_iter()
                            .enumerate()
                            .map(|(tab, title)| {
                                chip(("tab", tab), title, self.tab == tab)
                                    .flex_1()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.tab = tab;
                                        cx.notify();
                                    }))
                            }),
                    ),
            )
            .child(panel)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .pt_2()
                    .border_t_1()
                    .border_color(rgb(TRACK))
                    .child(
                        chip(
                            "save-mix",
                            if favorite == Some(s) {
                                "Mix saved"
                            } else {
                                "Save mix"
                            },
                            false,
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            save_mix(s, cx);
                            cx.notify();
                        })),
                    )
                    .when_some(favorite, |el, mix| {
                        el.child(chip("recall-mix", "Recall", false).on_click(cx.listener(
                            move |_, _, _, cx| {
                                change(cx, |s| *s = recall(mix, *s));
                                cx.notify();
                            },
                        )))
                    })
                    .child(div().flex_1())
                    .child(
                        h_flex()
                            .gap(px(3.))
                            .flex_wrap()
                            .child(
                                div()
                                    .mr_1()
                                    .text_size(px(11.))
                                    .text_color(rgb(SOFT))
                                    .child("FPS"),
                            )
                            .children(
                                [(12, "12"), (24, "24"), (30, "30"), (45, "45"), (60, "60")]
                                    .into_iter()
                                    .map(|(rate, label)| {
                                        chip(("fps", usize::from(rate)), label, rate == s.fps)
                                            .px(px(6.))
                                            .on_click(cx.listener(move |_, _, _, cx| {
                                                change(cx, |s| s.fps = rate);
                                                cx.notify();
                                            }))
                                    }),
                            )
                            .child(
                                chip("display-max", "Display Max", s.fps == motion::DISPLAY_MAX)
                                    .px(px(7.))
                                    .when_some(display_hz, |button, rate| {
                                        button.child(
                                            div()
                                                .ml_1()
                                                .text_size(px(10.))
                                                .child(format!("{rate} Hz")),
                                        )
                                    })
                                    .on_click(cx.listener(|_, _, _, cx| {
                                        change(cx, |s| s.fps = motion::DISPLAY_MAX);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
    }
}
