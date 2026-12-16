use super::super::*;

fn lighting_button(
    id: (&'static str, usize),
    label: &'static str,
    action: std::sync::Arc<dyn Fn() -> Result<(), String> + Send + Sync>,
    cx: &mut Context<Dashboard>,
) -> impl IntoElement + 'static {
    div()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(gpui::rgb(BORDER))
        .bg(gpui::rgb(PANEL_2))
        .text_xs()
        .cursor_pointer()
        .hover(|style| style.bg(gpui::rgb(0x222a35)))
        .id(id)
        .on_click(cx.listener(move |this, _, _, cx| {
            let action = action.clone();
            Dashboard::run_control_action(
                this,
                cx,
                "Applying lighting change…",
                "Lighting value saved and read back.",
                move || action(),
            );
        }))
        .child(label)
}

fn run_lighting_action(
    cx: &mut Context<Dashboard>,
    success: &'static str,
    action: impl FnOnce() -> Result<u8, String> + Send + 'static,
) {
    let task = cx.background_executor().spawn(async move { action() });
    cx.spawn(async move |this, cx| {
        let result = task.await;
        let _ = this.update(cx, |this, cx| {
            match result {
                Ok(value) => {
                    this.brightness = Some(value);
                    this.lighting_message = success.into();
                }
                Err(error) => this.lighting_message = error,
            }
            cx.notify();
        });
    })
    .detach();
    // HID retries can take a moment, so let the current loading state render.
    cx.notify();
}

impl Dashboard {
    pub(in crate::ui) fn lighting_page(&self, cx: &mut Context<Self>) -> gpui::Div {
        let mut modes = Vec::new();
        for (idx, (label, mode)) in [
            ("Off", 0),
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
            ("Custom", 21),
        ]
        .into_iter()
        .enumerate()
        {
            modes.push(lighting_button(
                ("light-mode", idx),
                label,
                std::sync::Arc::new(move || {
                    crate::services::KeyboardService::set_lighting_mode(mode)
                }),
                cx,
            ));
        }
        let mut brightness_values = Vec::new();
        for value in 1..=9u8 {
            let label = match value {
                1 => "1 · dim",
                2 => "2",
                3 => "3",
                4 => "4",
                5 => "5 · mid",
                6 => "6",
                7 => "7",
                8 => "8",
                _ => "9 · max",
            };
            brightness_values.push(lighting_button(
                ("light-brightness", usize::from(value)),
                label,
                std::sync::Arc::new(move || {
                    crate::services::KeyboardService::set_lighting_brightness(value)
                }),
                cx,
            ));
        }
        let mut speeds = Vec::new();
        for value in 0..=4 {
            let label = ["1 · slowest", "2", "3", "4", "5 · fastest"][value as usize];
            speeds.push(lighting_button(
                ("light-speed", usize::from(value)),
                label,
                std::sync::Arc::new(move || {
                    crate::services::KeyboardService::set_lighting_speed(value)
                }),
                cx,
            ));
        }
        let color_modes = vec![
            lighting_button(
                ("light-colormode", 0),
                "Single color",
                std::sync::Arc::new(|| {
                    crate::services::KeyboardService::set_lighting_multicolor(false)
                }),
                cx,
            ),
            lighting_button(
                ("light-colormode", 1),
                "Multi-color",
                std::sync::Arc::new(|| {
                    crate::services::KeyboardService::set_lighting_multicolor(true)
                }),
                cx,
            ),
        ];
        let selected_mode = self
            .device_state
            .as_ref()
            .map(|state| state.effect_mode)
            .unwrap_or(1);
        let has_color_field = matches!(selected_mode, 1 | 2 | 4 | 5 | 7 | 8 | 10 | 11 | 12 | 13);
        let mut colors = Vec::new();
        if has_color_field {
            for (idx, (label, color)) in [
                ("Red", [255, 0, 0]),
                ("Green", [0, 255, 0]),
                ("Blue", [0, 0, 255]),
                ("White", [255, 255, 255]),
            ]
            .into_iter()
            .enumerate()
            {
                colors.push(lighting_button(
                    ("effect-color", idx),
                    label,
                    std::sync::Arc::new(move || {
                        crate::services::KeyboardService::set_effect_color(selected_mode, color)
                    }),
                    cx,
                ));
            }
        }
        let mut led_slots = Vec::new();
        for index in 0..126 {
            let color = self
                .device_state
                .as_ref()
                .and_then(|state| state.led_colors.get(index).copied())
                .unwrap_or(0x252b35);
            led_slots.push(
                div()
                    .id(("led-slot", index))
                    .w(px(24.))
                    .h(px(24.))
                    .rounded_sm()
                    .border_1()
                    .border_color(gpui::rgb(if index == self.selected_led {
                        GREEN
                    } else {
                        BORDER
                    }))
                    .bg(gpui::rgb(color))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_led = index;
                        cx.notify();
                    })),
            );
        }
        let mut led_colors = Vec::new();
        for (idx, (label, color)) in [
            ("Red", [255, 0, 0]),
            ("Green", [0, 255, 0]),
            ("Blue", [0, 0, 255]),
            ("White", [255, 255, 255]),
        ]
        .into_iter()
        .enumerate()
        {
            let index = self.selected_led;
            led_colors.push(lighting_button(
                ("led-color", idx),
                label,
                std::sync::Arc::new(move || {
                    crate::services::KeyboardService::set_per_key_color(index, color)
                }),
                cx,
            ));
        }
        let read = cx.listener(|this, _, _, cx| {
            this.lighting_message = "Reading current brightness…".into();
            run_lighting_action(
                cx,
                "Current steady-mode value read from the keyboard.",
                crate::services::KeyboardService::read_steady_brightness,
            );
        });
        let decrease = cx.listener(|this, _, _, cx| {
            this.lighting_message = "Applying brightness change…".into();
            run_lighting_action(
                cx,
                "Brightness updated and verified by full-block readback.",
                || crate::services::KeyboardService::adjust_steady_brightness(-1),
            );
        });
        let increase = cx.listener(|this, _, _, cx| {
            this.lighting_message = "Applying brightness change…".into();
            run_lighting_action(
                cx,
                "Brightness updated and verified by full-block readback.",
                || crate::services::KeyboardService::adjust_steady_brightness(1),
            );
        });
        let brightness = self
            .brightness
            .map(|value| format!("Level {value}/9"))
            .unwrap_or_else(|| "Not read yet".to_string());
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                lighting_section("Lighting effect", modes),
            )
            .child(
                lighting_section("Brightness · current mode (1–9)", brightness_values),
            )
            .child(
                lighting_section("Speed · current mode", speeds),
            )
            .child(
                lighting_section("Color mode · current effect", color_modes),
            )
            .when(has_color_field, |this| this.child(lighting_section("Color · current mode", colors)))
            .child(div().text_sm().text_color(gpui::rgb(MUTED)).child(self.control_message.clone()))
            .child(
                Self::surface()
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(Self::section_label("CUSTOM PER-LED RGB · 126 SLOTS"))
                    .child(div().text_sm().text_color(gpui::rgb(TEXT)).child(format!("Selected LED {}", self.selected_led)))
                    .child(div().flex().flex_wrap().gap_1().children(led_slots))
                    .child(div().flex().flex_wrap().gap_2().children(led_colors))
                    .child(div().text_xs().text_color(gpui::rgb(MUTED)).child("Applying a color switches to custom per-key mode (21) and updates via USB-C wired or 2.4 GHz receiver with full readback verification.")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(Self::section_label("LIGHTING"))
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui::rgb(TEXT))
                            .child("Steady lighting"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(gpui::rgb(MUTED))
                            .child("Adjust steady brightness level (1–9) or choose any effect, speed, single/multi-color mode, or per-key LED above."),
                    ),
            )
            .child(
                Self::surface()
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(gpui::rgb(TEXT))
                                            .child("Brightness"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui::rgb(MUTED))
                                            .child("Steady mode · changes apply to the keyboard"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_2xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui::rgb(GREEN))
                                    .child(brightness),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .child(
                                div()
                                    .id("lighting-read")
                                    .px_4()
                                    .py_3()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(gpui::rgb(BORDER))
                                    .bg(gpui::rgb(PANEL_2))
                                    .text_sm()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(gpui::rgb(0x222a35)))
                                    .on_click(read)
                                    .child("Read brightness"),
                            )
                            .child(
                                div()
                                    .id("lighting-down")
                                    .px_4()
                                    .py_3()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(gpui::rgb(BORDER))
                                    .bg(gpui::rgb(PANEL_2))
                                    .text_sm()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(gpui::rgb(0x222a35)))
                                    .on_click(decrease)
                                    .child("− 1 level"),
                            )
                            .child(
                                div()
                                    .id("lighting-up")
                                    .px_4()
                                    .py_3()
                                    .rounded_md()
                                    .bg(gpui::rgb(0x20372f))
                                    .text_sm()
                                    .text_color(gpui::rgb(GREEN))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(gpui::rgb(0x29483d)))
                                    .on_click(increase)
                                    .child("+ 1 level"),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(gpui::rgb(MUTED))
                            .child(self.lighting_message.clone()),
                    ),
            )
            .child(Self::quick_card(
                "PROTOCOL",
                "Full-block safe update",
                "Every lighting change reads back the written 128-byte performance, 490-byte effect color, or 378-byte per-key RGB block over USB-C or 2.4 GHz and restores the previous state if verification fails.",
                "G75 PRO",
            ))
    }
}

fn lighting_section(title: &'static str, buttons: Vec<impl IntoElement + 'static>) -> gpui::Div {
    Dashboard::surface()
        .p_5()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(TEXT))
                .child(title),
        )
        .child(div().flex().flex_wrap().gap_2().children(buttons))
}
