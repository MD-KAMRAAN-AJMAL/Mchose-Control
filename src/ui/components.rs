use super::keyboard_layout::{G75_PRO_KEYS, PhysicalKey, decode_key_code};
use super::*;
use crate::services::KeyboardSnapshot;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyboardViewMode {
    Inspect,
    KeyMap,
    PerKeyRgb,
    MacroTarget,
}

impl Dashboard {
    pub(super) fn save_local_library(&mut self, cx: &mut Context<Dashboard>) {
        match self.library.save() {
            Ok(()) => {
                self.library_message =
                    "Saved to local library. Use Apply / Save to Keyboard to push changes to hardware."
                        .into();
            }
            Err(error) => self.library_message = error,
        }
        cx.notify();
    }

    pub(super) fn run_control_action(
        this: &mut Dashboard,
        cx: &mut Context<Dashboard>,
        pending: &'static str,
        success: &'static str,
        action: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        if this.action_busy {
            this.control_message = "Wait for the current keyboard operation to finish.".into();
            cx.notify();
            return;
        }
        this.action_busy = true;
        this.control_message = pending.into();
        let task = cx.background_executor().spawn(async move {
            action()?;
            let refreshed = crate::services::KeyboardService::read_control_state().ok();
            Ok::<_, String>(refreshed)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.action_busy = false;
                match result {
                    Ok(Some(snapshot)) => {
                        this.brightness = Some(snapshot.brightness);
                        this.device_state = Some(snapshot);
                        this.state_message = "Synced with live keyboard state.".into();
                        this.control_message = success.into();
                    }
                    Ok(None) => {
                        this.control_message = success.into();
                    }
                    Err(error) => this.control_message = error,
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn trigger_sync_state(&mut self, cx: &mut Context<Dashboard>) {
        if self.reading_state || self.action_busy {
            return;
        }
        self.reading_state = true;
        self.state_message = "Reading G75 Pro configuration blocks…".into();
        let task = cx
            .background_executor()
            .spawn(async { crate::services::KeyboardService::read_control_state() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.reading_state = false;
                match result {
                    Ok(state) => {
                        this.brightness = Some(state.brightness);
                        this.device_state = Some(state);
                        this.state_message = "Synced with live keyboard state.".into();
                        this.control_message = "Hardware state synced.".into();
                    }
                    Err(error) => {
                        this.state_message = error.clone();
                        this.control_message = error;
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn pill_button(
        id: (&'static str, usize),
        label: impl Into<String>,
        selected: bool,
        on_click: impl Fn(&mut Dashboard, &mut Context<Dashboard>) + 'static,
        cx: &mut Context<Dashboard>,
    ) -> gpui::AnyElement {
        let label = label.into();
        div()
            .id(id)
            .px_3()
            .py_2()
            .rounded_lg()
            .border_1()
            .border_color(gpui::rgb(if selected { ACCENT_BRIGHT } else { BORDER }))
            .bg(gpui::rgb(if selected { ACCENT_SURFACE } else { PANEL_2 }))
            .text_xs()
            .font_weight(if selected {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            })
            .text_color(gpui::rgb(if selected { TEXT } else { MUTED }))
            .cursor_pointer()
            .hover(|s| {
                s.bg(gpui::rgb(if selected {
                    ACCENT_SURFACE
                } else {
                    PANEL_HOVER
                }))
                .text_color(gpui::rgb(TEXT))
            })
            .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
            .child(label)
            .into_any_element()
    }

    pub(super) fn primary_button(
        id: (&'static str, usize),
        label: impl Into<String>,
        on_click: impl Fn(&mut Dashboard, &mut Context<Dashboard>) + 'static,
        cx: &mut Context<Dashboard>,
    ) -> gpui::AnyElement {
        div()
            .id(id)
            .px_4()
            .py_2()
            .rounded_lg()
            .bg(gpui::rgb(ACCENT))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::rgb(TEXT))
            .cursor_pointer()
            .hover(|s| s.bg(gpui::rgb(ACCENT_BRIGHT)))
            .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
            .child(label.into())
            .into_any_element()
    }

    pub(super) fn render_physical_keyboard(
        &self,
        id_prefix: &'static str,
        mode: KeyboardViewMode,
        layer: u8,
        on_key_click: impl Fn(&mut Dashboard, PhysicalKey, &mut Context<Dashboard>) + Clone + 'static,
        cx: &mut Context<Dashboard>,
    ) -> gpui::Div {
        let scale = 1.15f32;
        let snapshot = self.device_state.as_ref();
        let layer_bytes = snapshot.and_then(|s| s.raw_layers.get(usize::from(layer)));

        let mut rows = Vec::new();
        for row_idx in 0..=5 {
            let mut row_keys = Vec::new();
            for &key in G75_PRO_KEYS.iter().filter(|k| k.row == row_idx) {
                let current_code = layer_bytes
                    .and_then(|bytes| bytes.get(key.slot * 4..key.slot * 4 + 4))
                    .and_then(|slice| <[u8; 4]>::try_from(slice).ok());
                let led_color = snapshot
                    .and_then(|s| s.led_colors.get(key.slot).copied())
                    .unwrap_or(0);
                let selected = match mode {
                    KeyboardViewMode::PerKeyRgb => self.selected_led == key.slot,
                    KeyboardViewMode::KeyMap | KeyboardViewMode::MacroTarget => {
                        self.selected_key == key.slot
                    }
                    KeyboardViewMode::Inspect => false,
                };
                let is_macro = current_code.is_some_and(|c| c[0] == 3);
                let is_remapped = current_code.is_some_and(|c| {
                    if layer == 0 {
                        c != key.default_code && c != [0, 0, 0, 0]
                    } else {
                        c != [0, 0, 0, 0]
                    }
                });
                let sub_label = match mode {
                    KeyboardViewMode::KeyMap | KeyboardViewMode::Inspect => current_code
                        .filter(|c| {
                            if layer == 0 {
                                *c != key.default_code
                            } else {
                                *c != [0, 0, 0, 0]
                            }
                        })
                        .map(decode_key_code),
                    KeyboardViewMode::MacroTarget => current_code
                        .filter(|c| c[0] == 3)
                        .map(|c| format!("M{}", c[3])),
                    KeyboardViewMode::PerKeyRgb => None,
                };

                let base_bg = if selected {
                    ACCENT_SURFACE
                } else if key.is_modifier {
                    KEYCAP_MOD_BG
                } else {
                    KEYCAP_BG
                };
                let border_color = if selected {
                    ACCENT_BRIGHT
                } else if is_macro {
                    GREEN
                } else if is_remapped && mode != KeyboardViewMode::PerKeyRgb {
                    ACCENT_BRIGHT
                } else {
                    BORDER_STRONG
                };
                let led_bar_color = match mode {
                    KeyboardViewMode::PerKeyRgb | KeyboardViewMode::Inspect => {
                        if led_color != 0 {
                            led_color
                        } else {
                            BORDER
                        }
                    }
                    _ => {
                        if selected {
                            ACCENT_BRIGHT
                        } else if is_macro {
                            GREEN
                        } else {
                            0x15171b
                        }
                    }
                };

                let click_cb = on_key_click.clone();
                row_keys.push(
                    div()
                        .id((id_prefix, key.slot))
                        .w(px(key.width * scale))
                        .h(px(46.))
                        .ml(px(key.margin_left * scale))
                        .rounded_md()
                        .border_1()
                        .border_color(gpui::rgb(border_color))
                        .bg(gpui::rgb(base_bg))
                        .px_1()
                        .py_1()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .cursor_pointer()
                        .hover(|s| s.border_color(gpui::rgb(ACCENT_BRIGHT)).bg(gpui::rgb(PANEL_HOVER)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            click_cb(this, key, cx);
                        }))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(gpui::rgb(TEXT))
                                .truncate()
                                .child(key.label),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .when_some(sub_label, |el, sub| {
                                    el.child(
                                        div()
                                            .text_size(px(10.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(gpui::rgb(if is_macro {
                                                GREEN
                                            } else {
                                                ACCENT_BRIGHT
                                            }))
                                            .truncate()
                                            .child(sub),
                                    )
                                })
                                .child(
                                    div()
                                        .h(px(3.))
                                        .w_full()
                                        .rounded_sm()
                                        .bg(gpui::rgb(led_bar_color)),
                                ),
                        ),
                );
            }
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .mt(px(if row_idx == 1 { 12. } else if row_idx == 0 { 0. } else { 4. }))
                    .children(row_keys),
            );
        }

        div()
            .p_4()
            .rounded_xl()
            .border_1()
            .border_color(gpui::rgb(BORDER))
            .bg(gpui::rgb(KB_CHASSIS))
            .flex()
            .flex_col()
            .children(rows)
    }

    pub(super) fn device_state_panel(
        snapshot: Option<&KeyboardSnapshot>,
        message: &str,
    ) -> gpui::Div {
        let Some(snapshot) = snapshot else {
            return Self::surface()
                .p_5()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::rgb(TEXT))
                        .child("Keyboard Telemetry"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui::rgb(MUTED))
                        .child(message.to_string()),
                );
        };

        let sleep_label = if snapshot.sleep_raw == 0 {
            "Never".to_string()
        } else {
            format!("{} min", snapshot.sleep_raw / 2)
        };
        let mode_label = if snapshot.mac_mode == 2 {
            "Mac Mode (built-in)"
        } else {
            "Windows / Custom"
        };
        let metrics = [
            (
                if snapshot.is_wireless {
                    "BATTERY · 2.4 GHZ"
                } else {
                    "LINK · USB-C WIRED"
                },
                format!("{}%", snapshot.battery_raw.min(100)),
                format!(
                    "{} · status 0x{:02X}",
                    if snapshot.is_wireless {
                        "2.4 GHz link active"
                    } else {
                        "Wired USB-C active"
                    },
                    snapshot.battery_status_raw
                ),
            ),
            (
                "LIGHTING",
                snapshot.effect_name.to_string(),
                format!(
                    "Lvl {}/9 · Speed {}/5 · {}",
                    snapshot.brightness,
                    snapshot.lighting_speed + 1,
                    if snapshot.lighting_multicolor {
                        "Multi-color"
                    } else {
                        "Single color"
                    }
                ),
            ),
            (
                "POLLING & LATENCY",
                snapshot.polling_rate.to_string(),
                format!("{} latency mode", snapshot.latency),
            ),
            (
                "MODE & SLEEP",
                mode_label.to_string(),
                format!(
                    "Sleep {sleep_label} · Win key {}",
                    match snapshot.win_key_locked {
                        Some(true) => "locked",
                        Some(false) => "unlocked",
                        None => "unknown",
                    },
                ),
            ),
        ];
        let metric_cards: Vec<_> = metrics
            .into_iter()
            .map(|(label, value, detail)| {
                Self::surface()
                    .flex_1()
                    .min_w(px(160.))
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(Self::section_label(label))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .text_color(gpui::rgb(TEXT))
                            .child(value),
                    )
                    .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(detail))
            })
            .collect();

        Self::surface()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(gpui::rgb(TEXT))
                                    .child("Live G75 Pro Telemetry"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(gpui::rgb(MUTED))
                                    .child(snapshot.device_label.clone()),
                            ),
                    )
                    .child(Self::status_chip("SYNCED", GREEN, GREEN_SURFACE)),
            )
            .child(div().flex().flex_wrap().gap_3().children(metric_cards))
    }

    pub(super) fn quick_card(
        eyebrow: &'static str,
        title: &'static str,
        body: &'static str,
        badge: &'static str,
    ) -> gpui::Div {
        Self::surface()
            .flex_1()
            .min_w(px(260.))
            .p_5()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(Self::section_label(eyebrow))
                    .child(Self::status_chip(badge, ACCENT_BRIGHT, ACCENT_SURFACE)),
            )
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(TEXT))
                    .child(title),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(gpui::rgb(MUTED))
                    .child(body),
            )
    }

    pub(super) fn capability_card(
        index: &'static str,
        title: &'static str,
        status: &'static str,
        detail: &'static str,
        accent: u32,
    ) -> gpui::Div {
        Self::surface()
            .flex_1()
            .min_w(px(180.))
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(accent))
                    .child(format!("{index} · {status}")),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(gpui::rgb(TEXT))
                    .child(title),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(gpui::rgb(MUTED))
                    .child(detail),
            )
    }

    pub(super) fn surface() -> gpui::Div {
        div()
            .rounded_xl()
            .bg(gpui::rgb(PANEL))
            .border_1()
            .border_color(gpui::rgb(BORDER))
    }

    pub(super) fn section_label(text: &'static str) -> gpui::Div {
        div()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::rgb(MUTED))
            .child(text)
    }

    pub(super) fn status_chip(
        label: impl Into<String>,
        fg: u32,
        bg: u32,
    ) -> gpui::Div {
        div()
            .px_3()
            .py_1()
            .rounded_md()
            .bg(gpui::rgb(bg))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::rgb(fg))
            .child(label.into())
    }
}
