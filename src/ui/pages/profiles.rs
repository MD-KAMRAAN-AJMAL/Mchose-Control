use super::super::*;
use crate::services::local_library::LocalProfile;

pub(in crate::ui) fn render(this: &Dashboard, cx: &mut Context<Dashboard>) -> gpui::Div {
    let mut profiles = Vec::new();
    for (index, profile) in this.library.profiles.iter().enumerate() {
        let name = profile.name.clone();
        let details = format!(
            "Mode {} · Level {}/9 · {} · {} · {} raw bytes",
            profile.effect_mode,
            profile.brightness,
            profile.polling_rate,
            profile.latency,
            profile.raw_performance.len()
                + profile.raw_lighting.len()
                + profile.raw_layers.iter().map(Vec::len).sum::<usize>()
                + profile.raw_rgb.len()
        );
        let apply_profile_data = profile.clone();
        let apply = cx.listener(move |this, _, _, cx| {
            let profile = apply_profile_data.clone();
            Dashboard::run_control_action(
                this,
                cx,
                "Applying saved profile to keyboard…",
                "Profile performance, lighting, key layers, and per-key RGB applied and verified.",
                move || crate::services::KeyboardService::apply_profile(&profile),
            );
        });
        let duplicate = cx.listener(move |this, _, _, cx| {
            let Some(source) = this.library.profiles.get(index).cloned() else {
                return;
            };
            let base_name = format!("{} (copy)", source.name);
            let mut name = base_name.clone();
            let mut suffix = 2;
            while this
                .library
                .profiles
                .iter()
                .any(|profile| profile.name == name)
            {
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
            Dashboard::surface()
                .p_4()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(gpui::rgb(TEXT))
                                .child(name),
                        )
                        .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(details)),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            div()
                                .id(("profile-apply", index))
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .bg(gpui::rgb(0x20372f))
                                .text_xs()
                                .text_color(gpui::rgb(GREEN))
                                .cursor_pointer()
                                .on_click(apply)
                                .child("Apply to keyboard"),
                        )
                        .child(
                            div()
                                .id(("profile-duplicate", index))
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .border_1()
                                .border_color(gpui::rgb(BORDER))
                                .text_xs()
                                .text_color(gpui::rgb(TEXT))
                                .cursor_pointer()
                                .on_click(duplicate)
                                .child("Duplicate"),
                        )
                        .child(
                            div()
                                .id(("profile-delete", index))
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .bg(gpui::rgb(0x382329))
                                .text_xs()
                                .text_color(gpui::rgb(0xffa2a2))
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
                "Read device settings on Overview before saving a local profile snapshot.".into();
            cx.notify();
            return;
        };
        let index = this.library.profiles.len() + 1;
        this.library.profiles.push(LocalProfile {
            name: format!("Profile {index}"),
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

    div().flex().flex_col().gap_5()
        .child(div().flex().flex_col().gap_2()
            .child(Dashboard::section_label("PROFILES · LOCAL SNAPSHOTS"))
            .child(div().text_2xl().font_weight(FontWeight::BOLD).text_color(gpui::rgb(TEXT)).child("Keep copies of keyboard settings"))
            .child(div().text_sm().text_color(gpui::rgb(MUTED)).child("Save, duplicate, apply, and remove local snapshots of G75 Pro performance, lighting, 3 key layers, and per-key RGB blocks.")))
        .child(Dashboard::surface().p_5().flex().items_center().justify_between()
            .child(div().flex().flex_col().gap_2()
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(gpui::rgb(TEXT)).child(format!("{} local profiles", this.library.profiles.len())))
                .child(div().text_xs().text_color(gpui::rgb(MUTED)).child("Profiles are stored in the app's per-user configuration directory.")))
            .child(div().id("profile-save").px_4().py_3().rounded_md().bg(gpui::rgb(0x20372f)).text_sm().text_color(gpui::rgb(GREEN)).cursor_pointer().on_click(save_profile).child("Save current settings")))
        .children(profiles)
        .child(div().text_sm().text_color(gpui::rgb(MUTED)).child(this.control_message.clone()))
        .child(div().text_xs().text_color(gpui::rgb(MUTED)).child(this.library_message.clone()))
}
