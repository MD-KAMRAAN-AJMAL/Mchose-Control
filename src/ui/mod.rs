mod components;
mod keyboard_layout;
mod pages;
mod theme;

use crate::device::{DeviceSummary, scan_devices};
use gpui::{
    App, Application, Bounds, Context, FontWeight, Render, Window, WindowBounds, WindowOptions,
    div, prelude::*, px, size,
};
use theme::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Overview,
    Keys,
    Lighting,
    Macros,
    Performance,
    Profiles,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyCategory {
    Basic,
    Shortcuts,
    Media,
    Mouse,
    Macros,
    Special,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Keys => "Key Mapping",
            Self::Lighting => "Lighting Studio",
            Self::Macros => "Macros",
            Self::Performance => "Performance",
            Self::Profiles => "Profiles",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Overview => "G75 Pro connection health, live telemetry, and quick preview",
            Self::Keys => "Interactive 82-key G75 Pro layout across Default, Fn, and Fn2 layers",
            Self::Lighting => "16 lighting effects, 1–9 brightness, speed, and per-key RGB studio",
            Self::Macros => "Build key sequences and click any key on the keyboard to assign",
            Self::Performance => "Polling rate, latency, OS mode, Windows lock, and wireless sleep",
            Self::Profiles => "Save, duplicate, and apply complete G75 Pro configurations",
        }
    }
}

struct Dashboard {
    page: Page,
    devices: Vec<DeviceSummary>,
    brightness: Option<u8>,
    device_state: Option<crate::services::KeyboardSnapshot>,
    state_message: String,
    reading_state: bool,
    action_busy: bool,
    control_message: String,
    selected_layer: u8,
    selected_key: usize,
    key_category: KeyCategory,
    selected_led: usize,
    rgb_brush: [u8; 3],
    paint_on_click: bool,
    library: crate::services::local_library::LocalLibrary,
    library_message: String,
    selected_macro: usize,
    macro_mode: u8,
    confirm_factory_reset: bool,
}

impl Dashboard {
    fn new(devices: Vec<DeviceSummary>, cx: &mut Context<Self>) -> Self {
        let (library, library_message) = match crate::services::local_library::LocalLibrary::load()
        {
            Ok(library) => (
                library,
                "Macros and profiles are saved locally on this Mac.".into(),
            ),
            Err(error) => (
                crate::services::local_library::LocalLibrary::default(),
                format!("Local library could not be loaded: {error}"),
            ),
        };
        let has_device = !devices.is_empty();
        let mut this = Self {
            page: Page::Overview,
            devices,
            brightness: None,
            device_state: None,
            state_message: if has_device {
                "Syncing with G75 Pro…".into()
            } else {
                "Connect G75 Pro via USB-C or 2.4 GHz receiver and click Sync.".into()
            },
            reading_state: false,
            action_busy: false,
            control_message: "Ready · every hardware write is verified with full-block readback."
                .into(),
            selected_layer: 0,
            selected_key: 9, // Physical 'A' key by default for quick remaps/macros
            key_category: KeyCategory::Basic,
            selected_led: 9,
            rgb_brush: [0, 83, 226],
            paint_on_click: true,
            library,
            library_message,
            selected_macro: 0,
            macro_mode: 1,
            confirm_factory_reset: false,
        };
        if has_device {
            this.trigger_sync_state(cx);
        }
        this
    }

    fn nav_item(
        current: Page,
        page: Page,
        icon: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + 'static {
        let active = current == page;
        div()
            .id(("nav", page as usize))
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .rounded_lg()
            .border_1()
            .border_color(gpui::rgb(if active { ACCENT_BRIGHT } else { SIDEBAR_BG }))
            .bg(gpui::rgb(if active { ACCENT_SURFACE } else { SIDEBAR_BG }))
            .text_color(gpui::rgb(if active { TEXT } else { MUTED }))
            .cursor_pointer()
            .hover(|s| {
                s.bg(gpui::rgb(if active {
                    ACCENT_SURFACE
                } else {
                    PANEL
                }))
                .text_color(gpui::rgb(TEXT))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.page = page;
                this.confirm_factory_reset = false;
                cx.notify();
            }))
            .child(
                div()
                    .w(px(22.))
                    .text_center()
                    .text_sm()
                    .text_color(gpui::rgb(if active { ACCENT_BRIGHT } else { MUTED }))
                    .child(icon),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .child(page.title()),
            )
    }
}

impl Render for Dashboard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let nav_spec = [
            (Page::Overview, "◫"),
            (Page::Keys, "⌘"),
            (Page::Lighting, "✦"),
            (Page::Macros, "⌁"),
            (Page::Performance, "◷"),
            (Page::Profiles, "▤"),
        ];
        let mut nav = Vec::new();
        for (page, icon) in nav_spec {
            nav.push(Self::nav_item(self.page, page, icon, cx));
        }

        let refresh = cx.listener(|this, _, _, cx| {
            this.devices = scan_devices();
            this.trigger_sync_state(cx);
        });
        let read_state = cx.listener(|this, _, _, cx| {
            this.trigger_sync_state(cx);
        });

        let page_content = match self.page {
            Page::Overview => self.overview(cx),
            Page::Keys => pages::keys::render(self, cx),
            Page::Lighting => self.lighting_page(cx),
            Page::Macros => pages::macros::render(self, cx),
            Page::Performance => pages::performance::render(self, cx),
            Page::Profiles => pages::profiles::render(self, cx),
        };

        let link_chip = if let Some(snapshot) = self.device_state.as_ref() {
            Self::status_chip(
                if snapshot.is_wireless {
                    format!("2.4 GHz · {}%", snapshot.battery_raw.min(100))
                } else {
                    "USB-C WIRED".into()
                },
                GREEN,
                GREEN_SURFACE,
            )
        } else if self.devices.is_empty() {
            Self::status_chip("NO DEVICE", MUTED, PANEL_2)
        } else {
            Self::status_chip("DEVICE FOUND", ACCENT_BRIGHT, ACCENT_SURFACE)
        };

        let mode_chip = self.device_state.as_ref().map(|snapshot| {
            if snapshot.mac_mode == 2 {
                Self::status_chip("MAC MODE (BUILT-IN)", AMBER, AMBER_SURFACE)
            } else {
                Self::status_chip("WIN / CUSTOM MODE", GREEN, GREEN_SURFACE)
            }
        });

        let is_err = self.control_message.contains("failed")
            || self.control_message.contains("Err")
            || self.control_message.contains("Timeout")
            || self.control_message.contains("not ");
        let status_dot = if self.action_busy || self.reading_state {
            ACCENT_BRIGHT
        } else if is_err {
            RED
        } else {
            GREEN
        };

        div()
            .size_full()
            .flex()
            .bg(gpui::rgb(BG))
            .text_color(gpui::rgb(TEXT))
            .child(
                div()
                    .w(px(224.))
                    .h_full()
                    .bg(gpui::rgb(SIDEBAR_BG))
                    .border_r_1()
                    .border_color(gpui::rgb(BORDER))
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .px_2()
                            .py_2()
                            .child(
                                div()
                                    .w(px(36.))
                                    .h(px(36.))
                                    .rounded_lg()
                                    .bg(gpui::rgb(ACCENT))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui::rgb(TEXT))
                                    .child("M"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(gpui::rgb(TEXT))
                                            .child("MCHOSE CONTROL"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui::rgb(MUTED))
                                            .child("G75 Pro Studio"),
                                    ),
                            ),
                    )
                    .child(div().h(px(1.)).w_full().bg(gpui::rgb(BORDER)))
                    .child(div().flex().flex_col().gap_1().children(nav))
                    .child(
                        div()
                            .mt_auto()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                Self::surface()
                                    .p_4()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(gpui::rgb(ACCENT_BRIGHT))
                                            .child("G75 PRO PROTOCOL"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui::rgb(MUTED))
                                            .child("Layer 0 remaps and macros auto-enable Win/Custom mode (0x00) and verify every write via readback."),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(gpui::rgb(0x5b6270))
                                    .child("v1.0.0 · Obsidian Studio"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(68.))
                            .px_7()
                            .bg(gpui::rgb(SIDEBAR_BG))
                            .border_b_1()
                            .border_color(gpui::rgb(BORDER))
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
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(gpui::rgb(TEXT))
                                            .child(self.page.title()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui::rgb(MUTED))
                                            .child(self.page.description()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(link_chip)
                                    .when_some(mode_chip, |row, chip| row.child(chip))
                                    .child(
                                        div()
                                            .id("refresh-button")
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
                                            .on_click(refresh)
                                            .child("Rescan"),
                                    )
                                    .child(
                                        div()
                                            .id("read-device-state")
                                            .px_3()
                                            .py_2()
                                            .rounded_lg()
                                            .bg(gpui::rgb(ACCENT))
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(gpui::rgb(TEXT))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(gpui::rgb(ACCENT_BRIGHT)))
                                            .on_click(read_state)
                                            .child(if self.reading_state {
                                                "Syncing…"
                                            } else {
                                                "Sync Keyboard"
                                            }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("page-scroll")
                            .flex_1()
                            .overflow_y_scroll()
                            .p_6()
                            .flex()
                            .flex_col()
                            .gap_5()
                            .child(page_content),
                    )
                    .child(
                        div()
                            .h(px(38.))
                            .px_6()
                            .bg(gpui::rgb(SIDEBAR_BG))
                            .border_t_1()
                            .border_color(gpui::rgb(BORDER))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .w(px(8.))
                                            .h(px(8.))
                                            .rounded_full()
                                            .bg(gpui::rgb(status_dot)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui::rgb(TEXT))
                                            .child(self.control_message.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(gpui::rgb(MUTED))
                                    .child(self.state_message.clone()),
                            ),
                    ),
            )
    }
}

pub(crate) fn launch(devices: Vec<DeviceSummary>) {
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1320.), px(860.)), cx);
        cx.activate(true);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |_, cx| cx.new(|cx| Dashboard::new(devices.clone(), cx)),
        )
        .expect("open MCHOSE HUB window");
    });
}
