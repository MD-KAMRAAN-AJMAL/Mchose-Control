# MCHOSE Control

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

- USB HID discovery: working on this Mac. The attached device appears as `BY Tech · Gaming Keyboard`, `258A:010C`, with 7 distinct HID usage entries.
- G75 Pro identification: not conclusive from USB IDs alone; the ID is shared by multiple keyboard families.
- Lighting: steady-mode brightness read/adjust controls are implemented; write-back is verified on the attached test unit. The app also summarizes effect colors, key layers, per-key RGB, battery, and performance state. Other setting writes remain locked.
- Key mapping and per-key RGB: read-only state is available; remapping writes are not yet verified. Macros and profile operations remain locked.
- Supported MCHOSE model registry: not yet implemented. See [`research/assessment.md`](research/assessment.md) and [`research/web-model-inventory.json`](research/web-model-inventory.json).

## Source layout

`main.rs` is the entry point. `app.rs` handles startup and CLI actions; `device/` owns HID discovery and transport; `protocol/` owns report bytes; `services/` coordinates safe operations and readback; and `ui/` contains GPUI state, shared components, theme, and separate feature pages. HID work started by the UI runs on GPUI's background executor.

## Device access on macOS

The app reports when macOS denies access to the vendor HID collection. To continue hardware reads, add **MCHOSE Control** under **System Settings → Privacy & Security → Input Monitoring**, then quit and reopen the app. This grants the app access to keyboard input, so only enable it if you want the hardware probe to continue.

The bundled read-only probe checks battery, performance, lighting colors, three key layers, and per-key RGB blocks using documented read commands. Launch it after building the app with `open -n -a "dist/MCHOSE Control.app" --args --probe-wired`. Results are written to `/tmp/mchose-control-probe-result.txt`. The attached keyboard returned stable replies for all seven reads. The probe does not modify device settings. The app bundle uses the local Apple Development signing identity when one is available so macOS can retain its permission across future builds; if access is denied, remove and re-add the current app in Input Monitoring.

An explicitly approved, guarded brightness write check is available as `--test-brightness`. It proceeds only when stable reads still show steady mode 1 and brightness value 2; it reads the full performance and lighting blocks, temporarily writes brightness 3, verifies the full readback, restores the original performance block, and verifies restoration. This check succeeded on the attached keyboard. The result is written to `/tmp/mchose-control-brightness-test.txt`. It writes no other setting.

## Current support boundary

The official Windows installer is a Windows-only Electron package; key main-process code is V8 bytecode, while the current official web driver catalog contains G75 V2 but not G75 Pro. A community G75 Pro app documents communication with its `41E4:2001` 2.4 GHz receiver, not this wired `258A:010C` keyboard. The attached keyboard returned stable replies for seven documented K99 V2 wired reads, and the guarded steady-mode brightness write/readback/restore check succeeded. The app presents parsed read-only lighting, performance, battery, key-layer, and per-key RGB state, plus the verified steady-mode brightness operation. Other setting writes, key remapping, profiles, and macros remain unverified.
