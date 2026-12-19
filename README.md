# MCHOSE Control

<img src="assets/logo.png" width="96" alt="MCHOSE Control logo">

A native Rust desktop app built with GPUI. It enumerates external HID devices, configures supported MCHOSE keyboards over USB-C wired and the 2.4 GHz receiver, and includes a bundled, read-only wired protocol probe. The probe never writes device configuration.

## Run

```sh
cargo run
```

Build the macOS application bundle: `./scripts/bundle-macos.sh`

List external HID devices from the terminal:

```sh
cargo run -- --list-devices
```

## Platform support and setup

The source uses GPUI for native UI and HIDAPI for device discovery, with target-specific backends for macOS (`macos-shared-device`), Windows (`windows-native`), and Linux (`linux-static-hidraw`). Window shortcuts, config storage (`Application Support` / `%APPDATA%` / `$XDG_CONFIG_HOME`), diagnostic temp paths (`std::env::temp_dir()`), and bundled logo resolution are platform-aware.

**Verification boundary:** macOS is built and live-tested on physical G75 Pro hardware here. Windows and Linux are configured in `.github/workflows/build.yml` (`cargo test --locked` and `cargo build --release --locked` on native runners), but have not yet been exercised on physical Windows/Linux machines in this repository.

```sh
cargo build --release
```

### macOS

Requires Xcode's Metal tools. Build the signed app bundle with `./scripts/bundle-macos.sh`. Grant **Input Monitoring** under **System Settings → Privacy & Security → Input Monitoring** for vendor HID access.

### Linux

Install the Wayland/X11, font, and udev build dependencies (see `.github/workflows/build.yml` for the exact Ubuntu 24.04 package list). For non-root access to `/dev/hidraw*`, install the included udev rules and replug the keyboard/receiver:

```sh
sudo cp packaging/linux/99-mchose-control.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

### Windows

Install the MSVC build tools and Windows SDK, then run `cargo build --release`. Vendor HID collections (`FF00`/`FF02`) are accessible normally; note that Windows restricts exclusive access to standard boot-keyboard input collections (`0001:0006`), so the optional CLI key-capture diagnostics cannot read physical keypresses there.

## Current status

- Supported models: the registry covers **18 MCHOSE keyboards** sharing this BY/wired feature-report protocol family: G75 Pro, G75 V2, G87, G87 V2, G98, G98 Pro, G98 V2, GX87, GX87 V2, K87, K99, K99 V2, KX75, UT98, X75, X75 V2, Z75, and Z75S. **Only G75 Pro has been exercised on live hardware in this repository.** The other 17 entries are schema-derived from vendored reference data and are labeled unverified in the app. See [`research/multi-model-support.md`](research/multi-model-support.md).
- Model detection: the active model is resolved from the wireless signature read (command `0x05`, 6-byte prefix) while using the 2.4 GHz dongle, or from the wired HID product string when it names a registered model (for example `MCHOSE K99 V2`). Unmatched, unavailable, or generic product strings (including the G75 Pro's generic `Gaming Keyboard` string) fall back to the G75 Pro profile with `detected = false`. Per-model report ID (`0x06`, or `0x09` for the G87 V2/G98 Pro/G98 V2/UT98/Z75/Z75S group), lighting table length (490 vs 483 bytes), custom lighting mode (21 vs 19), key-record counts, key-layer wire lengths, performance offsets, and layouts come from the generated registry.
- HID discovery: detects supported keyboards over USB-C wired (`258A:010C`, `FF00`), 2.4 GHz wireless dongle (`41E4:2001`, `FF02`), and Bluetooth LE (`3554:FA07`, `FF02`). **Bluetooth LE configuration/sync is temporarily disabled** because BLE settings reads drop packets, making syncs slow/unreliable and lagging keyboard input; the app keeps the Bluetooth device visible and shows a clear disabled notice. Connect over the 2.4 GHz receiver or USB-C to configure the keyboard.
- Lighting and performance: supports lighting mode, brightness (`1–9` levels on G75 Pro; `0–100%` presets on unverified schema-derived models), speed, single/multi-color mode, effect color, 126 per-key RGB LEDs, polling rate where the model exposes it, latency (including Z75 low-latency mode 1), Windows key lock, Mac/Windows mode (`macSwitch`), and sleep timeout (Never through 30 minutes) over USB-C wired and the 2.4 GHz wireless dongle with full-block readback and rollback on failure. Offsets, effect/color slots, and selector availability are model-aware; physically verified only on G75 Pro so far.
- Key mapping: the UI renders the active model's generated layout across Default, Fn, and Fn2 layers, plus layer-restore controls using the model's generated defaults (Layer 2 is explicitly cleared), and a macOS quick preset (`Mac Cmd/Opt layout (Win mode)`) that sets `macSwitch = 0` and maps slot 11 to Option and slot 17 to Command on G75 Pro. Layer 0 remaps execute physically over the 2.4 GHz dongle once `macSwitch = 0` (Windows/Custom mode); Mac mode ignores Layer 0 custom bindings. (Layer 0 remaps were also verified over Bluetooth LE before Bluetooth was disabled.)
- Receiver macros: the upload/assignment path uses the active model's performance offsets and key-layer lengths and is physically verified over the 2.4 GHz dongle for G75 Pro (and was verified over Bluetooth LE before Bluetooth was disabled); other models are schema-derived and unverified. Macros are written to page 0 (`0x03`, padded to 512 bytes) and read back via page-0 `0x43`, key records use `[0x03, ui_mode, 0x01, macro_index]`, and Layer 0 assignment switches `macSwitch` to `0` because G75 Pro firmware ignores Layer 0 custom bindings/macros while `macSwitch != 0`. Guarded reversible tests on G75 Pro confirmed physical remap (A→B) and macro playback (probe macro typing `b`), with original tables restored and verified.
- Profiles: local snapshots in `MCHOSE Control/library.json` can be saved, duplicated, deleted, and applied back to the keyboard (performance, lighting colors, 3 key layers, and per-key RGB) with readback verification and per-block rollback. New profiles record the active model id and are rejected if they do not match the active keyboard; legacy profiles without an id are checked by block sizes. Block sizes follow the active model; profiles are local computer snapshots, not onboard device profiles.
- Firmware upgrades and multi-device lighting sync remain outside scope (cross-checked against M HUB renderer module `G75_Pro`).

## Source layout

`main.rs` is the entry point. `app.rs` handles startup and CLI actions; `device/` owns HID discovery and transport; `protocol/` owns report bytes; `services/` coordinates safe operations and readback; `model.rs` owns the active-model registry and resolution while generated `model_data.rs` holds per-model schema data; and `ui/` contains GPUI state, shared components, theme, and separate feature pages. HID work started by the UI runs on GPUI's background executor.

Model data is generated and must not be hand-edited. After changing `assets/models.json` or `assets/wireless_signatures.json`, run:

```sh
python3 scripts/generate_models.py
```

The generator also reads the legacy `G75_PRO_KEYS` block in `src/ui/keyboard_layout.rs` for hand-tuned G75 Pro labels/modifiers; keep that block intact.

## Device access on macOS

The app reports when macOS denies access to the vendor HID collection. To continue hardware reads, add **MCHOSE Control** under **System Settings → Privacy & Security → Input Monitoring**, then quit and reopen the app. This grants the app access to keyboard input, so only enable it if you want the hardware probe to continue.

The bundled read-only probe checks battery, performance, lighting colors, three key layers, and per-key RGB blocks using documented read commands. Launch it after building the app with `open -n -a "dist/MCHOSE Control.app" --args --probe-wired`. Results are written to `/tmp/mchose-control-probe-result.txt`. The attached keyboard returned stable replies for all seven reads. The probe does not modify device settings. The app bundle uses the local Apple Development signing identity when one is available so macOS can retain its permission across future builds; if access is denied, remove and re-add the current app in Input Monitoring.

An explicitly approved, guarded brightness write check is available as `--test-brightness`. It proceeds only when stable reads still show steady mode 1 and brightness value 2; it reads the full performance and lighting blocks, temporarily writes brightness 3, verifies the full readback, restores the original performance block, and verifies restoration. This check succeeded on the attached keyboard. The result is written to `/tmp/mchose-control-brightness-test.txt`. It writes no other setting.

An explicitly approved guarded per-LED RGB check is available as `--test-rgb`. It finds a currently black LED, changes only that LED to green, verifies the RGB block, restores the original RGB and performance blocks, and verifies restoration. The attached keyboard passed this check on LED 1; the run took 2.30 seconds. The result is written to `/tmp/mchose-control-rgb-test.txt`. After every action the UI re-reads all seven device blocks to refresh its live view. Writes remain throttled by at least 1.2 seconds, matching the community protocol source's warning that faster consecutive writes may be rejected or stall the configuration channel.

## Macros and profiles

The Macros page stores named key/delay sequences in the per-user `MCHOSE Control/library.json` file. It can upload macros and assign them to a selected layer/raw slot over the 2.4 GHz dongle (Bluetooth LE is temporarily disabled). The receiver must be awake (press a key to wake it after it sleeps). Guarded tests verified the complete path on G75 Pro: uploading a probe macro, assigning it to physical A, observing physical A type `b`, then restoring and verifying the original macro, key-layer, and performance blocks. Layer 0 remaps and macros require `macSwitch = 0` (Windows/Custom mode); the app forces and verifies that mode when a Layer 0 key assignment or macro assignment is made and restores the original key layer if the mode switch fails. The Profiles page saves settings snapshots locally on the computer; applying or switching onboard profiles is not implemented.

The official web driver bundle exposes a separate M HUB Qhw command channel, including macro-index and profile-name reads. A read-only probe is available as `--probe-mhub`; the attached USB-C interface does not advertise output report `0x4D` and rejected the probe. The receiver uses a different frame protocol. Its macro query returns the 512-byte table, and the upload/assignment path is verified over the 2.4 GHz dongle on G75 Pro (and was verified over Bluetooth LE before Bluetooth was disabled) as described above. Macros over the wired USB-C path remain experimental and are not claimed verified: the wired path requires a stable read of the existing macro table through the M HUB `0x82` header before writing (refusing to write if that read is unavailable), merges drafts, verifies readback through the same read, and rolls back and verifies macro/key/performance blocks on failure. No G75 Pro onboard profile command has been identified; saved profiles are local settings snapshots. See [`research/macro-profile-support.md`](research/macro-profile-support.md) for the evidence chronology and support boundary.

## Current support boundary

The official Windows installer is a Windows-only Electron package; key main-process code is V8 bytecode, while the current official web driver catalog contains G75 V2 but not G75 Pro. The official product page says G75 Pro supports MCHOSE HUB, and the official M HUB guide lists remapping, performance, lighting, macros, polling, and onboard profiles as supported feature categories. A community G75 Pro app documents communication with its `41E4:2001` 2.4 GHz receiver, not this wired `258A:010C` keyboard. The attached G75 Pro keyboard returned stable replies for seven documented K99 V2 wired reads, and the guarded steady-mode brightness write/readback/restore check succeeded. Additional lighting, performance, key-map, and per-LED RGB writes are implemented with readback and rollback attempts; on G75 Pro, wireless lighting, per-key RGB, Layer 0 remapping, and macros are physically verified over the 2.4 GHz dongle (and were verified over Bluetooth LE before Bluetooth was disabled), while wired key remap/macro behavior has not been physically verified and wired macro writes fail closed unless the existing table can be read back through `0x82`. All non-G75 Pro entries in the 18-model registry are schema-derived and unverified; their code paths use the same guarded transactions but need physical testing per model. Onboard profile switching, firmware, and device-wide lighting sync still lack a verified G75 Pro command path.
