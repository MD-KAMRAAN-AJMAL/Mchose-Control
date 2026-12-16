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

pub(in crate::ui) fn render(this: &Dashboard, cx: &mut Context<Dashboard>) -> gpui::Div {
    let mut profiles = Vec::new();
    for (index, profile) in this.library.profiles.iter().enumerate() {
        let name = profile.name.clone();
        let mode_str = if profile.mac_mode == 2 {
            "Mac Mode"
        } else {
            "Win/Custom"
        };
        let details = format!(
            "{} · Brightness {}/9 · {} · {} · {}",
            effect_label(profile.effect_mode),
            profile.brightness,
            profile.polling_rate,
            profile.latency,
            mode_str
        );
        let apply_profile_data = profile.clone();
        let duplicate = cx.listener(move |this, _, _, cx| {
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
            this.library.profiles.push(copy);
            this.save_local_library(cx);
        });
        let remove = cx.listener(move |this, _, _, cx| {
            if index < this.library.profiles.len() {
                this.library.profiles.remove(index);
                this.save_local_library(cx);
            }
        });

        profiles.push(
            div()
                .w_full()
                .py_4()
                .flex()
                .flex_wrap()
                .gap_3()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(gpui::rgb(BORDER))
                .child(
                    div()
                        .flex_1()
                        .min_w(gpui::px(220.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(gpui::rgb(TEXT))
                                .child(name),
                        )
                        .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(details)),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(Dashboard::primary_button(
                            ("profile-apply", index),
                            "Apply to Keyboard",
                            move |this, cx| {
                                let profile = apply_profile_data.clone();
                                Dashboard::run_control_action(
                                    this,
                                    cx,
                                    "Applying saved profile blocks to keyboard…",
                                    "Profile applied and verified across all blocks.",
                                    move || {
                                        crate::services::KeyboardService::apply_profile(&profile)
                                    },
                                );
                            },
                            cx,
                        ))
                        .child(
                            div()
                                .id(("profile-duplicate", index))
                                .px_3()
                                .py_2()
                                .rounded_lg()
                                .border_1()
                                .border_color(gpui::rgb(BORDER))
                                .bg(gpui::rgb(PANEL_2))
                                .text_xs()
                                .text_color(gpui::rgb(TEXT))
                                .cursor_pointer()
                                .hover(|s| s.bg(gpui::rgb(PANEL_HOVER)))
                                .on_click(duplicate)
                                .child("Duplicate"),
                        )
                        .child(
                            div()
                                .id(("profile-delete", index))
                                .px_3()
                                .py_2()
                                .rounded_lg()
                                .bg(gpui::rgb(RED_SURFACE))
                                .text_xs()
                                .text_color(gpui::rgb(RED))
                                .cursor_pointer()
                                .on_click(remove)
                                .child("Delete"),
                        ),
                ),
        );
    }

    let save_profile = cx.listener(|this, _, _, cx| {
        let Some(state) = this.device_state.as_ref() else {
            this.library_message =
                "Sync the keyboard first before saving a profile snapshot.".into();
            cx.notify();
            return;
        };
        let mut n = this.library.profiles.len() + 1;
        let mut name = format!("Profile {n}");
        while this.library.profiles.iter().any(|p| p.name == name) {
            n += 1;
            name = format!("Profile {n}");
        }
        this.library.profiles.push(LocalProfile {
            name,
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
        });
        this.save_local_library(cx);
    });

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .w_full()
                .pb_4()
                .mb_2()
                .border_b_1()
                .border_color(gpui::rgb(BORDER))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex_1()
                        .min_w(gpui::px(240.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui::rgb(TEXT))
                                .child(format!("{} Saved Local Profiles", this.library.profiles.len())),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(gpui::rgb(MUTED))
                            .child("Snapshots include performance, lighting, three key layers, and per-key RGB."),
                        ),
                )
                .child(
                    div()
                        .id("profile-save")
                        .px_4()
                        .py_2()
                        .rounded_lg()
                        .bg(gpui::rgb(ACCENT))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::rgb(0xffffff))
                        .cursor_pointer()
                        .hover(|s| s.bg(gpui::rgb(ACCENT_BRIGHT)))
                        .on_click(save_profile)
                        .child("+ Save Current Keyboard State"),
                ),
        )
        .when(this.library.profiles.is_empty(), |page| {
            page.child(
                div()
                    .py_8()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_base().font_weight(FontWeight::SEMIBOLD).text_color(gpui::rgb(TEXT)).child("No profiles saved"))
                    .child(div().text_sm().text_color(gpui::rgb(MUTED)).child("Save the keyboard’s current setup to keep a local snapshot.")),
            )
        })
        .children(profiles)
        .child(
            div()
                .text_xs()
                .text_color(gpui::rgb(MUTED))
                .child(this.library_message.clone()),
        )
}
