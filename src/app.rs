use crate::{device, services::KeyboardService, ui};

fn write_diagnostic(filename: &str, result: &str) {
    let path = std::env::temp_dir().join(filename);
    let _ = std::fs::write(&path, result);
}

/// Release Windows builds use the GUI subsystem so double-clicking the app never
/// opens a console window. CLI diagnostics launched from a terminal can still
/// print to that terminal by attaching to the parent console and reconnecting
/// the standard output/error handles.
#[cfg(all(target_os = "windows", not(debug_assertions)))]
fn attach_parent_console_for_cli() {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        #[link_name = "AttachConsole"]
        fn attach_console(process_id: u32) -> i32;
        #[link_name = "GetFileType"]
        fn get_file_type(handle: *mut c_void) -> u32;
        #[link_name = "GetStdHandle"]
        fn get_std_handle(std_handle: u32) -> *mut c_void;
        #[link_name = "SetStdHandle"]
        fn set_std_handle(std_handle: u32, handle: *mut c_void) -> i32;
    }

    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
    const STD_ERROR_HANDLE: u32 = (-12i32) as u32;
    const FILE_TYPE_DISK: u32 = 1;
    const FILE_TYPE_PIPE: u32 = 3;

    fn handle_is_redirected(handle: *mut c_void) -> bool {
        matches!(
            unsafe { get_file_type(handle) },
            FILE_TYPE_DISK | FILE_TYPE_PIPE
        )
    }

    if std::env::args_os().len() <= 1 {
        return;
    }

    // Preserve redirected/piped stdout/stderr handles; only reconnect missing
    // or console handles after attaching to the parent terminal.
    let stdout_redirected = handle_is_redirected(unsafe { get_std_handle(STD_OUTPUT_HANDLE) });
    let stderr_redirected = handle_is_redirected(unsafe { get_std_handle(STD_ERROR_HANDLE) });
    if stdout_redirected && stderr_redirected {
        return;
    }
    if unsafe { attach_console(ATTACH_PARENT_PROCESS) } == 0 {
        return;
    }
    if let Ok(console) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
        let handle = console.as_raw_handle();
        unsafe {
            if !stdout_redirected {
                set_std_handle(STD_OUTPUT_HANDLE, handle);
            }
            if !stderr_redirected {
                set_std_handle(STD_ERROR_HANDLE, handle);
            }
        }
        // Keep the console handle open for the lifetime of the CLI command.
        std::mem::forget(console);
    }
}

#[cfg(not(all(target_os = "windows", not(debug_assertions))))]
fn attach_parent_console_for_cli() {}

pub(crate) fn run() {
    attach_parent_console_for_cli();

    if std::env::args().any(|arg| arg == "--test-brightness") {
        let result = KeyboardService::brightness_write_test().unwrap_or_else(|error| error);
        write_diagnostic("mchose-control-brightness-test.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--test-rgb") {
        let result = KeyboardService::rgb_write_test().unwrap_or_else(|error| error);
        write_diagnostic("mchose-control-rgb-test.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-wired-perf") {
        let result = KeyboardService::wired_perf_probe().unwrap_or_else(|error| error);
        write_diagnostic("mchose-control-wired-perf.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--test-wired-music-channel") {
        let result = KeyboardService::music_channel_visibility_test().unwrap_or_else(|error| error);
        write_diagnostic("mchose-control-music-channel-test.txt", &result);
        println!("{result}");
        return;
    }
    if let Some(index) = std::env::args().position(|arg| arg == "--test-wired-music-sync") {
        let listen_seconds = std::env::args()
            .nth(index + 1)
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(12)
            .clamp(2, 300);
        let result = crate::services::music_sync_diagnostic_test(listen_seconds);
        write_diagnostic("mchose-control-music-sync-test.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-mhub") {
        let result = KeyboardService::probe_mhub_commands().unwrap_or_else(|error| error);
        write_diagnostic("mchose-control-mhub-probe.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-receiver-macro") {
        let result = crate::services::read_receiver_macro_raw().unwrap_or_else(|error| error);
        write_diagnostic("mchose-receiver-macro-read.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-receiver-state") {
        let result = crate::services::read_state_summary().unwrap_or_else(|error| error);
        write_diagnostic("mchose-receiver-state-read.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-receiver-signature") {
        let result = crate::services::read_receiver_signature().unwrap_or_else(|error| error);
        write_diagnostic("mchose-receiver-signature-read.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-receiver-link") {
        let result = crate::services::read_receiver_link_state().unwrap_or_else(|error| error);
        write_diagnostic("mchose-receiver-link-read.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-receiver-keymap") {
        let result = crate::services::read_receiver_key_layers().unwrap_or_else(|error| error);
        write_diagnostic("mchose-receiver-keymap-read.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--capture-receiver-key") {
        let result = crate::services::capture_receiver_key_usage()
            .unwrap_or_else(|error| format!("Receiver key capture failed: {error}"));
        write_diagnostic("mchose-receiver-key-capture.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--capture-receiver-key-batch") {
        let result = crate::services::capture_receiver_key_batch()
            .unwrap_or_else(|error| format!("Receiver key batch capture failed: {error}"));
        write_diagnostic("mchose-receiver-key-batch.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| {
        arg == "--test-receiver-macro-playback" || arg == "--test-receiver-macro-roundtrip"
    }) {
        let result = crate::services::test_receiver_macro_playback()
            .unwrap_or_else(|error| format!("Macro test failed safely: {error}"));
        write_diagnostic("mchose-receiver-macro-playback.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--test-receiver-light-visible") {
        let result = crate::services::test_receiver_light_visible()
            .unwrap_or_else(|error| format!("Receiver light-visible test failed safely: {error}"));
        write_diagnostic("mchose-receiver-light-test.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--test-receiver-rgb-visible") {
        let result = crate::services::test_receiver_rgb_visible()
            .unwrap_or_else(|error| format!("Receiver RGB-visible test failed safely: {error}"));
        write_diagnostic("mchose-receiver-rgb-test.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--test-receiver-key-sync") {
        let result = crate::services::test_receiver_key_sync()
            .unwrap_or_else(|error| format!("Receiver key-sync test failed safely: {error}"));
        write_diagnostic("mchose-receiver-key-sync.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--test-receiver-parity-ops") {
        let result = crate::services::test_receiver_parity_ops()
            .unwrap_or_else(|error| format!("Receiver parity test failed safely: {error}"));
        write_diagnostic("mchose-receiver-parity-ops.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--test-receiver-key-slot") {
        let result = crate::services::test_receiver_key_slot()
            .unwrap_or_else(|error| format!("Receiver key-slot test failed safely: {error}"));
        write_diagnostic("mchose-receiver-slot-test.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-wired") {
        let result = KeyboardService::probe().unwrap_or_else(|error| error);
        write_diagnostic("mchose-control-probe-result.txt", &result);
        println!("{result}");
        return;
    }
    let devices = device::scan_devices();
    if std::env::args().any(|arg| arg == "--list-devices") {
        for device in &devices {
            println!(
                "{} | {} | VID:PID {:04X}:{:04X} | serial: {} | {} HID usage entries [{}] | {}",
                device.manufacturer,
                device.product,
                device.vendor_id,
                device.product_id,
                device.serial,
                device.collections,
                device.usages,
                device.permission
            );
        }
        return;
    }
    ui::launch(devices);
}
