mod components;
mod keyboard_layout;
mod pages;
mod theme;

use crate::device::{DeviceSummary, scan_devices};
use gpui::{
    App, Bounds, Context, FontWeight, KeyBinding, Render, TaskExt, TitlebarOptions, Window,
    WindowBounds, WindowOptions, actions, div, prelude::*, px, size,
};
use std::time::Duration;
use theme::*;

#[cfg(target_os = "macos")]
actions!(
    mchose_control,
    [
        QuitApp,
        CloseAppWindow,
        MinimizeAppWindow,
        HideApp,
        HideOtherApps
    ]
);

#[cfg(not(target_os = "macos"))]
actions!(mchose_control, [QuitApp, CloseAppWindow]);

/// Install standard platform window-management shortcuts and (on macOS) the
/// native menu bar. GPUI apps have no menu bar by default, which leaves
/// Cmd+Q, Cmd+W, Cmd+M, and Cmd+H inert on macOS.
fn install_native_chrome(cx: &mut App) {
    cx.on_action(|_: &QuitApp, cx| cx.quit());
    cx.on_action(|_: &CloseAppWindow, cx| {
        let window = cx
            .active_window()
            .or_else(|| cx.windows().into_iter().next());
        if let Some(window) = window {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    });

    #[cfg(target_os = "macos")]
    {
        use gpui::{Menu, MenuItem, SystemMenuType};
        cx.bind_keys([
            KeyBinding::new("cmd-q", QuitApp, None),
            KeyBinding::new("cmd-w", CloseAppWindow, None),
            KeyBinding::new("cmd-m", MinimizeAppWindow, None),
            KeyBinding::new("cmd-h", HideApp, None),
            KeyBinding::new("cmd-alt-h", HideOtherApps, None),
        ]);
        cx.on_action(|_: &MinimizeAppWindow, cx| {
            if let Some(window) = cx.active_window() {
                let _ = window.update(cx, |_, window, _| window.minimize_window());
            }
        });
        cx.on_action(|_: &HideApp, cx| cx.hide());
        cx.on_action(|_: &HideOtherApps, cx| cx.hide_other_apps());

        cx.set_menus(vec![
            Menu {
                name: "MCHOSE Control".into(),
                disabled: false,
                items: vec![
                    MenuItem::os_submenu("Services", SystemMenuType::Services),
                    MenuItem::separator(),
                    MenuItem::action("Hide MCHOSE Control", HideApp),
                    MenuItem::action("Hide Others", HideOtherApps),
                    MenuItem::separator(),
                    MenuItem::action("Quit MCHOSE Control", QuitApp),
                ],
            },
            Menu {
                name: "Window".into(),
                disabled: false,
                items: vec![
                    MenuItem::action("Minimize", MinimizeAppWindow),
                    MenuItem::action("Close Window", CloseAppWindow),
                ],
            },
        ]);
    }

    #[cfg(not(target_os = "macos"))]
    {
        cx.bind_keys([
            KeyBinding::new("ctrl-q", QuitApp, None),
            KeyBinding::new("ctrl-w", CloseAppWindow, None),
        ]);
    }
}

fn open_dashboard(cx: &mut App, devices: Vec<DeviceSummary>) {
    let bounds = Bounds::centered(None, size(px(1360.), px(880.)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(1060.), px(680.))),
            titlebar: Some(TitlebarOptions {
                title: Some("MCHOSE Control".into()),
                ..Default::default()
            }),
            app_id: Some("dev.local.mchose-control".into()),
            ..Default::default()
        },
        move |window, cx| {
            let dashboard = cx.new(|cx| Dashboard::new(devices.clone(), cx));
            dashboard.update(cx, |this, cx| this.start_auto_rescan(window, cx));
            dashboard
        },
    )
    .detach_and_log_err(cx);
}

/// Locate the bundled app logo across macOS `.app` bundles, portable
/// Windows/Linux builds, Linux FHS installs, and local dev builds.
fn logo_path() -> Option<std::path::PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        for candidate in [
            exe_dir.join("../Resources/logo.png"),
            exe_dir.join("logo.png"),
            exe_dir.join("assets/logo.png"),
            exe_dir.join("../share/mchose-control/logo.png"),
        ] {
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    let dev = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/logo.png");
    dev.exists().then_some(dev)
}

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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OperationStatus {
    Idle,
    Busy,
    Ok,
    Warning,
    Error,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Overview => "Device",
            Self::Keys => "Key Mapping",
            Self::Lighting => "Lighting",
            Self::Macros => "Macros",
            Self::Performance => "Performance",
            Self::Profiles => "Profiles",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Overview => "Connection and keyboard status",
            Self::Keys => "Remap keys across layers",
            Self::Lighting => "Effects, brightness, and per-key colors",
            Self::Macros => "Build key sequences and assign them to a key",
            Self::Performance => "Polling rate, latency, and sleep",
            Self::Profiles => "Save and restore configurations",
        }
    }
}

struct Dashboard {
    page: Page,
    devices: Vec<DeviceSummary>,
    brightness: Option<u8>,
    device_state: Option<crate::services::KeyboardSnapshot>,
    state_status: OperationStatus,
    reading_state: bool,
    reading_secondary: bool,
    secondary_epoch: u64,
    action_busy: bool,
    pending_perf_ops: Vec<crate::services::PerfOp>,
    perf_worker_running: bool,
    perf_last_success: &'static str,
    control_message: String,
    control_status: OperationStatus,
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
    confirm_delete_profile: Option<usize>,
}

impl Dashboard {
    fn new(devices: Vec<DeviceSummary>, cx: &mut Context<Self>) -> Self {
        let (library, library_message) = match crate::services::local_library::LocalLibrary::load()
        {
            Ok(library) => (library, String::new()),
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
            state_status: OperationStatus::Idle,
            reading_state: false,
            reading_secondary: false,
            secondary_epoch: 0,
            action_busy: false,
            pending_perf_ops: Vec::new(),
            perf_worker_running: false,
            perf_last_success: "Settings updated.",
            control_message: "Ready".into(),
            control_status: OperationStatus::Idle,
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
            confirm_delete_profile: None,
        };
        if has_device {
            this.trigger_sync_state(cx);
        }
        this
    }

    fn nav_item(current: Page, page: Page, cx: &mut Context<Self>) -> impl IntoElement + 'static {
        let active = current == page;
        div()
            .id(("nav", page as usize))
            .h(px(36.))
            .px_3()
            .rounded_lg()
            .bg(gpui::rgb(if active { ACCENT_SURFACE } else { SIDEBAR_BG }))
            .flex()
            .items_center()
            .gap_2()
            .cursor_pointer()
            .hover(|s| {
                if active {
                    s
                } else {
                    s.bg(gpui::rgb(PANEL_HOVER))
                }
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.page = page;
                this.confirm_factory_reset = false;
                this.confirm_delete_profile = None;
                cx.notify();
            }))
            .child(
                div()
                    .w(px(6.))
                    .h(px(6.))
                    .rounded_full()
                    .bg(gpui::rgb(if active { ACCENT } else { BORDER_STRONG })),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(gpui::rgb(if active { ACCENT } else { TEXT }))
                    .child(page.title()),
            )
    }

    fn nav_group_label(label: &'static str) -> impl IntoElement {
        div()
            .px_3()
            .pt_4()
            .pb_2()
            .text_size(px(10.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::rgb(MUTED))
            .child(label)
    }

    /// Periodically re-enumerate HID devices while the window is active.
    /// Refreshing the keyboard snapshot is triggered only when the scanned
    /// device list changes, so periodic rescans stay lightweight. Skipped when
    /// minimized/hidden or while another keyboard action is already running.
    fn start_auto_rescan(&mut self, window: &Window, cx: &mut Context<Self>) {
        const AUTO_RESCAN_INTERVAL: Duration = Duration::from_secs(30);
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(AUTO_RESCAN_INTERVAL).await;
                let active = cx
                    .update(|window, _| window.is_window_active())
                    .unwrap_or(false);
                if !active {
                    continue;
                }
                let devices = cx
                    .background_executor()
                    .spawn(async { scan_devices() })
                    .await;
                let updated = this.update(cx, |this, cx| {
                    if this.action_busy
                        || this.reading_state
                        || this.reading_secondary
                        || !this.pending_perf_ops.is_empty()
                    {
                        return;
                    }
                    let changed = this.devices != devices;
                    this.devices = devices;
                    if changed {
                        this.trigger_sync_state(cx);
                    }
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn os_mode_label(mac_active: bool) -> &'static str {
        if mac_active {
            "Mac mode"
        } else {
            "Windows / Custom"
        }
    }

    pub(super) fn battery_link_summary(snapshot: &crate::services::KeyboardSnapshot) -> String {
        if !snapshot.is_wireless {
            return "USB-C wired".to_string();
        }
        let link = if snapshot.is_bluetooth {
            "Bluetooth"
        } else {
            "2.4 GHz"
        };
        let pct = snapshot.battery_raw.min(100);
        if snapshot.battery_full() {
            format!("{link} · {pct}% · Full")
        } else if snapshot.battery_charging() {
            format!("{link} · {pct}% · Charging")
        } else {
            format!("{link} · {pct}%")
        }
    }

    fn os_mode_short(mac_active: bool) -> &'static str {
        if mac_active { "Mac" } else { "Windows" }
    }

    pub(super) fn active_device(&self) -> Option<&DeviceSummary> {
        crate::device::select_active_device(&self.devices)
    }

    pub(super) fn active_bluetooth_disabled(&self) -> bool {
        self.active_device()
            .is_some_and(DeviceSummary::is_bluetooth_g75)
    }

    fn sidebar_identity(&self) -> gpui::Div {
        let bluetooth_disabled = self.active_bluetooth_disabled();
        div()
            .px_4()
            .py_3()
            .rounded_xl()
            .bg(gpui::rgb(PANEL_2))
            .border_1()
            .border_color(gpui::rgb(BORDER))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::rgb(TEXT))
                            .child(format!("MCHOSE {}", crate::model::active().display_name)),
                    )
                    .child(div().w(px(8.)).h(px(8.)).rounded_full().bg(gpui::rgb(
                        if self.devices.is_empty() {
                            BORDER_STRONG
                        } else if bluetooth_disabled {
                            AMBER
                        } else {
                            GREEN
                        },
                    ))),
            )
            .child({
                let (link, mode) = if bluetooth_disabled {
                    ("Bluetooth · disabled".to_string(), "—".to_string())
                } else {
                    match self.device_state.as_ref() {
                        Some(snapshot) => (
                            Self::battery_link_summary(snapshot),
                            Self::os_mode_short(snapshot.mac_mode_active).to_string(),
                        ),
                        None => (
                            if self.devices.is_empty() {
                                "Not connected".to_string()
                            } else {
                                "Connected".to_string()
                            },
                            "—".to_string(),
                        ),
                    }
                };
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_xs()
                            .text_color(gpui::rgb(MUTED))
                            .truncate()
                            .child(link),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(gpui::rgb(
                                if self
                                    .device_state
                                    .as_ref()
                                    .is_some_and(|s| s.mac_mode_active)
                                {
                                    AMBER
                                } else {
                                    MUTED
                                },
                            ))
                            .child(mode),
                    )
            })
    }
}

impl Render for Dashboard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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

        let link_chip = if self.active_bluetooth_disabled() {
            Self::status_chip("Bluetooth disabled", AMBER, AMBER_SURFACE)
        } else if let Some(snapshot) = self.device_state.as_ref() {
            Self::status_chip(Self::battery_link_summary(snapshot), GREEN, GREEN_SURFACE)
        } else if self.devices.is_empty() {
            Self::status_chip("Not connected", MUTED, PANEL_2)
        } else {
            Self::status_chip("Connected", ACCENT_BRIGHT, ACCENT_SURFACE)
        };

        let mode_chip = self.device_state.as_ref().map(|snapshot| {
            let label = Self::os_mode_label(snapshot.mac_mode_active);
            if snapshot.mac_mode_active {
                Self::status_chip(label, AMBER, AMBER_SURFACE)
            } else {
                Self::status_chip(label, GREEN, GREEN_SURFACE)
            }
        });

        let status_dot = if self.action_busy
            || self.reading_state
            || self.reading_secondary
            || self.control_status == OperationStatus::Busy
        {
            ACCENT_BRIGHT
        } else {
            match self.control_status {
                OperationStatus::Error => RED,
                OperationStatus::Warning => AMBER,
                OperationStatus::Ok => GREEN,
                OperationStatus::Idle => {
                    if self.devices.is_empty() {
                        BORDER_STRONG
                    } else if self.active_bluetooth_disabled() {
                        AMBER
                    } else {
                        GREEN
                    }
                }
                OperationStatus::Busy => ACCENT_BRIGHT,
            }
        };
        let (footer_badge, footer_badge_color) = if self.action_busy || self.reading_state {
            ("In progress", ACCENT_BRIGHT)
        } else if self.reading_secondary {
            ("Syncing keys", ACCENT_BRIGHT)
        } else if self.active_bluetooth_disabled()
            && matches!(self.control_status, OperationStatus::Warning)
        {
            ("Bluetooth disabled", AMBER)
        } else {
            match self.control_status {
                OperationStatus::Error => ("Action failed", RED),
                OperationStatus::Warning => ("Saved · refresh failed", AMBER),
                OperationStatus::Ok => ("Verified", GREEN),
                OperationStatus::Idle | OperationStatus::Busy => ("Ready", MUTED),
            }
        };

        div()
            .size_full()
            .flex()
            .bg(gpui::rgb(BG))
            .text_color(gpui::rgb(TEXT))
            // ── Sidebar ──────────────────────────────────────────────────────
            .child(
                div()
                    .w(px(248.))
                    .h_full()
                    .flex_none()
                    .bg(gpui::rgb(SIDEBAR_BG))
                    .border_r_1()
                    .border_color(gpui::rgb(BORDER))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px_5()
                            .pt_5()
                            .pb_3()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(if let Some(path) = logo_path() {
                                gpui::img(path).w(px(34.)).h(px(34.)).into_any_element()
                            } else {
                                div()
                                    .w(px(34.))
                                    .h(px(34.))
                                    .rounded_lg()
                                    .bg(gpui::rgb(INK))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(gpui::rgb(0xffffff))
                                    .child("M")
                                    .into_any_element()
                            })
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .child("MCHOSE"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.))
                                            .text_color(gpui::rgb(MUTED))
                                            .child("CONTROL"),
                                    ),
                            ),
                    )
                    .child(div().px_4().pb_2().child(self.sidebar_identity()))
                    .child(
                        div()
                            .id("sidebar-scroll")
                            .flex_1()
                            .min_h(px(0.))
                            .px_3()
                            .pb_3()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(Self::nav_group_label("DEVICE"))
                            .child(Self::nav_item(self.page, Page::Overview, cx))
                            .child(Self::nav_group_label("KEYBOARD"))
                            .child(Self::nav_item(self.page, Page::Keys, cx))
                            .child(Self::nav_item(self.page, Page::Lighting, cx))
                            .child(Self::nav_item(self.page, Page::Macros, cx))
                            .child(Self::nav_item(self.page, Page::Performance, cx))
                            .child(Self::nav_group_label("LIBRARY"))
                            .child(Self::nav_item(self.page, Page::Profiles, cx)),
                    ),
            )
            // ── Workspace ────────────────────────────────────────────────────
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_none()
                            .px_7()
                            .pt_5()
                            .pb_4()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .min_w(px(0.))
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_weight(FontWeight::BOLD)
                                            .line_height(px(26.))
                                            .text_color(gpui::rgb(TEXT))
                                            .child(self.page.title()),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(gpui::rgb(MUTED))
                                            .child(self.page.description()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .gap_2()
                                    .when_some(mode_chip, |row, chip| row.child(chip))
                                    .child(link_chip)
                                    .child(
                                        div()
                                            .id("refresh-button")
                                            .h(px(34.))
                                            .px_3()
                                            .rounded_lg()
                                            .border_1()
                                            .border_color(gpui::rgb(BORDER))
                                            .bg(gpui::rgb(PANEL))
                                            .flex()
                                            .items_center()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(gpui::rgb(TEXT))
                                            .cursor_pointer()
                                            .hover(|s| {
                                                s.bg(gpui::rgb(PANEL_HOVER))
                                                    .border_color(gpui::rgb(BORDER_STRONG))
                                            })
                                            .on_click(refresh)
                                            .child("Rescan"),
                                    )
                                    .child(
                                        div()
                                            .id("read-device-state")
                                            .h(px(34.))
                                            .px_4()
                                            .rounded_lg()
                                            .bg(gpui::rgb(INK))
                                            .flex()
                                            .items_center()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(gpui::rgb(0xffffff))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(gpui::rgb(INK_HOVER)))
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
                            .min_h(px(0.))
                            .w_full()
                            .overflow_y_scroll()
                            .px_7()
                            .pb_6()
                            .flex()
                            .flex_col()
                            .gap_5()
                            .child(page_content),
                    )
                    .child(
                        div()
                            .flex_none()
                            .h(px(36.))
                            .px_7()
                            .border_t_1()
                            .border_color(gpui::rgb(BORDER))
                            .bg(gpui::rgb(SIDEBAR_BG))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .min_w(px(0.))
                                    .child(
                                        div()
                                            .flex_none()
                                            .w(px(7.))
                                            .h(px(7.))
                                            .rounded_full()
                                            .bg(gpui::rgb(status_dot)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui::rgb(TEXT))
                                            .truncate()
                                            .child(self.control_message.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(gpui::rgb(footer_badge_color))
                                    .flex_none()
                                    .child(footer_badge),
                            ),
                    ),
            )
    }
}

pub(crate) fn launch(devices: Vec<DeviceSummary>) {
    let app = gpui_platform::application();
    app.on_reopen(|cx| {
        cx.activate(true);
        open_dashboard(cx, scan_devices());
    });
    app.run(move |cx: &mut App| {
        install_native_chrome(cx);
        cx.activate(true);
        open_dashboard(cx, devices);
    });
}
