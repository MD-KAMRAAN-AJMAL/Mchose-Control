use super::super::components::KeyboardViewMode;
use super::super::keyboard_layout::physical_key;
use super::super::*;

const COLOR_SWATCHES: [(&str, [u8; 3]); 9] = [
    ("Red", [255, 0, 0]),
    ("Orange", [255, 130, 0]),
    ("Yellow", [255, 230, 0]),
    ("Green", [0, 255, 0]),
    ("Cyan", [0, 255, 255]),
    ("Blue", [0, 83, 255]),
    ("Purple", [170, 0, 255]),
    ("Pink", [255, 0, 170]),
    ("White", [255, 255, 255]),
];

fn color_u32(rgb: [u8; 3]) -> u32 {
    (u32::from(rgb[0]) << 16) | (u32::from(rgb[1]) << 8) | u32::from(rgb[2])
}

/// Cobalt in the single selection accent hue at a given opacity, so effect
/// previews stay in the shared palette instead of hard-coding extra hexes.
fn cobalt(alpha: f32) -> gpui::Hsla {
    gpui::Hsla::from(gpui::rgb(ACCENT)).opacity(alpha)
}

fn preview_dot(size: f32, alpha: f32) -> gpui::Div {
    div()
        .w(px(size))
        .h(px(size))
        .rounded_full()
        .bg(cobalt(alpha))
}

fn preview_bar(width: f32, height: f32, alpha: f32) -> gpui::Div {
    div()
        .w(px(width))
        .h(px(height))
        .rounded_full()
        .bg(cobalt(alpha))
}

/// Display label for a lighting effect mode. `custom_mode` is model-specific
/// (21 for most models, 19 for group B).
fn effect_label(mode: u8, custom_mode: u8) -> &'static str {
    if mode == custom_mode {
        return "Custom (Per-Key)";
    }
    match mode {
        0 => "Off",
        1 => "Steady",
        2 => "Breathing",
        3 => "Rainbow",
        4 => "Reactive",
        5 => "Rain",
        6 => "Rainbow Wheel",
        7 => "Ripple",
        8 => "Stars",
        10 => "Stream",
        11 => "Wave",
        12 => "Shadow",
        13 | 14 => "Sine",
        15 => "Pinwheel",
        16 => "Waterfall",
        17 => "Bloom",
        _ => "Effect",
    }
}

/// Miniature, effect-specific motion graphic shown on each lighting tile.
/// Every effect gets its own silhouette so the grid reads at a glance.
fn effect_preview(mode: u8, custom_mode: u8, selected: bool) -> gpui::Div {
    let stage = div()
        .relative()
        .w_full()
        .h(px(38.))
        .rounded_lg()
        .bg(gpui::rgb(if selected { PANEL } else { PANEL_2 }))
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden();

    match mode {
        // Off — a quiet, unlit ring.
        0 => stage.child(
            div()
                .w(px(24.))
                .h(px(24.))
                .rounded_full()
                .border_1()
                .border_color(gpui::rgb(BORDER_STRONG))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(6.))
                        .h(px(6.))
                        .rounded_full()
                        .bg(gpui::rgb(BORDER_STRONG)),
                ),
        ),
        // Steady — one constant, glowing bar.
        1 => stage.child(
            div()
                .w(px(72.))
                .h(px(20.))
                .rounded_full()
                .bg(cobalt(0.12))
                .flex()
                .items_center()
                .justify_center()
                .child(preview_bar(54., 6., 1.0)),
        ),
        // Breathing — a soft halo that swells around a bright core.
        2 => stage.child(
            div()
                .w(px(26.))
                .h(px(26.))
                .rounded_full()
                .bg(cobalt(0.12))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(18.))
                        .h(px(18.))
                        .rounded_full()
                        .bg(cobalt(0.28))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(preview_dot(9., 1.0)),
                ),
        ),
        // Rainbow — spectrum strip drawn from the hardware color palette.
        3 => {
            let mut segments = Vec::new();
            for idx in [0usize, 1, 2, 3, 5, 6] {
                segments.push(
                    div()
                        .w(px(11.))
                        .h(px(8.))
                        .bg(gpui::rgb(color_u32(COLOR_SWATCHES[idx].1))),
                );
            }
            stage.child(
                div()
                    .flex()
                    .rounded_full()
                    .overflow_hidden()
                    .children(segments),
            )
        }
        // Reactive — the pressed key lights up between idle neighbors.
        4 => stage.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().w(px(12.)).h(px(12.)).rounded_md().bg(cobalt(0.22)))
                .child(
                    div()
                        .w(px(20.))
                        .h(px(20.))
                        .rounded_lg()
                        .bg(cobalt(0.16))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .w(px(12.))
                                .h(px(12.))
                                .rounded_md()
                                .bg(gpui::rgb(ACCENT)),
                        ),
                )
                .child(div().w(px(12.)).h(px(12.)).rounded_md().bg(cobalt(0.22))),
        ),
        // Rain — staggered vertical drops.
        5 => {
            let drops = [
                (10., 6., 0.35),
                (18., 0., 0.9),
                (14., 3., 0.65),
                (8., 13., 0.45),
            ];
            let mut bars = Vec::new();
            for (height, top, alpha) in drops {
                bars.push(
                    div()
                        .w(px(3.))
                        .h(px(height))
                        .mt(px(top))
                        .rounded_full()
                        .bg(cobalt(alpha)),
                );
            }
            stage.child(
                div()
                    .h(px(24.))
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .children(bars),
            )
        }
        // Rainbow Wheel — colored spokes around a lit hub.
        6 => {
            let spokes = [
                (64., 19., 0usize),
                (58., 29., 1),
                (46., 29., 2),
                (40., 19., 3),
                (46., 9., 4),
                (58., 9., 5),
            ];
            let mut dots = Vec::new();
            for (left, top, idx) in spokes {
                dots.push(
                    div()
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(6.))
                        .h(px(6.))
                        .rounded_full()
                        .bg(gpui::rgb(color_u32(COLOR_SWATCHES[idx].1))),
                );
            }
            stage
                .child(
                    div()
                        .absolute()
                        .left(px(49.))
                        .top(px(16.))
                        .w(px(6.))
                        .h(px(6.))
                        .rounded_full()
                        .bg(gpui::rgb(ACCENT)),
                )
                .children(dots)
        }
        // Ripple — concentric rings spreading from a lit center.
        7 => stage.child(
            div()
                .w(px(28.))
                .h(px(28.))
                .rounded_full()
                .border_1()
                .border_color(cobalt(0.22))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(18.))
                        .h(px(18.))
                        .rounded_full()
                        .border_1()
                        .border_color(cobalt(0.55))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(preview_dot(8., 1.0)),
                ),
        ),
        // Stars — scattered twinkling points.
        8 => {
            let stars = [
                (14., 9., 3., 0.45),
                (28., 23., 4., 0.85),
                (43., 7., 2.5, 0.6),
                (58., 20., 4., 1.0),
                (73., 11., 3., 0.7),
                (89., 25., 2.5, 0.5),
            ];
            let mut dots = Vec::new();
            for (left, top, size, alpha) in stars {
                dots.push(
                    div()
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(size))
                        .h(px(size))
                        .rounded_full()
                        .bg(cobalt(alpha)),
                );
            }
            stage.children(dots)
        }
        // Stream — two rows of light flowing in opposite directions.
        10 => {
            let row = |segments: [(f32, f32); 3]| -> gpui::Div {
                let mut strip = div().flex().items_center().gap(px(2.));
                for (width, alpha) in segments {
                    strip = strip.child(
                        div()
                            .w(px(width))
                            .h(px(4.))
                            .rounded_full()
                            .bg(cobalt(alpha)),
                    );
                }
                strip
            };
            stage.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(row([(28., 0.9), (14., 0.45), (8., 0.2)]))
                    .child(row([(8., 0.2), (14., 0.45), (28., 0.9)])),
            )
        }
        // Wave — a symmetric crest of bars.
        11 => {
            let mut bars = Vec::new();
            for (height, alpha) in [(6., 0.4), (14., 0.7), (22., 1.0), (14., 0.7), (6., 0.4)] {
                bars.push(preview_bar(4., height, alpha));
            }
            stage.child(div().flex().items_center().gap(px(4.)).children(bars))
        }
        // Shadow — a lit key with offset trailing echoes.
        12 => stage
            .child(
                div()
                    .absolute()
                    .left(px(50.))
                    .top(px(18.))
                    .w(px(16.))
                    .h(px(16.))
                    .rounded_md()
                    .bg(cobalt(0.15)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(43.))
                    .top(px(12.))
                    .w(px(16.))
                    .h(px(16.))
                    .rounded_md()
                    .bg(cobalt(0.35)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(36.))
                    .top(px(6.))
                    .w(px(16.))
                    .h(px(16.))
                    .rounded_md()
                    .bg(gpui::rgb(ACCENT)),
            ),
        // Sine — dots tracing a smooth sine curve (mode 13 group A, 14 group B).
        13 | 14 => {
            let points = [
                (23., 22., 0.35),
                (32., 16., 0.6),
                (41., 11., 0.85),
                (50., 16., 1.0),
                (59., 22., 0.85),
                (68., 16., 0.6),
                (77., 11., 0.35),
            ];
            let mut dots = Vec::new();
            for (left, top, alpha) in points {
                dots.push(
                    div()
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(4.))
                        .h(px(4.))
                        .rounded_full()
                        .bg(cobalt(alpha)),
                );
            }
            stage.children(dots)
        }
        // Pinwheel — rotating blades around a hub.
        15 => stage
            .child(
                div()
                    .absolute()
                    .left(px(49.))
                    .top(px(4.))
                    .w(px(3.))
                    .h(px(11.))
                    .rounded_full()
                    .bg(cobalt(0.9)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(55.))
                    .top(px(17.))
                    .w(px(11.))
                    .h(px(3.))
                    .rounded_full()
                    .bg(cobalt(0.6)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(52.))
                    .top(px(23.))
                    .w(px(3.))
                    .h(px(11.))
                    .rounded_full()
                    .bg(cobalt(0.4)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(38.))
                    .top(px(18.))
                    .w(px(11.))
                    .h(px(3.))
                    .rounded_full()
                    .bg(cobalt(0.75)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(49.))
                    .top(px(16.))
                    .w(px(6.))
                    .h(px(6.))
                    .rounded_full()
                    .bg(gpui::rgb(ACCENT)),
            ),
        // Waterfall — bars stepping down from bright to dim.
        16 => {
            let mut bars = Vec::new();
            for (height, alpha) in [(24., 0.95), (18., 0.7), (12., 0.45), (6., 0.25)] {
                bars.push(preview_bar(5., height, alpha));
            }
            stage.child(div().flex().items_center().gap(px(4.)).children(bars))
        }
        // Bloom — petals radiating from a lit center.
        17 => stage
            .child(
                div()
                    .absolute()
                    .left(px(48.))
                    .top(px(7.))
                    .w(px(8.))
                    .h(px(8.))
                    .rounded_full()
                    .bg(cobalt(0.5)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(48.))
                    .top(px(23.))
                    .w(px(8.))
                    .h(px(8.))
                    .rounded_full()
                    .bg(cobalt(0.5)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(40.))
                    .top(px(15.))
                    .w(px(8.))
                    .h(px(8.))
                    .rounded_full()
                    .bg(cobalt(0.5)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(56.))
                    .top(px(15.))
                    .w(px(8.))
                    .h(px(8.))
                    .rounded_full()
                    .bg(cobalt(0.5)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(48.))
                    .top(px(15.))
                    .w(px(8.))
                    .h(px(8.))
                    .rounded_full()
                    .bg(gpui::rgb(ACCENT)),
            ),
        // Custom (Per-Key) — a 3×3 grid of individually colored LEDs.
        m if m == custom_mode => {
            let cells = [
                [Some(0usize), Some(3), Some(5)],
                [Some(5), None, Some(6)],
                [Some(4), Some(7), Some(2)],
            ];
            let mut grid = div().flex().flex_col().gap(px(2.));
            for row in cells {
                let mut row_el = div().flex().items_center().gap(px(2.));
                for cell in row {
                    let square = div().w(px(8.)).h(px(8.)).rounded_sm();
                    row_el = row_el.child(match cell {
                        Some(idx) => square.bg(gpui::rgb(color_u32(COLOR_SWATCHES[idx].1))),
                        None => square.bg(gpui::rgb(BORDER)),
                    });
                }
                grid = grid.child(row_el);
            }
            stage.child(grid)
        }
        _ => stage,
    }
}

impl Dashboard {
    pub(in crate::ui) fn lighting_page(&self, cx: &mut Context<Self>) -> gpui::Div {
        let active_mode = self
            .device_state
            .as_ref()
            .map(|s| s.effect_mode)
            .unwrap_or(1);
        let model = crate::model::active();
        let custom_mode = model.custom_light_mode;
        let caps = crate::services::lighting_capabilities(active_mode);
        let discrete_brightness = model.uses_discrete_brightness();
        let active_brightness = self
            .device_state
            .as_ref()
            .map(|s| s.brightness)
            .or(self.brightness)
            .unwrap_or(if discrete_brightness { 5 } else { 50 });
        let active_speed = self
            .device_state
            .as_ref()
            .map(|s| s.lighting_speed)
            .unwrap_or(2);
        let active_multi = self
            .device_state
            .as_ref()
            .is_some_and(|s| s.lighting_multicolor);
        let active_effect_color = self.device_state.as_ref().and_then(|s| {
            s.colors
                .iter()
                .find(|(m, _)| *m == active_mode)
                .map(|(_, c)| *c)
        });

        // ── Effect tiles ─────────────────────────────────────────────────────
        let mut effect_buttons = Vec::new();
        let effect_tiles: Vec<(&'static str, u8)> = model
            .effect_modes()
            .into_iter()
            .map(|mode| (effect_label(mode, custom_mode), mode))
            .collect();
        for (idx, (label, mode)) in effect_tiles.into_iter().enumerate() {
            let selected = active_mode == mode;
            effect_buttons.push(
                div()
                    .id(("light-mode", idx))
                    .relative()
                    .w(px(112.))
                    .h(px(86.))
                    .px_1()
                    .py_2()
                    .rounded_xl()
                    .border_1()
                    .border_color(gpui::rgb(if selected { ACCENT } else { BORDER }))
                    .bg(gpui::rgb(if selected { ACCENT_SURFACE } else { PANEL }))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(|s| {
                        s.border_color(gpui::rgb(ACCENT)).bg(gpui::rgb(if selected {
                            ACCENT_SURFACE
                        } else {
                            PANEL_HOVER
                        }))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        Self::enqueue_perf_op(
                            this,
                            cx,
                            crate::services::PerfOp::LightingMode(mode),
                            "Switching lighting effect…",
                            "Lighting effect updated.",
                        );
                    }))
                    .child(effect_preview(mode, custom_mode, selected))
                    .child(
                        div().w_full().flex().justify_center().child(
                            div()
                                .text_xs()
                                .font_weight(if selected {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(gpui::rgb(if selected { ACCENT } else { TEXT }))
                                .truncate()
                                .child(label),
                        ),
                    )
                    .when(selected, |tile| {
                        tile.child(
                            div()
                                .absolute()
                                .top(px(6.))
                                .right(px(6.))
                                .w(px(12.))
                                .h(px(12.))
                                .rounded_full()
                                .bg(gpui::rgb(ACCENT))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .w(px(4.))
                                        .h(px(4.))
                                        .rounded_full()
                                        .bg(gpui::rgb(PANEL)),
                                ),
                        )
                    }),
            );
        }

        let synced = self.device_state.is_some();
        let effect_name = self
            .device_state
            .as_ref()
            .map(|s| s.effect_name)
            .unwrap_or("Not synced");
        let brightness_compact = model.format_brightness_compact(active_brightness);
        let summary_text = if caps.multicolor {
            format!(
                "{effect_name} · Brightness {brightness_compact} · {}",
                if active_multi {
                    "Multi-color"
                } else {
                    "Single color"
                }
            )
        } else if active_mode == custom_mode {
            format!("{effect_name} · Brightness {brightness_compact} · Per-key colors")
        } else if active_mode == 0 {
            "Off · backlight disabled".to_string()
        } else {
            format!("{effect_name} · Brightness {brightness_compact} · Built-in spectrum")
        };
        let summary = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .w(px(7.))
                    .h(px(7.))
                    .rounded_full()
                    .bg(gpui::rgb(if synced { ACCENT } else { BORDER_STRONG })),
            )
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(gpui::rgb(MUTED))
                    .child(summary_text),
            );

        // ── Brightness + Motion & Color controls ─────────────────────────────
        let mut brightness_buttons = Vec::new();
        for &level in model.brightness_presets() {
            let label = if discrete_brightness {
                format!("{level}")
            } else {
                format!("{level}%")
            };
            brightness_buttons.push(div().flex_1().min_w(px(0.)).child(Self::pill_button(
                ("light-bri", usize::from(level)),
                label,
                active_brightness == level,
                move |this, cx| {
                    Self::enqueue_perf_op(
                        this,
                        cx,
                        crate::services::PerfOp::LightingBrightness(level),
                        "Updating brightness level…",
                        "Brightness updated.",
                    );
                },
                cx,
            )));
        }

        let mut speed_buttons = Vec::new();
        for speed in 0..=4u8 {
            speed_buttons.push(div().flex_1().min_w(px(0.)).child(Self::pill_button(
                ("light-spd", usize::from(speed)),
                format!("{}", speed + 1),
                active_speed == speed,
                move |this, cx| {
                    Self::enqueue_perf_op(
                        this,
                        cx,
                        crate::services::PerfOp::LightingSpeed(speed),
                        "Updating animation speed…",
                        "Animation speed updated.",
                    );
                },
                cx,
            )));
        }

        let color_modes = vec![
            div().flex_1().min_w(px(0.)).child(Self::pill_button(
                ("light-cmode", 0),
                "Single Color",
                !active_multi,
                |this, cx| {
                    Self::enqueue_perf_op(
                        this,
                        cx,
                        crate::services::PerfOp::LightingMulticolor(false),
                        "Switching to single color…",
                        "Single color mode enabled.",
                    );
                },
                cx,
            )),
            div().flex_1().min_w(px(0.)).child(Self::pill_button(
                ("light-cmode", 1),
                "Multi-Color",
                active_multi,
                |this, cx| {
                    Self::enqueue_perf_op(
                        this,
                        cx,
                        crate::services::PerfOp::LightingMulticolor(true),
                        "Switching to multi-color…",
                        "Multi-color mode enabled.",
                    );
                },
                cx,
            )),
        ];

        // ── Effect color swatches ────────────────────────────────────────────
        let has_color_field = caps.color;
        let mut effect_color_buttons = Vec::new();
        for (idx, (label, rgb)) in COLOR_SWATCHES.into_iter().enumerate() {
            let swatch_hex = color_u32(rgb);
            let active = !active_multi && active_effect_color == Some(swatch_hex);
            effect_color_buttons.push(
                div()
                    .id(("eff-color", idx))
                    .h(px(34.))
                    .px_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(gpui::rgb(if active { ACCENT } else { BORDER }))
                    .bg(gpui::rgb(if active { ACCENT_SURFACE } else { PANEL_2 }))
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(|s| {
                        s.border_color(gpui::rgb(if active { ACCENT } else { BORDER_STRONG }))
                            .bg(gpui::rgb(if active { ACCENT_SURFACE } else { PANEL_HOVER }))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        Self::run_patched_action(
                            this,
                            cx,
                            "Updating effect color…",
                            "Effect color updated · switched to single color.",
                            move || {
                                crate::services::KeyboardService::set_effect_color(active_mode, rgb)
                            },
                        );
                    }))
                    .child(
                        div()
                            .w(px(14.))
                            .h(px(14.))
                            .rounded_full()
                            .border_1()
                            .border_color(gpui::rgb(BORDER_STRONG))
                            .bg(gpui::rgb(swatch_hex)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(gpui::rgb(if active { ACCENT } else { TEXT }))
                            .child(label),
                    ),
            );
        }

        // ── Per-key RGB brush, actions and canvas ────────────────────────────
        let mut brush_buttons = Vec::new();
        for (idx, (label, rgb)) in COLOR_SWATCHES
            .into_iter()
            .chain(std::iter::once(("Off (Black)", [0, 0, 0])))
            .enumerate()
        {
            let selected = self.rgb_brush == rgb;
            let hex = color_u32(rgb);
            brush_buttons.push(
                div()
                    .id(("rgb-brush", idx))
                    .h(px(34.))
                    .px_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(gpui::rgb(if selected { ACCENT } else { BORDER }))
                    .bg(gpui::rgb(if selected { ACCENT_SURFACE } else { PANEL_2 }))
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(|s| {
                        s.border_color(gpui::rgb(if selected { ACCENT } else { BORDER_STRONG }))
                            .bg(gpui::rgb(if selected {
                                ACCENT_SURFACE
                            } else {
                                PANEL_HOVER
                            }))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.rgb_brush = rgb;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(14.))
                            .h(px(14.))
                            .rounded_full()
                            .border_1()
                            .border_color(gpui::rgb(BORDER_STRONG))
                            .bg(gpui::rgb(hex)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(gpui::rgb(if selected { ACCENT } else { TEXT }))
                            .child(label),
                    ),
            );
        }

        let brush = self.rgb_brush;
        let paint_on_click = self.paint_on_click;
        let keyboard_rgb = self.render_physical_keyboard(
            "light-kb",
            KeyboardViewMode::PerKeyRgb,
            self.selected_layer,
            move |this, key, cx| {
                this.selected_led = key.slot;
                if paint_on_click {
                    let slot = key.slot;
                    Self::run_patched_action(
                        this,
                        cx,
                        "Painting key LED…",
                        "Key LED updated.",
                        move || crate::services::KeyboardService::set_per_key_color(slot, brush),
                    );
                } else {
                    cx.notify();
                }
            },
            cx,
        );

        let selected_key_label = physical_key(self.selected_led)
            .map(|k| k.label.to_string())
            .unwrap_or_else(|| format!("LED {:03}", self.selected_led));
        let selected_slot = self.selected_led;

        let color_mode_chip = (if active_multi {
            Self::status_chip("Multi-color", MUTED, PANEL_2)
        } else {
            Self::status_chip("Single color", ACCENT, ACCENT_SURFACE)
        })
        .into_any_element();

        // ── Music Sync (wired-only host-driven per-key streaming) ────────────
        let music_sync_running = self.music_sync.is_some();
        let music_sync_stopping = self.music_sync_stopping;
        let wired = self.wired_connected();
        let music_options = self.music_sync_options;
        let music_progress = self.music_sync_progress;
        let music_status_chip = if music_sync_stopping {
            Self::status_chip("Restoring original lighting", AMBER, AMBER_SURFACE)
        } else if music_sync_running {
            if music_progress.capturing {
                Self::status_chip("Streaming", GREEN, GREEN_SURFACE)
            } else {
                Self::status_chip("Starting", ACCENT_BRIGHT, ACCENT_SURFACE)
            }
        } else if !wired {
            Self::status_chip("Wired only", MUTED, PANEL_2)
        } else {
            Self::status_chip("Ready · USB-C", GREEN, GREEN_SURFACE)
        }
        .into_any_element();

        let mut music_style_buttons = Vec::new();
        for style in crate::services::MusicStyle::ALL {
            music_style_buttons.push(div().flex_1().min_w(px(0.)).child(Self::pill_button(
                ("music-style", style.index()),
                style.label(),
                music_options.style == style,
                move |this, cx| {
                    let mut next = this.music_sync_options;
                    next.style = style;
                    this.set_music_sync_options(next, cx);
                },
                cx,
            )));
        }
        let mut music_equalizer_color_buttons = Vec::new();
        for color in crate::services::EqualizerColor::ALL {
            music_equalizer_color_buttons.push(div().flex_1().min_w(px(0.)).child(
                Self::pill_button(
                    ("music-equalizer-color", color.index()),
                    color.label(),
                    music_options.equalizer_color == color,
                    move |this, cx| {
                        let mut next = this.music_sync_options;
                        next.equalizer_color = color;
                        this.set_music_sync_options(next, cx);
                    },
                    cx,
                ),
            ));
        }
        let mut music_sensitivity_buttons = Vec::new();
        for (value, label) in [(0u8, "Low"), (1, "Medium"), (2, "High")] {
            music_sensitivity_buttons.push(div().flex_1().min_w(px(0.)).child(Self::pill_button(
                ("music-sensitivity", usize::from(value)),
                label,
                music_options.sensitivity == value,
                move |this, cx| {
                    let mut next = this.music_sync_options;
                    next.sensitivity = value;
                    this.set_music_sync_options(next, cx);
                },
                cx,
            )));
        }
        let mut music_brightness_buttons = Vec::new();
        for (value, label) in [(25u8, "25%"), (50, "50%"), (75, "75%"), (100, "100%")] {
            music_brightness_buttons.push(div().flex_1().min_w(px(0.)).child(Self::pill_button(
                ("music-brightness", usize::from(value)),
                label,
                music_options.brightness_pct == value,
                move |this, cx| {
                    let mut next = this.music_sync_options;
                    next.brightness_pct = value;
                    this.set_music_sync_options(next, cx);
                },
                cx,
            )));
        }
        let music_control = if music_sync_running {
            Self::danger_button(
                ("music-sync", 0),
                if music_sync_stopping {
                    "Stopping…"
                } else {
                    "Stop Music Sync"
                },
                |this, cx| this.stop_music_sync_action(cx),
                cx,
            )
        } else {
            Self::primary_button(
                ("music-sync", 1),
                "Start Music Sync",
                |this, cx| this.start_music_sync_action(cx),
                cx,
            )
        };
        let music_progress_row = music_sync_running.then(|| {
            let level_pct = (music_progress.level * 100.0).round() as u32;
            let peak_pct = (music_progress.peak_level * 100.0).round() as u32;
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(
                            if music_progress.capturing {
                                format!("{} frames streamed · ~25 fps", music_progress.frames_sent)
                            } else {
                                "Preparing audio capture and music overlay mode…".into()
                            },
                        ))
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(gpui::rgb(TEXT))
                                .child(format!(
                                    "Input level {level_pct:>3}% · peak {peak_pct:>3}%"
                                )),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(6.))
                        .rounded_full()
                        .bg(gpui::rgb(BORDER))
                        .when(music_progress.level > 0.0, |track| {
                            track.child(
                                div()
                                    .h(px(6.))
                                    .rounded_full()
                                    .bg(gpui::rgb(ACCENT))
                                    .w(gpui::relative(music_progress.level.clamp(0.0, 1.0))),
                            )
                        }),
                )
        });
        let music_message_color = match self.music_sync_status {
            OperationStatus::Error => (RED, RED_SURFACE),
            OperationStatus::Warning => (AMBER, AMBER_SURFACE),
            OperationStatus::Ok => (GREEN, GREEN_SURFACE),
            OperationStatus::Busy => (ACCENT_BRIGHT, ACCENT_SURFACE),
            OperationStatus::Idle => (MUTED, PANEL_2),
        };
        let music_sync_card = Self::card()
            .child(Self::card_header(
                "Music Sync",
                "Audio-reactive per-key lighting · wired USB-C only",
                Some(music_status_chip),
            ))
            .when(!wired, |card| {
                card.child(Self::notice(
                    crate::services::MUSIC_SYNC_WIRED_ONLY_MESSAGE,
                    AMBER,
                    AMBER_SURFACE,
                ))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(Self::section_label("STYLE"))
                    .child(div().flex().gap_1().children(music_style_buttons)),
            )
            .when(music_options.style == crate::services::MusicStyle::Equalizer, |card| {
                card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(Self::section_label("EQUALIZER COLOR"))
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .children(music_equalizer_color_buttons),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_4()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(Self::section_label("SENSITIVITY"))
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .children(music_sensitivity_buttons),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(Self::section_label("BRIGHTNESS"))
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .children(music_brightness_buttons),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(music_control)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.))
                            .text_xs()
                            .text_color(gpui::rgb(MUTED))
                            .child("Streams system output audio to the G75 Pro's per-key LEDs at about 25 fps over the wired 0x08 real-time channel. The original lighting mode is restored and verified on Stop, window close, and app quit."),
                    ),
            )
            .when_some(music_progress_row, |card, row| card.child(row))
            .when(!self.music_sync_message.is_empty(), |card| {
                card.child(Self::notice(
                    self.music_sync_message.clone(),
                    music_message_color.0,
                    music_message_color.1,
                ))
            });

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_5()
            // ── Lighting effect ──────────────────────────────────────────────
            .child(
                Self::card()
                    .child(Self::card_header(
                        "Lighting effect",
                        "Choose a lighting effect",
                        Some(summary.into_any_element()),
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_3()
                            .children(effect_buttons),
                    ),
            )
            // ── Brightness + Motion & Color ──────────────────────────────────
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_4()
                    .child(
                        Self::card()
                            .flex_1()
                            .min_w(px(300.))
                            .child(Self::card_header(
                                "Brightness",
                                if discrete_brightness {
                                    "Backlight level (1–9)"
                                } else {
                                    "Backlight level (0–100%)"
                                },
                                Some(
                                    Self::status_chip(
                                        model.format_brightness(active_brightness),
                                        ACCENT,
                                        ACCENT_SURFACE,
                                    )
                                    .into_any_element(),
                                ),
                            ))
                            .child(div().flex().gap_1().children(brightness_buttons))
                            .when(active_mode == 0, |card| {
                                card.child(
                                    div()
                                        .text_xs()
                                        .text_color(gpui::rgb(MUTED))
                                        .child("Backlight is off. Brightness applies once an effect is selected."),
                                )
                            }),
                    )
                    .child(
                        Self::card()
                            .flex_1()
                            .min_w(px(300.))
                            .child(Self::card_header(
                                "Motion & Color",
                                if caps.speed && caps.multicolor {
                                    "Animation speed (1–5) and color mode"
                                } else {
                                    "Speed and color options for this effect"
                                },
                                None,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(Self::section_label("SPEED"))
                                    .child(if caps.speed {
                                        div().flex().gap_1().children(speed_buttons)
                                    } else {
                                        div()
                                            .px_3()
                                            .py_2()
                                            .rounded_lg()
                                            .bg(gpui::rgb(PANEL_2))
                                            .text_xs()
                                            .text_color(gpui::rgb(MUTED))
                                            .child("No speed control for this effect.")
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(Self::section_label("COLOR MODE"))
                                    .child(if caps.multicolor {
                                        div().flex().gap_1().children(color_modes)
                                    } else {
                                        div()
                                            .px_3()
                                            .py_2()
                                            .rounded_lg()
                                            .bg(gpui::rgb(PANEL_2))
                                            .text_xs()
                                            .text_color(gpui::rgb(MUTED))
                                            .child(if active_mode == custom_mode {
                                                "Set individual key colors in Per-key RGB below."
                                            } else {
                                                "Fixed color palette."
                                            })
                                    }),
                            ),
                    ),
            )
            // ── Effect color (only for effects that support it) ──────────────
            .when(has_color_field, |page| {
                page.child(
                    Self::card()
                        .child(Self::card_header(
                            "Effect color",
                            "Switches to single-color mode.",
                            Some(color_mode_chip),
                        ))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .children(effect_color_buttons),
                        ),
                )
            })
            // ── Music Sync ───────────────────────────────────────────────────
            .child(music_sync_card)
            // ── Per-key RGB ──────────────────────────────────────────────────
            .child(
                Self::card()
                    .child(Self::card_header(
                        "Per-key RGB",
                        "Pick a brush, then click a key",
                        Some(
                            Self::status_chip(
                                format!("{selected_key_label} · LED {selected_slot:03}"),
                                ACCENT,
                                ACCENT_SURFACE,
                            )
                            .into_any_element(),
                        ),
                    ))
                    .when(active_mode != custom_mode, |card| {
                        card.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(6.))
                                        .h(px(6.))
                                        .rounded_full()
                                        .bg(gpui::rgb(ACCENT)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(gpui::rgb(MUTED))
                                        .child("Painting a key switches the keyboard to Custom (Per-Key) mode."),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(Self::section_label("BRUSH"))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_2()
                                    .children(brush_buttons),
                            ),
                    )
                    .child(Self::hairline())
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(Self::pill_button(
                                ("rgb-paint-toggle", 0),
                                if self.paint_on_click {
                                    "Paint on click · On"
                                } else {
                                    "Paint on click · Off"
                                },
                                self.paint_on_click,
                                |this, cx| {
                                    this.paint_on_click = !this.paint_on_click;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(Self::primary_button(
                                ("rgb-paint-one", 1),
                                format!("Paint {}", selected_key_label),
                                move |this, cx| {
                                    Self::run_patched_action(
                                        this,
                                        cx,
                                        "Painting selected key…",
                                        "Key LED updated.",
                                        move || {
                                            crate::services::KeyboardService::set_per_key_color(
                                                selected_slot,
                                                brush,
                                            )
                                        },
                                    );
                                },
                                cx,
                            ))
                            .child(Self::secondary_button(
                                ("rgb-fill-all", 2),
                                "Paint All Keys",
                                move |this, cx| {
                                    Self::run_patched_action(
                                        this,
                                        cx,
                                        "Painting all keys…",
                                        "All keys painted.",
                                        move || {
                                            crate::services::KeyboardService::set_all_per_key_colors(
                                                brush,
                                            )
                                        },
                                    );
                                },
                                cx,
                            ))
                            .child(Self::danger_button(
                                ("rgb-clear-all", 3),
                                "Clear All",
                                |this, cx| {
                                    Self::run_patched_action(
                                        this,
                                        cx,
                                        "Clearing per-key colors…",
                                        "Per-key colors cleared.",
                                        || {
                                            crate::services::KeyboardService::set_all_per_key_colors(
                                                [0, 0, 0],
                                            )
                                        },
                                    );
                                },
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(Self::section_label("LED INDEX"))
                            .child(Self::secondary_button(
                                ("rgb-led-prev", 4),
                                "− LED",
                                |this, cx| {
                                    this.selected_led = this.selected_led.saturating_sub(1);
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(Self::status_chip(
                                format!("LED {selected_slot:03}"),
                                ACCENT,
                                ACCENT_SURFACE,
                            ))
                            .child(Self::secondary_button(
                                ("rgb-led-next", 5),
                                "+ LED",
                                |this, cx| {
                                    this.selected_led = (this.selected_led + 1).min(125);
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                    .child(Self::notice(
                        "Click a key to select its LED slot, or use − LED / + LED.",
                        MUTED,
                        PANEL_2,
                    ))
                    .child(
                        div().w_full().flex().justify_center().child(
                            div()
                                .id(("light-kb-scroll", 0usize))
                                .max_w_full()
                                .min_w(px(0.))
                                .overflow_x_scroll()
                                .child(keyboard_rgb),
                        ),
                    ),
            )
    }
}
