use super::super::*;

fn chip(
    label: String,
    id: (&'static str, usize),
    selected: bool,
    on_click: impl Fn(&mut Dashboard, &mut Context<Dashboard>) + 'static,
    cx: &mut Context<Dashboard>,
) -> impl IntoElement + 'static {
    div()
        .px_3()
        .py_2()
        .rounded_md()
        .bg(gpui::rgb(if selected { 0x20372f } else { PANEL_2 }))
        .text_xs()
        .text_color(gpui::rgb(if selected { GREEN } else { TEXT }))
        .cursor_pointer()
        .id(id)
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
        .child(label)
}

pub(in crate::ui) fn render(this: &Dashboard, cx: &mut Context<Dashboard>) -> gpui::Div {
    let mut layers = Vec::new();
    for (index, label) in [(0, "Default"), (1, "Fn"), (2, "Fn2")] {
        layers.push(chip(
            label.into(),
            ("key-layer", usize::from(index)),
            this.selected_layer == index,
            move |this, cx| {
                this.selected_layer = index;
                cx.notify();
            },
            cx,
        ));
    }
    let mut key_slots = Vec::new();
    for index in 0..113 {
        let label = match index {
            1 => "001 · ` (observed)".to_string(),
            7 => "007 · 1 (observed)".to_string(),
            10 => "010 · Z (observed)".to_string(),
            13 => "013 · 2 (observed)".to_string(),
            19 => "019 · 3 (observed)".to_string(),
            9 => "009 · A (observed)".to_string(),
            16 => "016 · X (observed)".to_string(),
            25 => "025 · 4 (observed)".to_string(),
            20 => "020 · E (observed)".to_string(),
            21 => "021 · D (observed)".to_string(),
            22 => "022 · C (observed)".to_string(),
            31 => "031 · 5 (observed)".to_string(),
            28 => "028 · V (observed)".to_string(),
            27 => "027 · F (observed)".to_string(),
            15 => "015 · S (observed)".to_string(),
            37 => "037 · 6 (observed)".to_string(),
            33 => "033 · G (observed)".to_string(),
            43 => "043 · 7 (observed)".to_string(),
            39 => "039 · H (observed)".to_string(),
            40 => "040 · N (observed)".to_string(),
            46 => "046 · M (observed)".to_string(),
            49 => "049 · 8 (observed)".to_string(),
            52 => "052 · , (observed)".to_string(),
            55 => "055 · 9 (observed)".to_string(),
            58 => "058 · . (observed)".to_string(),
            63 => "063 · ; (observed)".to_string(),
            64 => "064 · / (observed)".to_string(),
            61 => "061 · 0 (observed)".to_string(),
            68 => "068 · [ (observed)".to_string(),
            69 => "069 · ' (observed)".to_string(),
            67 => "067 · - (observed)".to_string(),
            74 => "074 · ] (observed)".to_string(),
            80 => "080 · \\ (observed)".to_string(),
            73 => "073 · = (observed)".to_string(),
            90 => "090 · Delete (observed)".to_string(),
            45 => "045 · J (observed)".to_string(),
            51 => "051 · K (observed)".to_string(),
            57 => "057 · L (observed)".to_string(),
            8 => "008 · Q (observed)".to_string(),
            14 => "014 · W (observed)".to_string(),
            26 => "026 · R (observed)".to_string(),
            32 => "032 · T (observed)".to_string(),
            38 => "038 · Y (observed)".to_string(),
            44 => "044 · U (observed)".to_string(),
            50 => "050 · I (observed)".to_string(),
            56 => "056 · O (observed)".to_string(),
            62 => "062 · P (observed)".to_string(),
            34 => "034 · B (observed)".to_string(),
            35 => "035 · Space (observed)".to_string(),
            _ => format!("{index:03}"),
        };
        key_slots.push(chip(
            label,
            ("key-slot", index),
            this.selected_key == index,
            move |this, cx| {
                this.selected_key = index;
                cx.notify();
            },
            cx,
        ));
    }
    let assignments: [(&'static str, [u8; 4]); 8] = [
        ("Default", [0, 0, 0, 0]),
        ("Esc", [0, 0, 0, 41]),
        ("A", [0, 0, 0, 4]),
        ("B", [0, 0, 0, 5]),
        ("C", [0, 0, 0, 6]),
        ("Enter", [0, 0, 0, 40]),
        ("Space", [0, 0, 0, 44]),
        ("Fn layer", [0x0d, 0, 0, 0]),
    ];
    let assignment_buttons: Vec<_> = assignments
        .into_iter()
        .map(|(label, code)| {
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
                .id(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let index = this.selected_key;
                    let layer = this.selected_layer;
                    Dashboard::run_control_action(
                        this,
                        cx,
                        "Writing key layer…",
                        "Key layer write verified by full-block readback.",
                        move || {
                            crate::services::KeyboardService::set_key_mapping(layer, index, code)
                        },
                    );
                }))
                .child(label)
        })
        .collect();

    div()
        .flex()
        .flex_col()
        .gap_5()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(Dashboard::section_label("KEY MAPPING"))
                .child(
                    div()
                        .text_2xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(gpui::rgb(TEXT))
                        .child("Edit a key layer"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(gpui::rgb(MUTED))
                        .child("Select a layer and raw protocol slot, then assign a supported key. Writes read back correctly, but G75 Pro physical slot ordering and live key-map behavior are not confirmed."),
                ),
        )
        .child(
            Dashboard::surface()
                .p_5()
                .flex()
                .flex_col()
                .gap_3()
                .child(Dashboard::section_label("LAYER"))
                .child(div().flex().flex_wrap().gap_2().children(layers)),
        )
        .child(
            Dashboard::surface()
                .p_5()
                .flex()
                .flex_col()
                .gap_3()
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(format!("Selected slot {} · {} layer", this.selected_key, ["Default", "Fn", "Fn2"][this.selected_layer as usize])))
                .child(div().flex().flex_wrap().gap_2().children(assignment_buttons)),
        )
        .child(
            Dashboard::surface()
                .p_5()
                .flex()
                .flex_col()
                .gap_3()
                .child(Dashboard::section_label("RAW KEY SLOTS · K99 V2 LABEL ORDER (G75 PRO UNVERIFIED)"))
                .child(div().flex().flex_wrap().gap_1().children(key_slots)),
        )
        .child(div().text_sm().text_color(gpui::rgb(MUTED)).child(this.control_message.clone()))
}
