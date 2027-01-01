use crate::{device, services::KeyboardService, ui};

fn write_diagnostic(filename: &str, result: &str) -> std::io::Result<()> {
    let path = std::env::temp_dir().join(filename);
    std::fs::write(&path, result)
}

fn emit_diagnostic(filename: &str, result: &str) {
    let path = std::env::temp_dir().join(filename);
    let write_result = write_diagnostic(filename, result);
    println!("{result}");
    if let Err(error) = write_result {
        eprintln!(
            "Could not write diagnostic report {}: {error}",
            path.display()
        );
        std::process::exit(1);
    }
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

type DiagnosticRun = fn() -> Result<String, String>;

struct DiagnosticCommand {
    flags: &'static [&'static str],
    report_file: &'static str,
    error_prefix: Option<&'static str>,
    run: DiagnosticRun,
}

/// Order is CLI precedence: the first matching entry wins, matching the
/// original `if` chain exactly.
const DIAGNOSTIC_COMMANDS: &[DiagnosticCommand] = &[
    DiagnosticCommand {
        flags: &["--test-brightness"],
        report_file: "mchose-control-brightness-test.txt",
        error_prefix: None,
        run: KeyboardService::brightness_write_test,
    },
    DiagnosticCommand {
        flags: &["--test-rgb"],
        report_file: "mchose-control-rgb-test.txt",
        error_prefix: None,
        run: KeyboardService::rgb_write_test,
    },
    DiagnosticCommand {
        flags: &["--probe-mhub"],
        report_file: "mchose-control-mhub-probe.txt",
        error_prefix: None,
        run: KeyboardService::probe_mhub_commands,
    },
    DiagnosticCommand {
        flags: &["--probe-receiver-macro"],
        report_file: "mchose-receiver-macro-read.txt",
        error_prefix: None,
        run: crate::services::read_receiver_macro_raw,
    },
    DiagnosticCommand {
        flags: &["--probe-receiver-state"],
        report_file: "mchose-receiver-state-read.txt",
        error_prefix: None,
        run: crate::services::read_state_summary,
    },
    DiagnosticCommand {
        flags: &["--probe-receiver-signature"],
        report_file: "mchose-receiver-signature-read.txt",
        error_prefix: None,
        run: crate::services::read_receiver_signature,
    },
    DiagnosticCommand {
        flags: &["--probe-receiver-link"],
        report_file: "mchose-receiver-link-read.txt",
        error_prefix: None,
        run: crate::services::read_receiver_link_state,
    },
    DiagnosticCommand {
        flags: &["--probe-receiver-keymap"],
        report_file: "mchose-receiver-keymap-read.txt",
        error_prefix: None,
        run: crate::services::read_receiver_key_layers,
    },
    DiagnosticCommand {
        flags: &["--capture-receiver-key"],
        report_file: "mchose-receiver-key-capture.txt",
        error_prefix: Some("Receiver key capture failed: "),
        run: crate::services::capture_receiver_key_usage,
    },
    DiagnosticCommand {
        flags: &["--capture-receiver-key-batch"],
        report_file: "mchose-receiver-key-batch.txt",
        error_prefix: Some("Receiver key batch capture failed: "),
        run: crate::services::capture_receiver_key_batch,
    },
    DiagnosticCommand {
        flags: &[
            "--test-receiver-macro-playback",
            "--test-receiver-macro-roundtrip",
        ],
        report_file: "mchose-receiver-macro-playback.txt",
        error_prefix: Some("Macro test failed safely: "),
        run: crate::services::test_receiver_macro_playback,
    },
    DiagnosticCommand {
        flags: &["--test-receiver-light-visible"],
        report_file: "mchose-receiver-light-test.txt",
        error_prefix: Some("Receiver light-visible test failed safely: "),
        run: crate::services::test_receiver_light_visible,
    },
    DiagnosticCommand {
        flags: &["--test-receiver-rgb-visible"],
        report_file: "mchose-receiver-rgb-test.txt",
        error_prefix: Some("Receiver RGB-visible test failed safely: "),
        run: crate::services::test_receiver_rgb_visible,
    },
    DiagnosticCommand {
        flags: &["--test-receiver-key-sync"],
        report_file: "mchose-receiver-key-sync.txt",
        error_prefix: Some("Receiver key-sync test failed safely: "),
        run: crate::services::test_receiver_key_sync,
    },
    DiagnosticCommand {
        flags: &["--test-receiver-parity-ops"],
        report_file: "mchose-receiver-parity-ops.txt",
        error_prefix: Some("Receiver parity test failed safely: "),
        run: crate::services::test_receiver_parity_ops,
    },
    DiagnosticCommand {
        flags: &["--test-receiver-key-slot"],
        report_file: "mchose-receiver-slot-test.txt",
        error_prefix: Some("Receiver key-slot test failed safely: "),
        run: crate::services::test_receiver_key_slot,
    },
    DiagnosticCommand {
        flags: &["--probe-wired"],
        report_file: "mchose-control-probe-result.txt",
        error_prefix: None,
        run: KeyboardService::probe,
    },
];

fn matching_diagnostic_command<'a>(
    args: &[String],
    commands: &'a [DiagnosticCommand],
) -> Option<&'a DiagnosticCommand> {
    commands.iter().find(|command| {
        command
            .flags
            .iter()
            .any(|flag| args.iter().any(|arg| arg == flag))
    })
}

fn format_diagnostic_error(prefix: Option<&str>, error: String) -> String {
    match prefix {
        Some(prefix) => format!("{prefix}{error}"),
        None => error,
    }
}

fn run_diagnostic_command(command: &DiagnosticCommand) -> String {
    (command.run)().unwrap_or_else(|error| format_diagnostic_error(command.error_prefix, error))
}

pub(crate) fn run() {
    attach_parent_console_for_cli();

    let args: Vec<String> = std::env::args().collect();
    if let Some(command) = matching_diagnostic_command(&args, DIAGNOSTIC_COMMANDS) {
        let result = run_diagnostic_command(command);
        emit_diagnostic(command.report_file, &result);
        return;
    }
    let devices = device::scan_devices();
    if args.iter().any(|arg| arg == "--list-devices") {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    fn expected_table() -> Vec<(&'static [&'static str], &'static str, Option<&'static str>)> {
        vec![
            (
                &["--test-brightness"],
                "mchose-control-brightness-test.txt",
                None,
            ),
            (&["--test-rgb"], "mchose-control-rgb-test.txt", None),
            (&["--probe-mhub"], "mchose-control-mhub-probe.txt", None),
            (
                &["--probe-receiver-macro"],
                "mchose-receiver-macro-read.txt",
                None,
            ),
            (
                &["--probe-receiver-state"],
                "mchose-receiver-state-read.txt",
                None,
            ),
            (
                &["--probe-receiver-signature"],
                "mchose-receiver-signature-read.txt",
                None,
            ),
            (
                &["--probe-receiver-link"],
                "mchose-receiver-link-read.txt",
                None,
            ),
            (
                &["--probe-receiver-keymap"],
                "mchose-receiver-keymap-read.txt",
                None,
            ),
            (
                &["--capture-receiver-key"],
                "mchose-receiver-key-capture.txt",
                Some("Receiver key capture failed: "),
            ),
            (
                &["--capture-receiver-key-batch"],
                "mchose-receiver-key-batch.txt",
                Some("Receiver key batch capture failed: "),
            ),
            (
                &[
                    "--test-receiver-macro-playback",
                    "--test-receiver-macro-roundtrip",
                ],
                "mchose-receiver-macro-playback.txt",
                Some("Macro test failed safely: "),
            ),
            (
                &["--test-receiver-light-visible"],
                "mchose-receiver-light-test.txt",
                Some("Receiver light-visible test failed safely: "),
            ),
            (
                &["--test-receiver-rgb-visible"],
                "mchose-receiver-rgb-test.txt",
                Some("Receiver RGB-visible test failed safely: "),
            ),
            (
                &["--test-receiver-key-sync"],
                "mchose-receiver-key-sync.txt",
                Some("Receiver key-sync test failed safely: "),
            ),
            (
                &["--test-receiver-parity-ops"],
                "mchose-receiver-parity-ops.txt",
                Some("Receiver parity test failed safely: "),
            ),
            (
                &["--test-receiver-key-slot"],
                "mchose-receiver-slot-test.txt",
                Some("Receiver key-slot test failed safely: "),
            ),
            (&["--probe-wired"], "mchose-control-probe-result.txt", None),
        ]
    }

    #[test]
    fn diagnostic_table_preserves_flags_report_files_and_precedence() {
        let expected = expected_table();
        assert_eq!(DIAGNOSTIC_COMMANDS.len(), expected.len());
        for (command, (flags, report_file, error_prefix)) in
            DIAGNOSTIC_COMMANDS.iter().zip(expected)
        {
            assert_eq!(command.flags, flags);
            assert_eq!(command.report_file, report_file);
            assert_eq!(command.error_prefix, error_prefix);
        }
        let mut report_files: Vec<_> = DIAGNOSTIC_COMMANDS
            .iter()
            .map(|command| command.report_file)
            .collect();
        report_files.sort_unstable();
        report_files.dedup();
        assert_eq!(report_files.len(), DIAGNOSTIC_COMMANDS.len());
    }

    #[test]
    fn diagnostic_matching_honors_aliases_order_and_no_match() {
        assert!(
            matching_diagnostic_command(&args(&["mchose-control"]), DIAGNOSTIC_COMMANDS).is_none()
        );
        assert!(
            matching_diagnostic_command(
                &args(&["mchose-control", "--list-devices"]),
                DIAGNOSTIC_COMMANDS
            )
            .is_none()
        );

        let macro_playback = matching_diagnostic_command(
            &args(&["mchose-control", "--test-receiver-macro-playback"]),
            DIAGNOSTIC_COMMANDS,
        )
        .expect("playback flag should match");
        let macro_roundtrip = matching_diagnostic_command(
            &args(&["mchose-control", "--test-receiver-macro-roundtrip"]),
            DIAGNOSTIC_COMMANDS,
        )
        .expect("roundtrip alias should match");
        assert!(std::ptr::eq(macro_playback, macro_roundtrip));
        assert_eq!(
            macro_playback.report_file,
            "mchose-receiver-macro-playback.txt"
        );

        let precedence = matching_diagnostic_command(
            &args(&["mchose-control", "--probe-wired", "--test-rgb"]),
            DIAGNOSTIC_COMMANDS,
        )
        .expect("both flags should match");
        assert_eq!(precedence.flags, &["--test-rgb"]);
        assert_eq!(precedence.report_file, "mchose-control-rgb-test.txt");
    }

    #[test]
    fn diagnostic_error_formatting_keeps_existing_prefixes() {
        assert_eq!(
            format_diagnostic_error(None, "raw failure".into()),
            "raw failure"
        );
        assert_eq!(
            format_diagnostic_error(Some("Macro test failed safely: "), "boom".into()),
            "Macro test failed safely: boom"
        );
    }
}
