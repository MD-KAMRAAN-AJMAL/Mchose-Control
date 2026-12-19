use super::keyboard_layout::{PhysicalKey, decode_key_code};
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyboardViewMode {
    KeyMap,
    PerKeyRgb,
    MacroTarget,
}

impl Dashboard {
    pub(super) fn save_local_library(&mut self, cx: &mut Context<Dashboard>) {
        match self.library.save() {
            Ok(()) => self.library_message.clear(),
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
        if this.active_bluetooth_disabled() {
            this.control_status = OperationStatus::Warning;
            this.control_message = crate::device::BLUETOOTH_DISABLED_MESSAGE.into();
            cx.notify();
            return;
        }
        if this.action_busy || this.reading_state {
            this.control_status = OperationStatus::Warning;
            this.control_message = "Another keyboard action is still in progress.".into();
            cx.notify();
            return;
        }
        this.action_busy = true;
        this.control_status = OperationStatus::Busy;
        this.control_message = pending.into();
        let task = cx.background_executor().spawn(async move {
            action()?;
            Ok::<_, String>(crate::services::KeyboardService::read_control_state())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.action_busy = false;
                match result {
                    Ok(Ok(snapshot)) => {
                        this.brightness = Some(snapshot.brightness);
                        this.device_state = Some(snapshot);
                        this.state_status = OperationStatus::Ok;
                        this.control_status = OperationStatus::Ok;
                        this.control_message = success.into();
                    }
                    Ok(Err(refresh_error)) => {
                        this.state_status = OperationStatus::Warning;
                        this.control_status = OperationStatus::Warning;
                        this.control_message = format!("{success} Refresh failed: {refresh_error}");
                    }
                    Err(error) => {
                        this.control_status = OperationStatus::Error;
                        this.control_message = error;
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Run a verified write that returns the updated block(s) directly so the
    /// UI can patch `device_state` without re-reading every untouched table.
    /// Falls back to a full sync only when no baseline snapshot exists yet.
    pub(super) fn run_patched_action(
        this: &mut Dashboard,
        cx: &mut Context<Dashboard>,
        pending: &'static str,
        success: &'static str,
        action: impl FnOnce() -> Result<crate::services::SnapshotPatch, String> + Send + 'static,
    ) {
        if this.active_bluetooth_disabled() {
            this.control_status = OperationStatus::Warning;
            this.control_message = crate::device::BLUETOOTH_DISABLED_MESSAGE.into();
            cx.notify();
            return;
        }
        if this.action_busy || this.reading_state {
            this.control_status = OperationStatus::Warning;
            this.control_message = "Another keyboard action is still in progress.".into();
            cx.notify();
            return;
        }
        let needs_full_sync = this.device_state.is_none();
        this.action_busy = true;
        this.control_status = OperationStatus::Busy;
        this.control_message = pending.into();
        let task = cx.background_executor().spawn(async move {
            let patch = action()?;
            let full = needs_full_sync.then(crate::services::KeyboardService::read_control_state);
            Ok::<_, String>((patch, full))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.action_busy = false;
                match result {
                    Ok((_, Some(Ok(snapshot)))) => {
                        this.brightness = Some(snapshot.brightness);
                        this.device_state = Some(snapshot);
                        this.state_status = OperationStatus::Ok;
                        this.control_status = OperationStatus::Ok;
                        this.control_message = success.into();
                    }
                    Ok((_, Some(Err(refresh_error)))) => {
                        this.state_status = OperationStatus::Warning;
                        this.control_status = OperationStatus::Warning;
                        this.control_message = format!("{success} Refresh failed: {refresh_error}");
                    }
                    Ok((patch, None)) => {
                        if let Some(snapshot) = this.device_state.as_mut() {
                            snapshot.apply_patch(patch);
                            this.brightness = Some(snapshot.brightness);
                        }
                        this.state_status = OperationStatus::Ok;
                        this.control_status = OperationStatus::Ok;
                        this.control_message = success.into();
                    }
                    Err(error) => {
                        this.control_status = OperationStatus::Error;
                        this.control_message = error;
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn trigger_sync_state(&mut self, cx: &mut Context<Dashboard>) {
        if self.active_bluetooth_disabled() {
            self.reading_state = false;
            self.brightness = None;
            self.device_state = None;
            self.state_status = OperationStatus::Warning;
            self.control_status = OperationStatus::Warning;
            self.control_message = crate::device::BLUETOOTH_DISABLED_MESSAGE.into();
            cx.notify();
            return;
        }
        if self.reading_state || self.action_busy {
            return;
        }
        self.reading_state = true;
        self.state_status = OperationStatus::Busy;
        self.control_status = OperationStatus::Busy;
        self.control_message = "Reading keyboard settings…".into();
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
                        this.state_status = OperationStatus::Ok;
                        this.control_status = OperationStatus::Ok;
                        this.control_message = "Keyboard synced.".into();
                    }
                    Err(error) => {
                        this.state_status = OperationStatus::Error;
                        this.control_status = OperationStatus::Error;
                        this.control_message = error;
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Selectable option chip used for segmented choices, key bindings and
    /// effect tiles. Selected state uses the single cobalt accent surface.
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
            .h(px(34.))
            .px_3()
            .rounded_lg()
            .border_1()
            .border_color(gpui::rgb(if selected { ACCENT } else { BORDER }))
            .bg(gpui::rgb(if selected { ACCENT_SURFACE } else { PANEL }))
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .font_weight(if selected {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(gpui::rgb(if selected { ACCENT } else { TEXT }))
            .cursor_pointer()
            .hover(|s| {
                s.border_color(gpui::rgb(if selected { ACCENT } else { BORDER_STRONG }))
                    .bg(gpui::rgb(if selected {
                        ACCENT_SURFACE
                    } else {
                        PANEL_HOVER
                    }))
            })
            .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
            .child(label)
            .into_any_element()
    }

    /// Near-black primary action button, the single strongest control on a page.
    pub(super) fn primary_button(
        id: (&'static str, usize),
        label: impl Into<String>,
        on_click: impl Fn(&mut Dashboard, &mut Context<Dashboard>) + 'static,
        cx: &mut Context<Dashboard>,
    ) -> gpui::AnyElement {
        div()
            .id(id)
            .h(px(34.))
            .px_4()
            .rounded_lg()
            .bg(gpui::rgb(INK))
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::rgb(0xffffff))
            .cursor_pointer()
            .hover(|s| s.bg(gpui::rgb(INK_HOVER)))
            .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
            .child(label.into())
            .into_any_element()
    }

    /// Neutral secondary action button for toolbar-level controls.
    pub(super) fn secondary_button(
        id: (&'static str, usize),
        label: impl Into<String>,
        on_click: impl Fn(&mut Dashboard, &mut Context<Dashboard>) + 'static,
        cx: &mut Context<Dashboard>,
    ) -> gpui::AnyElement {
        let label = label.into();
        div()
            .id(id)
            .h(px(34.))
            .px_3()
            .rounded_lg()
            .border_1()
            .border_color(gpui::rgb(BORDER))
            .bg(gpui::rgb(PANEL))
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(gpui::rgb(TEXT))
            .cursor_pointer()
            .hover(|s| {
                s.bg(gpui::rgb(PANEL_HOVER))
                    .border_color(gpui::rgb(BORDER_STRONG))
            })
            .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
            .child(label)
            .into_any_element()
    }

    /// Destructive action button (delete / remove / restore).
    pub(super) fn danger_button(
        id: (&'static str, usize),
        label: impl Into<String>,
        on_click: impl Fn(&mut Dashboard, &mut Context<Dashboard>) + 'static,
        cx: &mut Context<Dashboard>,
    ) -> gpui::AnyElement {
        let label = label.into();
        div()
            .id(id)
            .h(px(34.))
            .px_3()
            .rounded_lg()
            .border_1()
            .border_color(gpui::rgb(BORDER))
            .bg(gpui::rgb(PANEL))
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(gpui::rgb(RED))
            .cursor_pointer()
            .hover(|s| s.bg(gpui::rgb(RED_SURFACE)).border_color(gpui::rgb(RED)))
            .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
            .child(label)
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
        let layout = crate::model::active().layout;
        for row_idx in 0..=5 {
            let mut row_keys = Vec::new();
            for &key in layout.iter().filter(|k| k.row == row_idx) {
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
                };
                let is_macro = current_code.is_some_and(|c| c[0] == 3);
                let default_code = key.default_for_layer(layer);
                let is_remapped = current_code.is_some_and(|c| {
                    if layer == 0 {
                        c != default_code && c != [0, 0, 0, 0]
                    } else {
                        c != default_code
                    }
                });
                let macro_label = |c: [u8; 4]| {
                    let idx = usize::from(c[3]);
                    snapshot
                        .and_then(|s| s.device_macro_names.get(idx))
                        .filter(|name| !name.is_empty())
                        .map(|name| format!("M{idx} {name}"))
                        .unwrap_or_else(|| format!("M{idx}"))
                };
                let sub_label = match mode {
                    KeyboardViewMode::KeyMap => current_code
                        .filter(|c| {
                            if layer == 0 {
                                *c != default_code
                            } else {
                                *c != [0, 0, 0, 0]
                            }
                        })
                        .map(|c| {
                            if c[0] == 3 {
                                macro_label(c)
                            } else {
                                decode_key_code(c)
                            }
                        }),
                    KeyboardViewMode::MacroTarget => {
                        current_code.filter(|c| c[0] == 3).map(macro_label)
                    }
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
                    KeyboardViewMode::PerKeyRgb => {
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
                            0x3a3f4a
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
                        .rounded_lg()
                        .border_1()
                        .border_color(gpui::rgb(border_color))
                        .bg(gpui::rgb(base_bg))
                        .px_1()
                        .py_1()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .cursor_pointer()
                        .hover(|s| {
                            s.border_color(gpui::rgb(ACCENT_BRIGHT))
                                .bg(gpui::rgb(PANEL_HOVER))
                        })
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
                                        .rounded_full()
                                        .bg(gpui::rgb(led_bar_color)),
                                ),
                        ),
                );
            }
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .mt(px(if row_idx == 1 {
                        12.
                    } else if row_idx == 0 {
                        0.
                    } else {
                        4.
                    }))
                    .children(row_keys),
            );
        }

        div()
            .p_4()
            .rounded_2xl()
            .border_1()
            .border_color(gpui::rgb(KB_CHASSIS_EDGE))
            .bg(gpui::rgb(KB_CHASSIS))
            .shadow_md()
            .flex()
            .flex_col()
            .children(rows)
    }

    /// White work-surface card: the standard container for a coherent task.
    pub(super) fn surface() -> gpui::Div {
        div()
            .rounded_2xl()
            .bg(gpui::rgb(PANEL))
            .border_1()
            .border_color(gpui::rgb(BORDER))
            .shadow_xs()
    }

    /// Padded card with the standard internal rhythm.
    pub(super) fn card() -> gpui::Div {
        Self::surface().p_5().flex().flex_col().gap_4()
    }

    /// Card header row: title + optional hint, optional right-side actions.
    pub(super) fn card_header(
        title: impl Into<String>,
        hint: impl Into<String>,
        right: Option<gpui::AnyElement>,
    ) -> gpui::Div {
        let title = title.into();
        let hint = hint.into();
        div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::rgb(TEXT))
                            .child(title),
                    )
                    .when(!hint.is_empty(), |col| {
                        col.child(div().text_xs().text_color(gpui::rgb(MUTED)).child(hint))
                    }),
            )
            .when_some(right, |row, right| {
                row.child(div().flex().items_center().gap_2().child(right))
            })
    }

    /// Metric tile used on the Device overview: small label, large value, detail.
    pub(super) fn stat_card(
        label: impl Into<String>,
        value: impl Into<String>,
        detail: impl Into<String>,
        accent: u32,
    ) -> gpui::Div {
        Self::surface()
            .flex_1()
            .min_w(px(190.))
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(6.))
                            .h(px(6.))
                            .rounded_full()
                            .bg(gpui::rgb(accent)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(gpui::rgb(MUTED))
                            .child(label.into()),
                    ),
            )
            .child(
                div()
                    .text_2xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui::rgb(TEXT))
                    .child(value.into()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(gpui::rgb(MUTED))
                    .child(detail.into()),
            )
    }

    pub(super) fn section_label(text: &'static str) -> gpui::Div {
        div()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::rgb(MUTED))
            .child(text)
    }

    pub(super) fn status_chip(label: impl Into<String>, fg: u32, bg: u32) -> gpui::Div {
        div()
            .h(px(26.))
            .px_2()
            .rounded_md()
            .bg(gpui::rgb(bg))
            .flex()
            .items_center()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::rgb(fg))
            .child(label.into())
    }

    pub(super) fn hairline() -> gpui::Div {
        div().h(px(1.)).w_full().bg(gpui::rgb(BORDER))
    }

    pub(super) fn notice(text: impl Into<String>, fg: u32, bg: u32) -> gpui::Div {
        div()
            .w_full()
            .px_4()
            .py_3()
            .rounded_xl()
            .border_1()
            .border_color(gpui::rgb(fg))
            .bg(gpui::rgb(bg))
            .text_xs()
            .text_color(gpui::rgb(TEXT))
            .child(text.into())
    }
}
