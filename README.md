# MCHOSE Control

<img src="assets/logo.png" width="96" alt="MCHOSE Control logo">

A native Rust desktop app built with GPUI. It enumerates external HID devices and includes a bundled, read-only wired protocol probe. The probe never writes device configuration.

## Run

```sh
cargo run
```

Build the macOS application bundle: `./scripts/bundle-macos.sh`

List external HID devices from the terminal:

```sh
cargo run -- --list-devices
```

## Platform targets

The source uses GPUI for native UI and HIDAPI for device discovery. Cargo target dependencies enable the macOS, Windows, and Linux HID backends. GPUI is enabled with its macOS, Windows, Wayland, and X11 support features. Build each platform on its native toolchain; the macOS target is verified locally; a CI workflow is configured to build all three on native runners.

```sh
cargo build --release
```

On macOS, GPUI needs Xcode's Metal tools. On Windows, install the MSVC build tools and Windows SDK. On Linux, install the native build packages for Wayland/X11 and a graphics driver.

## Current status

- HID discovery: detects the MCHOSE G75 Pro over USB-C wired (`258A:010C`, `FF00`), 2.4 GHz wireless dongle (`41E4:2001`, `FF02`), and Bluetooth LE (`3554:FA07`, `FF02`). **Bluetooth LE configuration/sync is temporarily disabled** because BLE settings reads drop packets, making syncs slow/unreliable and lagging keyboard input; the app keeps the Bluetooth device visible and shows a clear disabled notice. Connect over the 2.4 GHz receiver or USB-C to configure the keyboard.
- Lighting and performance: supports lighting mode, 1–9 brightness levels, speed, single/multi-color mode, effect color, 126 per-key RGB LEDs, polling rate, latency, Windows key lock, Mac/Windows mode (`perf[27]`), and sleep timeout (`minutes × 2` in `perf[24]`) over USB-C wired and the 2.4 GHz wireless dongle with full-block readback and rollback on failure.
- Key mapping: the UI exposes 82 physical keys (out of 96 G75 Pro layout slots) across Default, Fn, and Fn2 layers, plus a macOS quick preset (`Mac Cmd/Opt layout (Win mode)`) that sets `macSwitch = 0` and maps slot 11 to Option and slot 17 to Command. Layer 0 remaps execute physically over the 2.4 GHz dongle once `macSwitch = 0` (Windows/Custom mode); Mac mode (`macSwitch = 2`) ignores Layer 0 custom bindings. (Layer 0 remaps were also verified over Bluetooth LE before Bluetooth was disabled.)
- Receiver macros: the upload/assignment path is implemented and physically verified over the 2.4 GHz dongle (and was verified over Bluetooth LE before Bluetooth was disabled). Macros are written to page 0 (`0x03`, padded to 512 bytes) and read back via page-0 `0x43`, key records use `[0x03, ui_mode, 0x01, macro_index]`, and Layer 0 assignment switches `macSwitch` (`perf[27]`) to `0` because the firmware ignores Layer 0 custom bindings/macros while `macSwitch != 0`. Guarded reversible tests on the G75 Pro confirmed physical remap (A→B) and macro playback (probe macro typing `b`), with original tables restored and verified.
- Profiles: local snapshots in `MCHOSE Control/library.json` can be saved, duplicated, deleted, and applied back to the keyboard (performance, lighting colors, 3 key layers, and per-key RGB) with readback verification.
- Firmware upgrades and multi-device lighting sync remain outside scope (cross-checked against M HUB renderer module `G75_Pro`).

## Source layout

`main.rs` is the entry point. `app.rs` handles startup and CLI actions; `device/` owns HID discovery and transport; `protocol/` owns report bytes; `services/` coordinates safe operations and readback; and `ui/` contains GPUI state, shared components, theme, and separate feature pages. HID work started by the UI runs on GPUI's background executor.

## Device access on macOS

The app reports when macOS denies access to the vendor HID collection. To continue hardware reads, add **MCHOSE Control** under **System Settings → Privacy & Security → Input Monitoring**, then quit and reopen the app. This grants the app access to keyboard input, so only enable it if you want the hardware probe to continue.

The bundled read-only probe checks battery, performance, lighting colors, three key layers, and per-key RGB blocks using documented read commands. Launch it after building the app with `open -n -a "dist/MCHOSE Control.app" --args --probe-wired`. Results are written to `/tmp/mchose-control-probe-result.txt`. The attached keyboard returned stable replies for all seven reads. The probe does not modify device settings. The app bundle uses the local Apple Development signing identity when one is available so macOS can retain its permission across future builds; if access is denied, remove and re-add the current app in Input Monitoring.

An explicitly approved, guarded brightness write check is available as `--test-brightness`. It proceeds only when stable reads still show steady mode 1 and brightness value 2; it reads the full performance and lighting blocks, temporarily writes brightness 3, verifies the full readback, restores the original performance block, and verifies restoration. This check succeeded on the attached keyboard. The result is written to `/tmp/mchose-control-brightness-test.txt`. It writes no other setting.

An explicitly approved guarded per-LED RGB check is available as `--test-rgb`. It finds a currently black LED, changes only that LED to green, verifies the RGB block, restores the original RGB and performance blocks, and verifies restoration. The attached keyboard passed this check on LED 1; the run took 2.30 seconds. The result is written to `/tmp/mchose-control-rgb-test.txt`. After every action the UI re-reads all seven device blocks to refresh its live view. Writes remain throttled by at least 1.2 seconds, matching the community protocol source's warning that faster consecutive writes may be rejected or stall the configuration channel.

## Macros and profiles

The Macros page stores named key/delay sequences in the per-user `MCHOSE Control/library.json` file. It can upload macros and assign them to a selected layer/raw slot over the 2.4 GHz dongle (Bluetooth LE is temporarily disabled). The receiver must be awake (press a key to wake it after it sleeps). Guarded tests verified the complete path on this G75 Pro: uploading a probe macro, assigning it to physical A, observing physical A type `b`, then restoring and verifying the original macro, key-layer, and performance blocks. Layer 0 remaps and macros require `macSwitch = 0` (Windows/Custom mode); the app forces and verifies that mode when a Layer 0 key assignment or macro assignment is made. The Profiles page saves settings snapshots locally on the computer; applying or switching onboard profiles is not implemented.

The official web driver bundle exposes a separate M HUB Qhw command channel, including macro-index and profile-name reads. A read-only probe is available as `--probe-mhub`; the attached USB-C interface does not advertise output report `0x4D` and rejected the probe. The receiver uses a different frame protocol. Its macro query returns the 512-byte table, and the upload/assignment path is verified over the 2.4 GHz dongle (and was verified over Bluetooth LE before Bluetooth was disabled) as described above. Macros over the wired USB-C path remain experimental and are not claimed verified. No G75 Pro onboard profile command has been identified; saved profiles are local settings snapshots. See [`research/macro-profile-support.md`](research/macro-profile-support.md) for the evidence chronology and support boundary.

## Current support boundary

The official Windows installer is a Windows-only Electron package; key main-process code is V8 bytecode, while the current official web driver catalog contains G75 V2 but not G75 Pro. The official product page says G75 Pro supports MCHOSE HUB, and the official M HUB guide lists remapping, performance, lighting, macros, polling, and onboard profiles as supported feature categories. A community G75 Pro app documents communication with its `41E4:2001` 2.4 GHz receiver, not this wired `258A:010C` keyboard. The attached keyboard returned stable replies for seven documented K99 V2 wired reads, and the guarded steady-mode brightness write/readback/restore check succeeded. Additional lighting, performance, key-map, and per-LED RGB writes are implemented with readback and rollback attempts; wireless lighting, per-key RGB, Layer 0 remapping, and macros are physically verified over the 2.4 GHz dongle (and were verified over Bluetooth LE before Bluetooth was disabled), while wired key remap/macro behavior has not been physically verified. Onboard profile switching, firmware, and device-wide lighting sync still lack a verified G75 Pro command path.
