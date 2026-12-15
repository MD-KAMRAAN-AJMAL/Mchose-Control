use super::super::*;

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
            .map(|value| format!("{value}%"))
            .unwrap_or_else(|| "Not read yet".to_string());
        div()
            .flex()
            .flex_col()
            .gap_5()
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
                            .child("This wired brightness control has been verified on the connected keyboard."),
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
                                    .child("− 1%"),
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
                                    .child("+ 1%"),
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
                "The app reads the full performance block, changes only the brightness byte, then verifies every byte after writing. Other lighting effects are still locked pending validation.",
                "STEADY MODE",
            ))
    }
}
