use crate::{device, services::KeyboardService, ui};

pub(crate) fn run() {
    if std::env::args().any(|arg| arg == "--test-brightness") {
        let result = KeyboardService::brightness_write_test().unwrap_or_else(|error| error);
        let _ = std::fs::write("/tmp/mchose-control-brightness-test.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--test-rgb") {
        let result = KeyboardService::rgb_write_test().unwrap_or_else(|error| error);
        let _ = std::fs::write("/tmp/mchose-control-rgb-test.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-mhub") {
        let result = KeyboardService::probe_mhub_commands().unwrap_or_else(|error| error);
        let _ = std::fs::write("/tmp/mchose-control-mhub-probe.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-receiver-macro") {
        let result = crate::services::read_receiver_macro_raw().unwrap_or_else(|error| error);
        let _ = std::fs::write("/tmp/mchose-receiver-macro-read.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-receiver-state") {
        let result = crate::services::read_state_summary().unwrap_or_else(|error| error);
        let _ = std::fs::write("/tmp/mchose-receiver-state-read.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-receiver-signature") {
        let result = crate::services::read_receiver_signature().unwrap_or_else(|error| error);
        let _ = std::fs::write("/tmp/mchose-receiver-signature-read.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-receiver-link") {
        let result = crate::services::read_receiver_link_state().unwrap_or_else(|error| error);
        let _ = std::fs::write("/tmp/mchose-receiver-link-read.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-receiver-keymap") {
        let result = crate::services::read_receiver_key_layers().unwrap_or_else(|error| error);
        let _ = std::fs::write("/tmp/mchose-receiver-keymap-read.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--capture-receiver-key") {
        let result = crate::services::capture_receiver_key_usage()
            .unwrap_or_else(|error| format!("Receiver key capture failed: {error}"));
        let _ = std::fs::write("/tmp/mchose-receiver-key-capture.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--capture-receiver-key-batch") {
        let result = crate::services::capture_receiver_key_batch()
            .unwrap_or_else(|error| format!("Receiver key batch capture failed: {error}"));
        let _ = std::fs::write("/tmp/mchose-receiver-key-batch.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| {
        arg == "--test-receiver-macro-playback" || arg == "--test-receiver-macro-roundtrip"
    }) {
        let result = crate::services::test_receiver_macro_playback()
            .unwrap_or_else(|error| format!("Macro test failed safely: {error}"));
        let _ = std::fs::write("/tmp/mchose-receiver-macro-playback.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--test-receiver-light-visible") {
        let result = crate::services::test_receiver_light_visible()
            .unwrap_or_else(|error| format!("Receiver light-visible test failed safely: {error}"));
        let _ = std::fs::write("/tmp/mchose-receiver-light-test.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--test-receiver-rgb-visible") {
        let result = crate::services::test_receiver_rgb_visible()
            .unwrap_or_else(|error| format!("Receiver RGB-visible test failed safely: {error}"));
        let _ = std::fs::write("/tmp/mchose-receiver-rgb-test.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--test-receiver-key-sync") {
        let result = crate::services::test_receiver_key_sync()
            .unwrap_or_else(|error| format!("Receiver key-sync test failed safely: {error}"));
        let _ = std::fs::write("/tmp/mchose-receiver-key-sync.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--test-receiver-parity-ops") {
        let result = crate::services::test_receiver_parity_ops()
            .unwrap_or_else(|error| format!("Receiver parity test failed safely: {error}"));
        let _ = std::fs::write("/tmp/mchose-receiver-parity-ops.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--test-receiver-key-slot") {
        let result = crate::services::test_receiver_key_slot()
            .unwrap_or_else(|error| format!("Receiver key-slot test failed safely: {error}"));
        let _ = std::fs::write("/tmp/mchose-receiver-slot-test.txt", &result);
        println!("{result}");
        return;
    }
    if std::env::args().any(|arg| arg == "--probe-wired") {
        let result = KeyboardService::probe().unwrap_or_else(|error| error);
        let _ = std::fs::write("/tmp/mchose-control-probe-result.txt", &result);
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
