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
- Lighting and performance: setting controls use full-block writes with readback and attempted rollback. Only the steady brightness write path has been verified on the attached test unit; the other controls are based on the documented K99 V2 wired layout and remain unverified on this model.
- Key mapping: the editor exposes 113 protocol-order slots and a small set of assignments. Key-map writes use full-block readback and attempted rollback, but are not verified on this model.
- Custom per-LED RGB: an editor exposes 126 LED slots and writes one selected LED through the K99 V2 wired layout. It preserves and verifies the performance and RGB blocks and attempts restoration on readback failure; this write path is not tested on this model.
- Receiver macros: named key/delay sequences can be uploaded, and macro/key-layer tables read back successfully. A reversible A→B playback test failed: the user pressed A and it typed A. Macro execution is not working yet; original macro and key tables were restored and verified.
- Key observation: receiver capture established key-to-slot pairs without recording typed text. A through Z map, in order, to raw slots 9, 34, 22, 21, 20, 27, 33, 39, 50, 45, 51, 57, 46, 40, 56, 62, 8, 26, 15, 32, 44, 28, 14, 16, 38, and 10; Space maps to slot 35. Live remap behavior remains unverified.
- The number row maps `1` through `0` to raw slots 7, 13, 19, 25, 31, 37, 43, 49, 55, and 61; `-` and `=` map to 67 and 73.
- Punctuation and editing observations: `[`, `]`, `\\`, `;`, `'`, `` ` ``, `,`, `.`, `/`, and Delete map to slots 68, 74, 80, 63, 69, 1, 52, 58, 64, and 90, respectively.
- Esc, Tab, Caps Lock, and Backspace map to slots 0, 2, 3, and 79, respectively.
- In Mac mode, Fn+F1–F12 produced the standard HID usages; their slots are 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, and 72. Direct F-row presses emit multimedia functions in this mode.
- Navigation keys map to Insert 78, Home 91, Page Up 92, Page Down 93, End 94, Left Arrow 83, Down Arrow 89, Up Arrow 88, and Right Arrow 95.
- Modifier observations map Left Shift, Left Ctrl, Left Win/Command, Left Alt/Option, Right Ctrl, and Right Shift to slots 4, 5, 11, 17, 59, and 82.
- In Mac mode, Fn+U, Fn+I, and Fn+0 emitted Print Screen (`0x46`), Scroll Lock (`0x47`), and Pause (`0x48`). These are built-in Fn shortcuts and have no matching standalone usage in the default key table.
- Profiles can save a local snapshot of the settings and raw blocks read from the keyboard. Applying or switching onboard profiles is not implemented yet.
- Firmware updates and device-wide lighting sync remain unavailable until the official G75 Pro command map and transport are confirmed. Generic commands recovered from M HUB are not sufficient evidence that this keyboard supports the same feature set over wired USB.
- Supported MCHOSE model registry: not yet implemented. See [`research/assessment.md`](research/assessment.md) and [`research/web-model-inventory.json`](research/web-model-inventory.json).

## Source layout

`main.rs` is the entry point. `app.rs` handles startup and CLI actions; `device/` owns HID discovery and transport; `protocol/` owns report bytes; `services/` coordinates safe operations and readback; and `ui/` contains GPUI state, shared components, theme, and separate feature pages. HID work started by the UI runs on GPUI's background executor.

## Device access on macOS

The app reports when macOS denies access to the vendor HID collection. To continue hardware reads, add **MCHOSE Control** under **System Settings → Privacy & Security → Input Monitoring**, then quit and reopen the app. This grants the app access to keyboard input, so only enable it if you want the hardware probe to continue.

The bundled read-only probe checks battery, performance, lighting colors, three key layers, and per-key RGB blocks using documented read commands. Launch it after building the app with `open -n -a "dist/MCHOSE Control.app" --args --probe-wired`. Results are written to `/tmp/mchose-control-probe-result.txt`. The attached keyboard returned stable replies for all seven reads. The probe does not modify device settings. The app bundle uses the local Apple Development signing identity when one is available so macOS can retain its permission across future builds; if access is denied, remove and re-add the current app in Input Monitoring.

An explicitly approved, guarded brightness write check is available as `--test-brightness`. It proceeds only when stable reads still show steady mode 1 and brightness value 2; it reads the full performance and lighting blocks, temporarily writes brightness 3, verifies the full readback, restores the original performance block, and verifies restoration. This check succeeded on the attached keyboard. The result is written to `/tmp/mchose-control-brightness-test.txt`. It writes no other setting.

An explicitly approved guarded per-LED RGB check is available as `--test-rgb`. It finds a currently black LED, changes only that LED to green, verifies the RGB block, restores the original RGB and performance blocks, and verifies restoration. The attached keyboard passed this check on LED 1; the run took 2.30 seconds. The result is written to `/tmp/mchose-control-rgb-test.txt`. The UI reports completion after the changed block's readback rather than rereading all seven device blocks. Writes remain throttled by at least 1.2 seconds, matching the community protocol source's warning that faster consecutive writes may be rejected or stall the configuration channel.

## Macros and profiles

The Macros page stores named key/delay sequences in the per-user `MCHOSE Control/library.json` file. It can attempt a receiver upload and selected layer/raw-slot assignment, but G75 Pro write support is not confirmed. Earlier macro readbacks were unreliable: the query omitted M HUB's `10 03 02` selector and the parser rejected valid packets whose `YY` high nibble carried metadata. With the corrected query/parser, the receiver returned all 37 macro-table packets; a guarded upload received packet ACKs but the table stayed empty, so the app restored and verified the original macro/key data before assigning a key or asking for a playback press. The receiver must be awake in 2.4 GHz mode. The Profiles page saves settings snapshots locally; applying or switching onboard profiles is not implemented.

The official web driver bundle exposes a separate M HUB Qhw command channel, including macro-index and profile-name reads. A read-only probe is available as `--probe-mhub`; the attached USB-C interface does not advertise output report `0x4D` and rejected the probe. The receiver uses a different frame protocol. Its corrected macro query returns the 512-byte table, but the current app's upload is acknowledged without changing the table. A separate reversible A→B key-layer test read back the changed raw slot, yet the physical key still emitted A; the original layer was restored and verified. This points to an unresolved receiver apply/active-layer behavior, beyond the key-order mapping. No G75 Pro onboard profile command has been identified; saved profiles are local settings snapshots. See [`research/macro-profile-support.md`](research/macro-profile-support.md) for the evidence and support boundary.

## Current support boundary

The official Windows installer is a Windows-only Electron package; key main-process code is V8 bytecode, while the current official web driver catalog contains G75 V2 but not G75 Pro. The official product page says G75 Pro supports MCHOSE HUB, and the official M HUB guide lists remapping, performance, lighting, macros, polling, and onboard profiles as supported feature categories. A community G75 Pro app documents communication with its `41E4:2001` 2.4 GHz receiver, not this wired `258A:010C` keyboard. The attached keyboard returned stable replies for seven documented K99 V2 wired reads, and the guarded steady-mode brightness write/readback/restore check succeeded. Additional lighting, performance, key-map, and per-LED RGB writes are implemented from the K99 V2 layout with readback and rollback attempts, but have not been tested on this keyboard. Receiver macro data reads back, but the physical A→B test failed with A still typing A. Onboard profile switching, firmware, and device-wide lighting sync still lack a verified G75 Pro command path.
