use super::super::*;
use crate::services::local_library::LocalProfile;

fn effect_label(mode: u8) -> &'static str {
    match mode {
        0 => "Off",
        1 => "Steady",
        2 => "Breathing",
        3 => "Rainbow",
        4 => "Reactive",
        5 => "Rain",
        7 => "Ripple",
        8 => "Stars",
        10 => "Stream",
        11 => "Wave",
        12 => "Shadow",
        13 => "Sine",
        15 => "Pinwheel",
        16 => "Waterfall",
        17 => "Bloom",
        21 => "Custom",
        _ => "Unknown effect",
    }
}

fn profile_initial(name: &str) -> String {
    name.chars()
        .find(|c| !c.is_whitespace())
        .and_then(|c| c.to_uppercase().next())
        .unwrap_or('P')
        .to_string()
}

fn empty_state() -> gpui::Div {
    let layer_bar = |width: f32| {
        div()
            .w(px(width))
            .h(px(3.))
            .rounded_full()
            .bg(gpui::rgb(BORDER_STRONG))
    };

    Dashboard::surface()
        .w_full()
        .px_6()
        .py_8()
        .flex()
        .flex_col()
        .items_center()
        .gap_3()
        .child(
            div()
                .flex_none()
                .w(px(48.))
                .h(px(48.))
                .rounded_xl()
                .bg(gpui::rgb(PANEL_2))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(4.))
                .child(layer_bar(22.))
                .child(layer_bar(14.))
                .child(layer_bar(22.)),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui::rgb(TEXT))
                .child("No profiles saved yet"),
        )
        .child(
            div()
                .max_w(px(420.))
                .text_center()
                .text_xs()
                .text_color(gpui::rgb(MUTED))
                .child(
                    "Sync the keyboard, then choose “Save current keyboard state” above to keep performance, lighting, and key layers as a local snapshot.",
                ),
        )
}

pub(in crate::ui) fn render(this: &Dashboard, cx: &mut Context<Dashboard>) -> gpui::Div {
    let save_profile = |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
        let Some(state) = this.device_state.as_ref() else {
            this.library_message =
                "Sync the keyboard first before saving a profile snapshot.".into();
            cx.notify();
            return;
        };
        let snapshot = LocalProfile {
            name: {
                let mut n = this.library.profiles.len() + 1;
                let mut name = format!("Profile {n}");
                while this.library.profiles.iter().any(|p| p.name == name) {
                    n += 1;
                    name = format!("Profile {n}");
                }
                name
            },
            effect_mode: state.effect_mode,
            brightness: state.brightness,
            polling_rate: state.polling_rate.to_string(),
            latency: state.latency.to_string(),
            sleep_raw: state.sleep_raw,
            mac_mode: state.mac_mode,
            colors: state.colors.clone(),
            raw_performance: state.raw_performance.clone(),
            raw_lighting: state.raw_lighting.clone(),
            raw_layers: state.raw_layers.clone(),
            raw_rgb: state.raw_rgb.clone(),
        };
        this.confirm_delete_profile = None;
        this.library.profiles.push(snapshot);
        this.save_local_library(cx);
    };

    let profile_count = this.library.profiles.len();
    let count_label = if profile_count == 1 {
        "1 profile".to_string()
    } else {
        format!("{profile_count} profiles")
    };

    let mut profile_cards = Vec::new();
    for (index, profile) in this.library.profiles.iter().enumerate() {
        let name = profile.name.clone();
        let initial = profile_initial(&name);
        let effect = effect_label(profile.effect_mode);
        let brightness = format!("Brightness {}/9", profile.brightness);
        let polling = profile.polling_rate.clone();
        let latency = format!("Latency · {}", profile.latency);
        let is_mac = profile.mac_mode == 2;
        let armed = this.confirm_delete_profile == Some(index);

        let apply_profile_data = profile.clone();
        let apply = move |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
            let profile = apply_profile_data.clone();
            Dashboard::run_control_action(
                this,
                cx,
                "Applying saved profile blocks to keyboard…",
                "Profile applied and verified across all blocks.",
                move || crate::services::KeyboardService::apply_profile(&profile),
            );
        };
        let duplicate = move |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
            let Some(source) = this.library.profiles.get(index).cloned() else {
                return;
            };
            let base_name = format!("{} Copy", source.name);
            let mut name = base_name.clone();
            let mut suffix = 2;
            while this.library.profiles.iter().any(|p| p.name == name) {
                name = format!("{base_name} {suffix}");
                suffix += 1;
            }
            let mut copy = source;
            copy.name = name;
            this.confirm_delete_profile = None;
            this.library.profiles.push(copy);
            this.save_local_library(cx);
        };
        let arm_delete = move |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
            this.confirm_delete_profile = Some(index);
            cx.notify();
        };
        let cancel_delete = |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
            this.confirm_delete_profile = None;
            cx.notify();
        };
        let confirm_delete = move |this: &mut Dashboard, cx: &mut Context<Dashboard>| {
            if index < this.library.profiles.len() {
                this.library.profiles.remove(index);
                this.confirm_delete_profile = None;
                this.save_local_library(cx);
            } else {
                this.confirm_delete_profile = None;
                cx.notify();
            }
        };

        let delete_control = if armed {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(gpui::rgb(RED))
                        .child("Delete profile?"),
                )
                .child(Dashboard::danger_button(
                    ("profile-delete-confirm", index),
                    "Delete",
                    confirm_delete,
                    cx,
                ))
                .child(Dashboard::secondary_button(
                    ("profile-delete-cancel", index),
                    "Cancel",
                    cancel_delete,
                    cx,
                ))
                .into_any_element()
        } else {
            Dashboard::danger_button(("profile-delete", index), "Delete", arm_delete, cx)
        };

        let os_chip = if is_mac {
            Dashboard::status_chip("Mac mode", AMBER, AMBER_SURFACE)
        } else {
            Dashboard::status_chip("Win / Custom", GREEN, GREEN_SURFACE)
        };

        profile_cards.push(
            Dashboard::surface()
                .w_full()
                .p_4()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w(px(280.))
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .flex_none()
                                .w(px(38.))
                                .h(px(38.))
                                .rounded_lg()
                                .bg(gpui::rgb(PANEL_2))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui::rgb(MUTED))
                                .child(initial),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(gpui::rgb(TEXT))
                                        .truncate()
                                        .child(name),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(Dashboard::status_chip(effect, MUTED, PANEL_2))
                                        .child(Dashboard::status_chip(
                                            brightness,
                                            MUTED,
                                            PANEL_2,
                                        ))
                                        .child(Dashboard::status_chip(polling, MUTED, PANEL_2))
                                        .child(Dashboard::status_chip(latency, MUTED, PANEL_2))
                                        .child(os_chip),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .child(Dashboard::primary_button(
                            ("profile-apply", index),
                            "Apply to Keyboard",
                            apply,
                            cx,
                        ))
                        .child(Dashboard::secondary_button(
                            ("profile-duplicate", index),
                            "Duplicate",
                            duplicate,
                            cx,
                        ))
                        .child(delete_control),
                ),
        );
    }

    let mut page = div()
        .flex()
        .flex_col()
        .gap_5()
        .w_full()
        .child(
            Dashboard::surface()
                .w_full()
                .p_5()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .flex_1()
                                .min_w(px(280.))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(gpui::rgb(TEXT))
                                        .child("Saved profiles"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(gpui::rgb(MUTED))
                                        .child(
                                            "Local snapshots of performance, lighting, all three key layers, and per-key RGB. Saved on this Mac.",
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(Dashboard::status_chip(count_label, MUTED, PANEL_2))
                                .child(Dashboard::primary_button(
                                    ("profile-save", 0),
                                    "Save current keyboard state",
                                    save_profile,
                                    cx,
                                )),
                        ),
                )
                .when(this.device_state.is_none(), |card| {
                    card.child(Dashboard::notice(
                        "No synced keyboard state yet. Click Sync Keyboard above to read the device before saving a snapshot.",
                        AMBER,
                        AMBER_SURFACE,
                    ))
                }),
        );

    if profile_count == 0 {
        page = page.child(empty_state());
    } else {
        page = page.child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .w_full()
                        .px_1()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(Dashboard::section_label("SAVED ON THIS MAC"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(gpui::rgb(MUTED))
                                .child("Apply writes a snapshot to the keyboard"),
                        ),
                )
                .children(profile_cards),
        );
    }

    page.child(
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .when(this.action_busy, |col| {
                col.child(
                    div()
                        .w_full()
                        .px_4()
                        .py_3()
                        .rounded_xl()
                        .bg(gpui::rgb(PANEL_2))
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_none()
                                .w(px(6.))
                                .h(px(6.))
                                .rounded_full()
                                .bg(gpui::rgb(ACCENT_BRIGHT)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(gpui::rgb(TEXT))
                                .child("Applying profile — waiting for verified keyboard readback."),
                        ),
                )
            })
            .when(!this.library_message.is_empty(), |col| {
                col.child(
                    div()
                        .w_full()
                        .px_4()
                        .py_3()
                        .rounded_xl()
                        .bg(gpui::rgb(PANEL_2))
                        .text_xs()
                        .text_color(gpui::rgb(MUTED))
                        .child(this.library_message.clone()),
                )
            }),
    )
}
