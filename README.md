# MCHOSE Control

A native Rust desktop app built with GPUI. It currently enumerates external HID devices and shows their USB identity and HID usage entries. The app window performs discovery only. The optional `probe_wired` example sends read-only query reports and never writes configuration.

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
- Lighting, remapping, macros, polling/performance, profiles: UI modules are present but locked pending protocol verification.
- Supported MCHOSE model registry: not yet implemented. See [`research/assessment.md`](research/assessment.md) and [`research/web-model-inventory.json`](research/web-model-inventory.json).

## Device access on macOS

The app reports when macOS denies access to the vendor HID collection. To continue hardware reads, add **MCHOSE Control** under **System Settings → Privacy & Security → Input Monitoring**, then quit and reopen the app. This grants the app access to keyboard input, so only enable it if you want the hardware probe to continue.

The optional read-only probe is `cargo run --example probe_wired`. It sends documented battery and performance read queries only; it does not modify device settings.

## Why writes are disabled

The official Windows installer is a Windows-only Electron package; key main-process code is V8 bytecode, while the current official web driver catalog contains G75 V2 but not G75 Pro. A community G75 Pro app documents communication with its `41E4:2001` 2.4 GHz receiver, not this wired `258A:010C` keyboard. A community wired protocol exists for K99 V2 at the same USB ID, but it is not validated against this G75 Pro. The app does not send any setting writes until the model-specific behavior is confirmed.
