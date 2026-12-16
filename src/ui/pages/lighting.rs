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

impl Dashboard {
    pub(in crate::ui) fn lighting_page(&self, cx: &mut Context<Self>) -> gpui::Div {
        let active_mode = self
            .device_state
            .as_ref()
            .map(|s| s.effect_mode)
            .unwrap_or(1);
        let active_brightness = self
            .device_state
            .as_ref()
            .map(|s| s.brightness)
            .or(self.brightness)
            .unwrap_or(5);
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

        let mut effect_buttons = Vec::new();
        for (idx, (label, mode)) in [
            ("Off", 0u8),
            ("Steady", 1),
            ("Breathing", 2),
            ("Rainbow", 3),
            ("Reactive", 4),
            ("Rain", 5),
            ("Ripple", 7),
            ("Stars", 8),
            ("Stream", 10),
            ("Wave", 11),
            ("Shadow", 12),
            ("Sine", 13),
            ("Pinwheel", 15),
            ("Waterfall", 16),
            ("Bloom", 17),
            ("Custom (Per-Key)", 21),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = active_mode == mode;
            let colors: &[u32] = match mode {
                0 => &[BORDER_STRONG],
                3 => &[0xf04f68, 0xf1a63a, 0x36a875, 0x2898d0, 0x8056c9],
                21 => &[0x0757df, 0x34a879, 0xf0a33a, 0xdd4e73],
                _ => &[0x0757df, 0x4e8cf0, 0x8cb5ff],
            };
            let mut preview_bars = Vec::new();
            for (bar_index, color) in colors.iter().copied().enumerate() {
                preview_bars.push(
                    div()
                        .w(px(if colors.len() == 1 { 42. } else { 12. }))
                        .h(px([10., 17., 13., 20., 12.][bar_index % 5]))
                        .rounded_sm()
                        .bg(gpui::rgb(color)),
                );
            }
            effect_buttons.push(
                div()
                    .id(("light-mode", idx))
                    .w(px(120.))
                    .h(px(82.))
                    .px_2()
                    .py_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(gpui::rgb(if selected { ACCENT } else { BORDER }))
                    .bg(gpui::rgb(if selected { ACCENT_SURFACE } else { PANEL }))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(|s| {
                        s.border_color(gpui::rgb(ACCENT))
                            .bg(gpui::rgb(ACCENT_SURFACE))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        Self::run_control_action(
                            this,
                            cx,
                            "Switching lighting effect…",
                            "Lighting effect updated and verified.",
                            move || crate::services::KeyboardService::set_lighting_mode(mode),
                        );
                    }))
                    .child(
                        div()
                            .h(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(3.))
                            .children(preview_bars),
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

        let mut brightness_buttons = Vec::new();
        for level in 1..=9u8 {
            brightness_buttons.push(Self::pill_button(
                ("light-bri", usize::from(level)),
                format!("{level}"),
                active_brightness == level,
                move |this, cx| {
                    Self::run_control_action(
                        this,
                        cx,
                        "Updating brightness level…",
                        "Brightness saved and verified.",
                        move || crate::services::KeyboardService::set_lighting_brightness(level),
                    );
                },
                cx,
            ));
        }

        let mut speed_buttons = Vec::new();
        for speed in 0..=4u8 {
            let label = match speed {
                0 => "1 · Slow",
                4 => "5 · Fast",
                _ => ["1", "2", "3", "4", "5"][speed as usize],
            };
            speed_buttons.push(Self::pill_button(
                ("light-spd", usize::from(speed)),
                label,
                active_speed == speed,
                move |this, cx| {
                    Self::run_control_action(
                        this,
                        cx,
                        "Updating animation speed…",
                        "Animation speed saved and verified.",
                        move || crate::services::KeyboardService::set_lighting_speed(speed),
                    );
                },
                cx,
            ));
        }

        let color_modes = vec![
            Self::pill_button(
                ("light-cmode", 0),
                "Single Color",
                !active_multi,
                |this, cx| {
                    Self::run_control_action(
                        this,
                        cx,
                        "Switching to single color…",
                        "Single color mode enabled.",
                        || crate::services::KeyboardService::set_lighting_multicolor(false),
                    );
                },
                cx,
            ),
            Self::pill_button(
                ("light-cmode", 1),
                "Multi-Color",
                active_multi,
                |this, cx| {
                    Self::run_control_action(
                        this,
                        cx,
                        "Switching to multi-color…",
                        "Multi-color cycle enabled.",
                        || crate::services::KeyboardService::set_lighting_multicolor(true),
                    );
                },
                cx,
            ),
        ];

        let has_color_field = matches!(active_mode, 1 | 2 | 4 | 5 | 7 | 8 | 10 | 11 | 12 | 13);
        let mut effect_color_buttons = Vec::new();
        for (idx, (label, rgb)) in COLOR_SWATCHES.into_iter().enumerate() {
            let swatch_hex = color_u32(rgb);
            let active = !active_multi && active_effect_color == Some(swatch_hex);
            effect_color_buttons.push(
                div()
                    .id(("eff-color", idx))
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(gpui::rgb(if active { ACCENT_BRIGHT } else { BORDER }))
                    .bg(gpui::rgb(if active { ACCENT_SURFACE } else { PANEL_2 }))
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(|s| s.bg(gpui::rgb(PANEL_HOVER)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        Self::run_control_action(
                            this,
                            cx,
                            "Updating effect color & single-color mode…",
                            "Effect color saved (multi-color automatically switched to single color).",
                            move || {
                                crate::services::KeyboardService::set_effect_color(active_mode, rgb)
                            },
                        );
                    }))
                    .child(div().w(px(12.)).h(px(12.)).rounded_full().bg(gpui::rgb(swatch_hex)))
                    .child(div().text_xs().text_color(gpui::rgb(TEXT)).child(label)),
            );
        }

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
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(gpui::rgb(if selected { ACCENT_BRIGHT } else { BORDER }))
                    .bg(gpui::rgb(if selected { ACCENT_SURFACE } else { PANEL_2 }))
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .hover(|s| s.bg(gpui::rgb(PANEL_HOVER)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.rgb_brush = rgb;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(px(12.))
                            .h(px(12.))
                            .rounded_full()
                            .border_1()
                            .border_color(gpui::rgb(BORDER_STRONG))
                            .bg(gpui::rgb(hex)),
                    )
                    .child(div().text_xs().text_color(gpui::rgb(TEXT)).child(label)),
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
                    Self::run_control_action(
                        this,
                        cx,
                        "Painting key LED and enabling Custom mode (21)…",
                        "Per-key LED updated and verified.",
                        move || crate::services::KeyboardService::set_per_key_color(slot, brush),
                    );
                } else {
                    cx.notify();
                }
            },
            cx,
        );

        let selected_key_label = physical_key(self.selected_led)
            .map(|k| k.label)
            .unwrap_or("LED");
        let selected_slot = self.selected_led;

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(gpui::rgb(TEXT)).child("Lighting effect"))
                            .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(format!(
                                "{} · brightness {}/9 · {}",
                                self.device_state.as_ref().map(|s| s.effect_name).unwrap_or("Not synced"),
                                active_brightness,
                                if active_multi { "Multi-color" } else { "Single color" }
                            ))),
                    )
                    .child(div().flex().flex_wrap().gap_3().children(effect_buttons)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_4()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(280.))
                            .p_4()
                            .rounded_lg()
                            .border_1()
                            .border_color(gpui::rgb(BORDER))
                            .bg(gpui::rgb(PANEL))
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(Self::section_label("BRIGHTNESS"))
                            .child(div().flex().flex_wrap().gap_2().children(brightness_buttons)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(280.))
                            .p_4()
                            .rounded_lg()
                            .border_1()
                            .border_color(gpui::rgb(BORDER))
                            .bg(gpui::rgb(PANEL))
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(Self::section_label("MOTION & COLOR"))
                            .child(div().flex().flex_wrap().gap_2().children(speed_buttons))
                            .child(div().flex().flex_wrap().gap_2().children(color_modes)),
                    ),
            )
            .when(has_color_field, |page| {
                page.child(
                    div()
                        .p_4()
                        .rounded_lg()
                        .border_1()
                        .border_color(gpui::rgb(BORDER))
                        .bg(gpui::rgb(PANEL))
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(Self::section_label("EFFECT COLOR"))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(gpui::rgb(MUTED))
                                        .child("Choosing a swatch switches to single color."),
                                ),
                        )
                        .child(div().flex().flex_wrap().gap_2().children(effect_color_buttons)),
                )
            })
            .child(
                div()
                    .p_4()
                    .rounded_lg()
                    .border_1()
                    .border_color(gpui::rgb(BORDER))
                    .bg(gpui::rgb(PANEL))
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(Self::section_label("PER-KEY LIGHTING"))
                                    .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(format!(
                                        "Selected: {} (LED slot {:02}) · Choose a brush color and click any physical key",
                                        selected_key_label, selected_slot
                                    ))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(Self::pill_button(
                                        ("rgb-paint-toggle", 0),
                                        if self.paint_on_click { "Paint on click · On" } else { "Paint on click · Off" },
                                        self.paint_on_click,
                                        |this, cx| {
                                            this.paint_on_click = !this.paint_on_click;
                                            cx.notify();
                                        },
                                        cx,
                                    ))
                                    .child(Self::primary_button(
                                        ("rgb-paint-one", 1),
                                        format!("Paint '{}'", selected_key_label),
                                        move |this, cx| {
                                            Self::run_control_action(
                                                this,
                                                cx,
                                                "Painting selected key LED…",
                                                "Key LED painted and verified.",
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
                                    .child(Self::pill_button(
                                        ("rgb-fill-all", 2),
                                        "Fill All Keys",
                                        false,
                                        move |this, cx| {
                                            Self::run_control_action(
                                                this,
                                                cx,
                                                "Painting all keys in Custom mode…",
                                                "All keys painted and verified.",
                                                move || {
                                                    crate::services::KeyboardService::set_all_per_key_colors(
                                                        brush,
                                                    )
                                                },
                                            );
                                        },
                                        cx,
                                    ))
                                    .child(Self::pill_button(
                                        ("rgb-clear-all", 3),
                                        "Clear All (Off)",
                                        false,
                                        |this, cx| {
                                            Self::run_control_action(
                                                this,
                                                cx,
                                                "Turning off all custom per-key LEDs…",
                                                "All custom LEDs turned off.",
                                                || {
                                                    crate::services::KeyboardService::set_all_per_key_colors(
                                                        [0, 0, 0],
                                                    )
                                                },
                                            );
                                        },
                                        cx,
                                    )),
                            ),
                    )
                    .child(div().flex().flex_wrap().gap_2().children(brush_buttons))
                    .child(keyboard_rgb),
            )
    }
}
