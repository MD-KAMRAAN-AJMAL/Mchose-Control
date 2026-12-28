# MCHOSE Control — Project Handbook for AI Agents

> Last updated: 2026-12-28
>
> This file is the A-to-Z handoff for anyone (human or AI) continuing work on this
> repository. Read it before changing protocol code, hardware-test code, or the UI.
> Keep it updated when a hardware fact, support boundary, or work-in-progress finding
> changes.

## 1. What this project is

`mchose-control` is a native Rust + GPUI desktop application for configuring
**MCHOSE keyboards that share the BY/wired feature-report protocol family**
(2.4 GHz dongle, wired feature reports `0x06`/`0x09`, and disabled BLE), on macOS.
Source is structured to compile on macOS, Windows, and Linux. macOS is verified
locally on physical G75 Pro hardware; Windows ARM64 was validated in a Windows 11
ARM64 VM with a passed-through physical G75 Pro 2.4 GHz dongle (2026-12-25).
Linux runtime and physical Windows machines/x86_64 runtime remain unverified here.

The registry covers **18 models**: `G75_Pro`, `G75_V2`, `G87`, `G87_V2`, `G98`,
`G98_Pro`, `G98_V2`, `GX87`, `GX87_V2`, `K87`, `K99`, `K99_V2`, `KX75`, `UT98`,
`X75`, `X75_V2`, `Z75`, `Z75S`.

**Verification boundary:** only **G75 Pro** has been exercised on live hardware
in this repository. The other 17 entries are schema-derived from vendored
reference data (`assets/models.json`, `assets/wireless_signatures.json`) and
carry `verified: false`. They are not live-tested; the UI labels them
unverified, and nobody should claim hardware support for them without physical
testing.

Transports supported:

| Transport | USB / BLE identity | Notes |
| --- | --- | --- |
| USB-C wired | `258A:010C`, vendor usage page `FF00` | Shared USB ID. The active model is matched from the wired HID product string when it names a registered model (`apply_product_string`); otherwise the app falls back to G75 Pro with `detected = false` (the G75 Pro's product string is generic). Feature report is `0x06`, or `0x09` for group-B models (`G87_V2`, `G98_Pro`, `G98_V2`, `UT98`, `Z75`, `Z75S`). All service calls dispatch here whenever `has_wired_device()` is true. |
| 2.4 GHz dongle | `41E4:2001`, vendor usage page `FF02`, usage `0002` | Product strings in the wild: `Compx / MCHOSE 2.4G Wireless / 41E4:2001`. Active model is resolved from the wireless model-signature read (command `0x05`, 6-byte prefix) when the receiver wakes; an unmatched or unavailable signature falls back to G75 Pro with `detected = false`. |
| Bluetooth LE | `3554:FA07`, vendor usage page `FF02`, usage `0002` | Product string observed/documented as `MCHOSE G75 5.0`. **Configuration/sync temporarily disabled (2026-12-18)**: BLE vendor reads drop most packets, so the app shows a disabled notice and refuses Bluetooth operations; use 2.4 GHz or USB-C. Detection/list still works. |

Core features implemented for the supported family: device discovery and
active-model resolution, snapshot/readout, performance settings, lighting
effects/brightness/speed/colors, per-key RGB, three key layers and remapping,
local macros and receiver macro upload/assignment, local profile snapshots,
guarded diagnostic CLI tests, wired G75 Pro Music Sync over the `0x08` real-time
overlay, and a native macOS app bundle. **Multi-model
caveat:** all operations resolve the active model's generated layout, block
lengths and performance offsets and use the same guarded transactional write
paths, but only G75 Pro has live evidence.

### Current status: Bluetooth disabled; multi-model registry added; only G75 Pro live-verified

**Multi-model registry (2026-12-19, schema-derived, unverified for non-G75 Pro):**
`src/model.rs` plus generated `src/model_data.rs` resolve one of 18 models from a
2.4 GHz signature (`apply_wireless_signature`) or wired product string
(`apply_product_string`). G75 Pro is the default fallback and
`active_is_detected()` is false whenever a fallback/unknown identity was used.
Wired and wireless services use per-model report ID, block lengths, key-record
counts, performance offsets, lighting tables and `macSwitch` value. Group-B
models use wired report `0x09`, 483-byte lighting colors, custom lighting mode
`19` and no polling-rate selector; Z75's service path accepts latency mode `1`
(`supports_latency_one`; Z75S carries `perf_mode` metadata but does not enable
mode `1`, and the Performance page currently renders only Speed/Standard
buttons). Non-G75 Pro models show an unverified notice in the UI. **None of the
other 17 models has been physically tested here.**

**Bluetooth disabled 2026-12-18:** live BLE diagnostics showed the G75 Pro drops most
notifications in multi-packet vendor read replies (typically ~3–6 of 10–37 packets per
request, with no protocol selector for missing sequences). Rebuilding replies by
repeating requests either failed large blocks under throttled retries (20 s windows,
e.g. 29–31/35 lighting packets) or required rapid request flooding that took ~28 s for a
full state read and lagged keyboard input. `open_receiver()` /
`open_receiver_keyboard_inputs()` now return `BLUETOOTH_DISABLED_MESSAGE` whenever a
Bluetooth G75 Pro is present (or `MCHOSE_TRANSPORT` forces Bluetooth), never opening the
BLE vendor interface. The UI shows “Bluetooth disabled” and a notice explaining low
reliability and to use the 2.4 GHz receiver or USB-C. Do not re-enable BLE without a
reliable, low-interference read strategy verified live. The historical Bluetooth
verification results below were real before this disable decision.

**Wired G75 Pro `0x06` LED blanking (live 2026-12-28 — still true):** every `0x06`
per-key RGB config write blanks the LEDs for roughly 0.2–0.3 s. Cadence tests recorded
with the user's phone showed:
- 33 ms (30 fps) and 200 ms write intervals: the keyboard stayed dark for the whole
  streaming window and only displayed the final frame once writes stopped.
- 700 ms and 1300 ms intervals: each write blanked the keyboard ~0.2 s, then the new
  color appeared until the next write.
- Single guarded writes and built-in lighting effects render visibly once settled.
- Readback of streamed frames still matched, so the firmware accepts the writes while
  suspending LED output during config writes (consistent with persist/commit work).

Do **not** stream live lighting over `0x06`. A first Music Sync implementation was
removed for this reason in commit `98ab555`.

**Music Sync restored over the `0x08` real-time music overlay (live-verified
2026-12-28):** the same firmware exposes a separate `0x08` feature-report command that
renders per-key frames without the `0x06` blanking/persistence behavior. On the physical
wired G75 Pro:
- `--probe-wired-perf` confirmed the live performance block uses our model offsets:
  `block[9] = 0x01` (lightType) and `block[10] = 0x15` (21 = Custom mode), while
  `block[32]/block[33]` were both `0x00`. (The third-party `oglenyaboss/mchose-g75`
  scripts select `lightMode=11` via their `cfg[38]/cfg[39]`; on this board that maps to
  `block[32]/block[33]`, which did not match the live block. Our implementation uses
  `model.perf_light_type`/`model.perf_light_mode` = 9/10.)
- `--test-wired-music-channel` backed up the 128-byte performance block, set
  `block[9]=0` / `block[10]=11` (verified readback), streamed 366 `0x08` frames at 25 fps
  for 16 s (~8 s red/blue 2 Hz strobe, then ~8 s single-LED white dot), and restored and
  verified the original performance block byte-for-byte. 25 fps send pacing had max
  20 ms lag. The user physically confirmed **red/blue pulsing followed by white keys**
  and normal lighting returned afterward — the `0x08` channel is visibly live and
  non-blanking. The moving single-LED white dot lit two physical keys, so the
  126-LED index ↔ physical key mapping is still not 1:1/spatially verified.
- Frame format: feature report ID `0x06`, 520-byte report, payload `[0x08, 0x00, 0x00,
  0x01, 0x00, 0x7A, 0x01]` + 126 **interleaved** RGB triples + zero padding to 519
  bytes. Performance block must select `lightType=0` / `lightMode=11` (indices 9/10 on
  G75 Pro) and is verified before streaming. The `0x06` per-key RGB table is not modified
  by `0x08`; Music Sync backs up/restores only the performance block (original lighting
  mode) and verifies readback. Before changing the block it persists the pre-session
  backup to `music-sync-backup.json` in the app config directory, so a crashed or
  force-quit session can still restore the original lighting on the next start. Stopping
  always writes and verifies the original block even if it already matched on entry.
  Transient IOKit/USB failures such as `0xE00002ED` (`kIOReturnNotResponding`) during
  `0x08` frames or performance writes trigger one bounded reopen-and-retry; repeated
  failure aborts the session and reports restore status explicitly.
  App quit is non-blocking: the quit action cancels Music Sync, shows a restoring
  status, ignores repeated quit presses while restore is in flight, and terminates as
  soon as the worker reports the result, so the main thread does not freeze while the
  keyboard restores and stray Cmd+Q repeats cannot reach the next active app.
- Audio path: `capture-system-or-process-audio` captures the OS default output loopback
  as mono `F32` 48 kHz; `services/audio.rs` runs a 2048-point Hann FFT with 16 log bands,
  adaptive normalization, beat detection, and Equalizer/Pulse/Wave renderers; frames are
  paced at ~25 fps (measured ~22 fps under load in the CLI diagnostic). macOS requires
  **System Audio Recording** permission and the `NSAudioCaptureUsageDescription` Info.plist
  key added by `scripts/bundle-macos.sh`.
- Renderer (2026-12-29, unit-tested; user recording confirmed visible bars, refined
  dynamics pending live visual check): the default `Equalizer` style maps the 16
  log-spaced bands left-to-right onto the G75 Pro `keyList`'s 16 logical columns
  (`slot = column * 6 + row`) and fills each column bottom-up on the shared 6-row height
  grid. Lit keys use a row-based gradient with extra tip warming; the Equalizer palette
  is selectable from five options in the Music Sync card: `Inferno` (default, deep red at
  the bottom through orange/coral to warm white at the top), `Ocean` (navy → cyan →
  icy white), `Aurora` (green → mint → pale white), `Sunset` (violet → magenta → orange →
  warm white), and `Rainbow` (frequency-mapped hue across columns, fading toward pale
  tips). Missing physical keys (space/arrow gaps) stay dark instead of compressing a
  column's bar. Each band has its
  own slowly decaying tilted-dB peak reference (per-band AGC) so bars bounce independently
  instead of bass columns sitting saturated, with a 30 dB relative gate, mild neighbor
  smoothing into a hill shape, and a contrast curve; sensitivity multiplies bar height
  (Low < Medium < High), and bars decay to dark on silence. `Pulse` and `Wave` remain
  selectable. The G75 key↔`0x08` slot mapping is derived from `G75_PRO_KEYS` / `keyList` /
  third-party `VKEY2LED`; exact per-column hardware appearance still needs a live visual
  check (see §10).
- `--test-wired-music-sync 8` live-verified system-audio capture (peak level 100% with
  system sounds playing), 179 frames streamed, and performance-block restore verified.
- Scope guard: Music Sync is enabled only for the wired **G75 Pro** profile (the only
  model with live `0x08` evidence). Non-G75 active models are refused before any lighting
  write. No Linux/Windows audio-capture runtime test has been run here.

The wired G75 Pro HID descriptor exposes only feature report `0x05` (5 bytes) and
`0x06` (519 bytes) on the `FF00` interface — no output report or dedicated live LED
channel. The official web bundle's music code (`setMusicKeyColors`, commands
221/223/220) targets Qhw devices, and the wired G75 Pro does not expose the `0x4D`
Qhw channel. Music Sync uses the verified `0x08` feature-report overlay instead.

**Resolved 2026-12-18 (earlier, before Bluetooth was disabled):** guarded reversible hardware tests on the physical G75 Pro
confirmed that Layer 0 remaps and macro assignment/playback work over **both the 2.4 GHz
dongle and Bluetooth LE** once performance byte `macSwitch` (`perf[27]`) is `0`
(Windows/Custom mode). While `macSwitch` is non-zero (for example `2` = Mac mode), the
firmware ignores Layer 0 custom bindings and macros. Verified over Bluetooth: remap
A→B (HID usage `0x05` captured), macro playback (probe macro typed `b` in a fresh text
field), lighting-effect change, per-key RGB change, and all reads. Verified over the
2.4 GHz dongle: remap A→B (HID usage `0x05` captured) and macro playback (probe macro
typed `b`). Every write test restored and verified the original blocks. See §8.

**Remaining focus:** keep wired-macro/remap and multi-model verification boundaries
accurate; verify non-G75 models physically before claiming support for them; Bluetooth
mode remains disabled unless its read reliability is solved — see §8/§10.

## 2. User expectations and working rules

- **UI:** Keep the trimmed, modern “Soft Studio” UI clean. Read
  [`DESIGN_GUIDE.md`](DESIGN_GUIDE.md) before UI edits. Avoid clutter, text truncation,
  overlap, oversized buttons, chip soup, and unnecessary visual churn. Use the existing
  shared GPUI components/styles.
- **Logo:** Keep the existing logo as both the macOS app icon and the sidebar brand mark.
  Do not remove or redesign it unless asked.
- **Formatting:** Preserve the existing Rust style (`cargo fmt`/standard formatting).
- **Hardware testing:** The user is present and can press physical keys and move the
  keyboard between 2.4 GHz dongle and Bluetooth. Ask for a specific physical action only
  when needed (for example, “press physical A once” or “switch the keyboard to
  Bluetooth now”). Don’t leave them waiting without a clear marker/instruction.
- **Safety:** Writes to the keyboard must be transactional where practical: read and
  retain original blocks, write, read back, verify, and restore/verify originals on any
  failure. Never send guessed/unknown protocol commands to hardware.
- **Release check after code changes:** `cargo clippy`, `cargo test`, rebuild/sign
  `dist/MCHOSE Control.app`, verify the signature, and commit the result. Do not commit
  temporary hardware-test logs from `/tmp`.
- **Windows release packaging:** CI builds native x86_64 (`windows-latest`) and ARM64
  (`windows-11-arm`) binaries with static MSVC CRT; release builds use the GUI
  subsystem (no console) and attach to a parent console only for CLI flags. SmartScreen
  warnings for unsigned/new downloads can only be eliminated by configuring an
  Authenticode signing certificate (`WINDOWS_PFX_CERTIFICATE` / `WINDOWS_PFX_PASSWORD`).
- **Windows HID output reports:** always send through
  `device::send_hid_output_report` (`HidDevice::write`), not
  `HidDevice::send_output_report`. On Windows native hidapi, `send_output_report`
  sizes its buffer from `FeatureReportByteLength`, which is `0` on the MCHOSE
  2.4 GHz receiver (`FF02:0002`, input=20/output=20/feature=0), causing `os error
  1784`. `write()` uses `OutputReportByteLength` and was live-verified in the VM.
- **Windows receiver/UI validation (2026-12-25, Windows 11 ARM64 VM, physical G75 Pro
  dongle passed through):** native ARM64 release binary with static CRT/GUI subsystem;
  Inno Setup 6.7.4 ARM64 installer installed, hash-matched, ran `--list-devices`,
  and uninstalled cleanly; `--probe-receiver-link` resolved `G75 Pro
  (hardware-verified)` and read battery `[64, 01]` plus 128-byte performance 10/10
  packets; GUI launched without a console window and synced the receiver. The
  Device overview now selects the active device with service precedence (`wired →
  Bluetooth-disabled → 2.4 GHz receiver → first unmatched HID`) so VMware virtual HID
  devices cannot shadow the MCHOSE receiver; `select_active_device` is unit-tested.
  Still unverified on Windows: visual recheck of that overview fix, x86_64 runtime,
  physical (non-VM) Windows, wired/Bluetooth paths, and hardware write tests beyond
  reads. SmartScreen/Edge download warnings require a trusted Authenticode signing
  certificate; unsigned builds cannot guarantee their absence.
- **Docs must not overclaim.** Several existing docs/comments contain contradictory
  claims about macro playback, `macSwitch`, and model support; see §8 and §10. Trust
  repeated live hardware evidence over comments. Only G75 Pro is live-verified; all
  other registered models are schema-derived and must be labeled unverified.
- **Generated model data:** never hand-edit `src/model_data.rs`. Change schema data or
  `scripts/generate_models.py`, then re-run the generator. Keep `G75_PRO_KEYS` intact
  in `src/ui/keyboard_layout.rs` (the generator parses its labels/modifier flags).

## 3. Commands, build, and CLI diagnostics

### Build and test

```sh
cargo test
cargo clippy
cargo run                       # launch app
./scripts/bundle-macos.sh       # cargo build --release, populate dist/MCHOSE Control.app, codesign
codesign --verify --deep --strict "dist/MCHOSE Control.app"
python3 scripts/generate_models.py   # regenerate src/model_data.rs after model/schema edits
```

Unit tests cover the model registry (18 models, layouts/ranges), G75 Pro verified
profile invariants, group-B profile invariants, wireless-signature and product-string
matching, key-layer write payloads (`space15` + `5a a5`), and protocol framing
(receiver requests/parsing/write `YY` rules, standard keyboard report shapes and
macro delay handling). Test counts drift; run `cargo test` rather than trusting a
number here.

`scripts/bundle-macos.sh`:

- Builds `target/release/mchose-control`.
- Copies the binary, `assets/AppIcon.icns`, and `assets/logo.png` into
  `dist/MCHOSE Control.app/Contents/{MacOS,Resources}`.
- Writes `Info.plist` (`dev.local.mchose-control`, version `1.0.0`).
- Signs with the first available local `Apple Development` identity, else ad-hoc. A
  stable signing identity is important so macOS preserves Input Monitoring permission.

On macOS, HID vendor access requires **System Settings → Privacy & Security → Input
Monitoring** permission for MCHOSE Control. If access is denied, remove/re-add the app
for that permission. Music Sync's system-output audio capture additionally requires
**System Audio Recording** permission; `scripts/bundle-macos.sh` writes the
`NSAudioCaptureUsageDescription` Info.plist key so macOS can prompt for it.

### CLI flags (`src/app.rs`)

Each flag runs a headless diagnostic and writes a result file under `/tmp`.

| Flag | Purpose | Output |
| --- | --- | --- |
| `--list-devices` | Enumerate external HID devices and matched transport status | stdout |
| `--probe-wired` | Read-only wired probe of battery, performance, lighting colors, 3 key layers, RGB | `/tmp/mchose-control-probe-result.txt` |
| `--probe-wired-perf` | Read-only wired performance block hex dump + candidate offset readout | `/tmp/mchose-control-wired-perf.txt` |
| `--test-wired-music-channel` | Guarded G75 Pro `0x08` visibility test (backup perf, set lightType=0/lightMode=11, stream strobe/dot, restore/verify) | `/tmp/mchose-control-music-channel-test.txt` |
| `--test-wired-music-sync [seconds]` | Guarded wired Music Sync diagnostic over `0x08` (capture system audio, stream, restore/verify perf) | `/tmp/mchose-control-music-sync-test.txt` |
| `--probe-mhub` | Read-only Qhw (report `0x4D`) probe; not usable on attached wired device | `/tmp/mchose-control-mhub-probe.txt` |
| `--test-brightness` | Guarded wired brightness change + full readback + restore | `/tmp/mchose-control-brightness-test.txt` |
| `--test-rgb` | Guarded wired single-LED RGB change + readback + restore | `/tmp/mchose-control-rgb-test.txt` |
| `--probe-receiver-macro` | Read wireless 512-byte macro table (wakes via battery/perf reads) | `/tmp/mchose-receiver-macro-read.txt` |
| `--probe-receiver-link` | Wireless battery + performance read | `/tmp/mchose-receiver-link-read.txt` |
| `--probe-receiver-state` | Full wireless snapshot read (battery/perf/colors/3 layers/RGB/macro names) | `/tmp/mchose-receiver-state-read.txt` |
| `--probe-receiver-signature` | Read-only wireless model-signature read (command `0x05`) | `/tmp/mchose-receiver-signature-read.txt` |
| `--probe-receiver-keymap` | Read wireless key layers 0,1,2 | `/tmp/mchose-receiver-keymap-read.txt` |
| `--capture-receiver-key` | Capture one physical keyboard usage (30 s) | `/tmp/mchose-receiver-key-capture.txt` |
| `--capture-receiver-key-batch` | Capture ordered distinct usages up to 32 (60 s) | `/tmp/mchose-receiver-key-batch.txt` |
| `--test-receiver-macro-playback` / `--test-receiver-macro-roundtrip` | Backup macro/key/perf, upload probe macro, assign to physical A slot (forces `macSwitch=0`), prompt for physical A, capture response, restore/verify | `/tmp/mchose-receiver-macro-playback.txt` |
| `--test-receiver-key-slot` | Backup key layer/perf, temporarily remap physical A slot to HID B, force `macSwitch=0` (verified), prompt for physical A, capture response, restore/verify | `/tmp/mchose-receiver-slot-test.txt` |
| `--test-receiver-key-sync` | Signature read, backup all 3 layers + perf, write A→B into all 3 layers + same-value perf rewrite, prompt for physical A, restore/verify | `/tmp/mchose-receiver-key-sync.txt` |
| `--test-receiver-light-visible` | Backup perf, switch lighting to a bright visible effect for ~10 s, restore/verify | `/tmp/mchose-receiver-light-test.txt` |
| `--test-receiver-rgb-visible` | Backup RGB + perf, set all 126 LEDs green for ~10 s, restore/verify | `/tmp/mchose-receiver-rgb-test.txt` |

Notes:

- The capture/playback tests create a ready marker file in `/tmp` (for example
  `/tmp/mchose-receiver-macro-playback-ready.txt` and
  `/tmp/mchose-receiver-slot-test-ready.txt`) while waiting for the physical key.
- Bluetooth keyboards sleep quickly. The first key pressed after sleep wakes the keyboard
  but may not be delivered to an already-open HID input handle; wake it with Space, wait
  a second or two, then press the test key while the capture window is open. The slot
  test keeps capturing for 8 s after the first key; the macro capture also keeps an 8 s
  window after the first key.
- Bluetooth keyboard input collections deliver standard keyboard reports as 9 bytes with
  report ID `0x01` first (`[01, modifier, 00, key1..key6]`); 2.4 GHz dongle input
  collections deliver bare 8-byte reports (`[modifier, 00, key1..key6]`). The vendor
  20-byte report `0x13` can appear on either keyboard collection and must be ignored.
- These CLI flags **do write hardware** for the temporary tests; unit tests do not.
- Wired diagnostics resolve the active model from the wired product string on open
  (unmatched strings, including the G75 Pro's generic one, fall back to G75 Pro with
  `detected = false`). Wireless diagnostics resolve it from the `0x05` signature once
  the keyboard answers; `--probe-receiver-link` / `--probe-receiver-signature` report
  the resolved model and whether it is hardware-verified or schema-derived. The read
  and write lengths/offsets follow `model::active()`.
- Wireless CLI flags return `BLUETOOTH_DISABLED_MESSAGE` when the keyboard is connected
  over Bluetooth or `MCHOSE_TRANSPORT` forces Bluetooth; pass `MCHOSE_TRANSPORT=receiver`
  only when the keyboard is actually in 2.4 GHz mode.
- `MCHOSE_TRANSPORT` is a test-only override in `src/device/receiver.rs`:
  `receiver|dongle|24g|wireless` forces dongle; `bluetooth|ble|bt` is accepted but now
  returns the Bluetooth-disabled error because BLE operations are disabled.

## 4. Repository map

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | Module wiring and `app::run()`. |
| `src/app.rs` | CLI flag handling, device scan/list, launches UI. |
| `src/model.rs` | Multi-model registry API and active-model resolution: `ModelSpec`, `active()`, `active_is_detected()`, `apply_wireless_signature`, `apply_product_string`, key-write payload builder, performance validation, lighting capability/offset helpers. |
| `src/model_data.rs` | **Generated** by `scripts/generate_models.py` from `assets/models.json` + `assets/wireless_signatures.json`: 18 `ModelSpec` entries, layouts, effect/color slots. Do not hand-edit. |
| `src/device/mod.rs` | Re-exports device helpers. |
| `src/device/transport.rs` | Wired device detection/open (`258A:010C`, `FF00`); applies wired product string to the model registry (unmatched → G75 Pro fallback, `detected = false`). |
| `src/device/receiver.rs` | Dongle discovery/open (`41E4:2001`, `FF02:0002`) and keyboard input collections (`0001:0006`); Bluetooth-disabled gate; `MCHOSE_TRANSPORT` override. |
| `src/device/bluetooth.rs` | BLE discovery/open (`3554:FA07`, `FF02:0002`) and keyboard inputs (operations disabled at the open gate). |
| `src/device/discovery.rs` | Device summaries for UI/`--list-devices`; matches known IDs, reports permission/transport status and detected model name when known. |
| `src/protocol/mod.rs` | Exports protocol helpers. |
| `src/protocol/keyboard.rs` | Model-aware wired feature-report framing: report ID `0x06`/`0x09`, 519-byte payloads in 520-byte feature reports, model lengths for performance/lighting/key/RGB blocks, lighting tail/`5a a5`, write throttle, macro chunks, and the unthrottled `0x08` real-time music frame writer. |
| `src/protocol/receiver.rs` | Wireless/BLE 19-byte report `0x13` framing, checksum, read requests, write packet builder, parser, macro key-record codec. |
| `src/protocol/macro_table.rs` | 512-byte macro-table encode/decode (directory + names + 4-byte events). |
| `src/protocol/mhub.rs` | Separate M HUB Qhw channel report `0x4D` probe helpers. |
| `src/services/keyboard.rs` | Wired + shared service: snapshot creation/validation, wired read/write blocks using active-model lengths/offsets, performance/lighting/RGB/key/profile/macro operations, wired guarded CLI tests, dispatch to receiver path when no wired device. |
| `src/services/audio.rs` | Host-side Music Sync audio analysis/visualization: mono F32 48 kHz decode, 2048-point Hann FFT, 16 log bands, adaptive level/beat detection, Equalizer/Pulse/Wave per-key renderers (Equalizer maps the G75 Pro's 16 `keyList` columns × 6 rows with five selectable color palettes: Inferno, Ocean, Aurora, Sunset, Rainbow). |
| `src/services/music_sync.rs` | Wired G75 Pro Music Sync session: system-output loopback capture (`capture-system-or-process-audio`), 25 fps `0x08` frame streaming, performance-block backup/restore/verify, session lifecycle and guarded CLI diagnostic. |
| `src/services/receiver.rs` | All wireless (dongle + disabled BLE) operations using active-model lengths/offsets: reads/writes/transactions, model signature resolution, macro assignment, profile apply, key-layer reads, capture and temporary test harnesses. |
| `src/services/local_library.rs` | Local `library.json` persistence (macros + profile snapshots) per platform config dir. |
| `src/services/mod.rs` | Service exports. |
| `src/ui/mod.rs` | Dashboard shell, page routing, sync/action state, sidebar/header/footer, macOS menus; header shows active model name. |
| `src/ui/components.rs` | Shared cards/buttons/notices/keyboard canvas helpers (uses active model layout), control action runner. |
| `src/ui/theme.rs` | All color tokens (do not hardcode colors in pages). |
| `src/ui/keyboard_layout.rs` | Key-action catalogs, code decoding and `G75_PRO_KEYS` source layout (labels/modifier flags parsed by the generator); runtime rendering uses `crate::model::active().layout`. |
| `src/ui/pages/overview.rs` | Device page: identity (active model), transport, battery, quick actions/current settings; shows the unverified-model notice for schema-derived models. |
| `src/ui/pages/keys.rs` | Key Mapping: active-model layout, 3 layers, action pickers, Mac layout presets, restore/clear layer controls using model defaults. |
| `src/ui/pages/lighting.rs` | Effects, brightness/speed, color mode/color swatches, per-key RGB editor. |
| `src/ui/pages/macros.rs` | Local macro list/editor and wireless save/assign workflow. |
| `src/ui/pages/performance.rs` | Polling, latency (Speed/Standard buttons; service accepts mode 1 for Z75), Win lock, Mac/Windows mode, sleep, maintenance. |
| `src/ui/pages/profiles.rs` | Local profile save/apply/duplicate/delete. |
| `install.sh` | One-line Linux desktop installer: downloads the latest x86_64/aarch64 release, installs the binary, desktop launcher, icon, docs, and udev rules to `~/.local` (or `/usr/local` with `--system`); supports `--version`, `--no-udev`, `--run`, and `--uninstall`. |
| `packaging/linux/99-mchose-control.rules` | udev rules for non-root `/dev/hidraw*` access (wired + 2.4 GHz receiver). |
| `packaging/macos/create-dmg.sh` | Builds `dist/MCHOSE Control.dmg` from the signed `.app` with an `/Applications` drag target. CI publishes it as `mchose-control-macos-arm64.dmg`. |
| `packaging/windows/mchose-control.iss` | Inno Setup 6.3+ installer script for the Windows x86_64/ARM64 `-setup.exe` (architecture defines, Start Menu/desktop shortcuts, uninstaller). |
| `packaging/windows/build-installer.ps1` | Compiles the Inno Setup script into `release/mchose-control-windows-<arch>-setup.exe` (`-Arch x86_64` default or `arm64`). |
| `packaging/windows/sign.ps1` | Optional Authenticode signing via `signtool.exe` when `WINDOWS_PFX_CERTIFICATE`/`WINDOWS_PFX_PASSWORD` secrets are configured (no-op otherwise). |
| `.cargo/config.toml` | Statically links the MSVC CRT on Windows (`x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`) so binaries do not need `VCRUNTIME140.dll`. |
| `packaging/aur/` | Arch Linux AUR package (`mchose-control-bin`) and desktop entry. |
| `scripts/bundle-macos.sh` | macOS release bundle + codesign. |
| `scripts/generate_models.py` | Generates `src/model_data.rs` from `assets/models.json` + `assets/wireless_signatures.json`; parses `G75_PRO_KEYS` in `src/ui/keyboard_layout.rs` for G75 Pro labels/modifiers. |
| `scripts/make-logo.swift` | Logo generator (historical). |
| `assets/` | App icon, logo, vendored `models.json` schema and `wireless_signatures.json` (18 wireless 6-byte signatures). |
| `dist/MCHOSE Control.app` | Built/signed app bundle (needs rebuilding after code changes). |
| `research/` | Evidence, protocol assessments, third-party reference clones/submodules/extracts (many large files gitignored/untracked). |
| `research/macro-profile-support.md` | Running experiment log for G75 Pro wireless macro/key experiments. |
| `research/multi-model-support.md` | Sources, assumptions, model list, group-B differences and live-verification needs for the 18-model registry. |
| `research/assessment.md` | Protocol/model assessment and evidence boundary. |
| `DESIGN_GUIDE.md` | UI design system and page rules. |

## 5. Device selection and transport behavior

Wired takes precedence at the service layer:

- `KeyboardService` methods check `has_wired_device()` and route to wired
  `services/keyboard.rs` implementations; otherwise they call `services/receiver.rs`.
- `has_wired_device()` only checks for a HID interface with `258A:010C`, usage page
  `FF00`.
- `open_wired_device()` requires exactly one matching collection (returns an error if
  none/multiple), then calls `model::apply_product_string(product)`. If the product
  string names a registered model, that model becomes active (`detected = true`);
  otherwise the app falls back to G75 Pro with `detected = false`. The wired ID is
  shared across keyboards, and the G75 Pro's product string is generic (`Gaming
  Keyboard`), so wired detection is best-effort and does not prove the exact model.
  Model-specific wired descriptors that
  do include a model name (for example `MCHOSE K99 V2`) resolve accordingly.

Wireless selection (`device/receiver.rs`):

1. If `MCHOSE_TRANSPORT` forces Bluetooth, or not forced to receiver and
   `has_bluetooth_device()` is true (any `3554:FA07` interface present), return
   `BLUETOOTH_DISABLED_MESSAGE`; Bluetooth configuration/sync is temporarily disabled.
2. Otherwise open the single dongle interface matching `41E4:2001`, usage page `FF02`.
3. If multiple vendor interfaces match, the app refuses to guess.
4. `open_receiver_keyboard_inputs()` uses the same Bluetooth-disabled gate.

Active-model resolution while using a receiver: `wake_receiver` /
`wait_for_awake_receiver` (after the battery read confirms the keyboard is awake) call
`resolve_wireless_model`, which reads signature command `0x05` and applies the 6-byte
prefix via `model::apply_wireless_signature`. A missing/too-short reply leaves the
active model unchanged; an unrecognized signature falls back to G75 Pro with
`detected = false`. `--probe-receiver-link` and `--probe-receiver-signature` report the
resolved model and verification status. Because resolution happens on wake, a
model-specific operation issued before the first successful signature read sees the
G75 Pro fallback.

Keyboard input capture (`open_receiver_keyboard_inputs`) opens all interfaces matching
the transport’s vendor/product and usage page `0001`, usage `0006` (standard keyboard
collection). On the dongle, macOS can expose keyboard collections on interfaces 0 and 1;
capture loops over all of them and decodes only standard 8-byte or 9-byte
`0x01`-prefixed boot-style reports (the latter observed on Bluetooth LE).

Important live behavior:

- When the keyboard is switched to dongle mode, the BLE device disappears; the dongle
  interfaces remain.
- When switched to Bluetooth mode, the dongle can remain plugged in as `41E4:2001`;
  `has_bluetooth_device()` wins unless `MCHOSE_TRANSPORT=receiver` is set, and the app
  returns the Bluetooth-disabled message instead of querying the unusable dongle.
- `open_receiver()` / keyboard inputs return a human-readable label used in result
  files ("Target: Compx / MCHOSE 2.4G Wireless..." for the dongle); Bluetooth operations
  fail immediately with `BLUETOOTH_DISABLED_MESSAGE`.

## 6. Protocol reference

### 6.1 Wired USB-C (`258A:010C`, usage page `FF00`)

Basis: community K99 V2 wired protocol (validated on K99 V2, only partially verified on
this G75 Pro). The multi-model framing follows MchoseHub's per-model schema
(`assets/models.json` via `src/model_data.rs`); group-B models use feature report
`0x09`.

- Feature report ID: `model.report_id` — `0x06` for most models, `0x09` for group-B
  models (`G87_V2`, `G98_Pro`, `G98_V2`, `UT98`, `Z75`, `Z75S`).
- Payload is 519 bytes, sent as a 520-byte report with report ID prefix (padding zeros
  after payload).
- Read request: 7-byte header + zero padding. Wait ~160 ms, then `get_feature_report`
  (520 bytes), require echo of the 7-byte header, reject stale replies whose data starts
  with the request’s first 4 bytes, and require two matching stable reads. The expected
  data length comes from the active model.
- Writes are throttled to at least **1.2 s** between config payloads, matching the
  community warning that faster consecutive writes may stall the channel.
- Wired writes are followed by full-block readback and rollback verification in
  `services/keyboard.rs` (`modify_verified_block` and friends).
- **Wired LED blanking during config writes (G75 Pro, live 2026-12-28):** each
  per-key RGB write makes the keyboard go dark for ~0.2–0.3 s before the new frame
  becomes visible. Writes at ≤200 ms intervals keep the keyboard continuously dark.
  This rules out host-driven music-visualizer streaming over `0x06`; see §1.
- **Real-time music overlay `0x08` (G75 Pro, live-verified 2026-12-28):** payload
  `[0x08, 0x00, 0x00, 0x01, 0x00, 0x7A, 0x01]` + 126 interleaved RGB triples, zero-padded
  to 519 bytes, sent in feature report `0x06` without the normal 1.2 s config throttle.
  Requires performance block `perf_light_type = 0` / `perf_light_mode = 11` (G75 Pro
  offsets 9/10) and is verified before streaming. Visible at 25 fps with no LED
  blanking; restores original performance block afterward. Do not use for other models
  without physical verification.

Observed/used read/write block headers and sizes:

| Section | Read header (7 B) | Write command/header | Data length |
| --- | --- | --- | --- |
| Battery | `87 00 00 01 00 02 00` | none | 2 B |
| Performance | `84 00 00 01 00 80 00` | command `0x04` + `00 00 01 00 80 00` | 128 B |
| Lighting colors | `8a 00 00 01 00 00 02` | command `0x0a` + header | `model.light_len`: 490 B (group A) or 483 B (group B), zero tail with `5a a5` at end-6/-5 |
| Per-key RGB | `86 00 00 01 00 7a 01` | command `0x06` + `00 00 01 00 80 01` | 378 B (3 × 126 LEDs) |
| Key layer 0 | `83 00 00 01 00 f8 01` | command `0x03`, layer `0` + `00 01 00 f8 01` | `model.key_table_len` = `key_records * 4` (384–504 B; 384 B for G75 Pro) |
| Key layer 1 | `83 01 00 01 00 f8 01` | command `0x03`, layer `1` | same |
| Key layer 2 | `83 02 00 01 00 f8 01` | command `0x03`, layer `2` | same |
| Macro upload | M HUB `getMacro` header `82 00 00 01 00 04 00` (512 B, if answered) | command `0x05`, 512-byte chunks with index/length header | arbitrary ≤512 per chunk, payload zero-padded to 512 |

Key-layer write payload: `model.build_key_write_payload(table)` appends the model's
`space15` default tail and `5a a5`; `key_wire_len = key_table_len + key_space15_len + 2`
and is ≤512 (G75 Pro 384 + 126 + 2 = 512; G87_V2 504 + 4 + 2 = 510). The 7-byte command
header plus that payload is zero-padded to the 519-byte wired frame. A wired read of a
G75 Pro key layer returned a 452-byte block in the earlier probe; the app now reads the
leading `key_table_len` bytes for the active model.

Wired macro upload (`services/keyboard.rs::write_macros_and_assign`) is fail-closed:
it requires a stable read of the existing table through the M HUB `0x82` getMacro
header before writing, merges local drafts by name, writes the 512-byte table, verifies
readback through the same read, captures the original key layer and performance block,
and rolls back and verifies each touched block on failure. If the `0x82` read is
unavailable, it refuses to overwrite the table without a restorable backup. Physical
wired macro playback and wired key remap remain **unverified** on G75 Pro; treat wired
macros as experimental until a guarded hardware test passes.

The separate M HUB Qhw channel uses report ID `0x4D` (31-byte frames, 16-bit commands,
XOR checksum) via `protocol/mhub.rs`. The attached wired G75 Pro descriptor does not
advertise output report `0x4D`; write/read probes fail there. Do not confuse this with
the verified `0x06` feature-report protocol (or `0x09` on group-B models).

### 6.2 Wireless — 2.4 GHz dongle and BLE (`FF02:0002`)

Both transports speak the same vendor protocol observed via `MchoseBar` on a G75 Pro
dongle and implemented in `protocol/receiver.rs` / `services/receiver.rs`. Response
lengths, performance offsets, lighting tables and key-layer sizes are model-dependent
from `crate::model::active()`.

- HID report ID: `0x13` (19 decimal).
- Packet size: 19 bytes (one report-ID byte included in hidapi buffers; outgoing
  `send_output_report` includes report ID as byte 0).
- Checksum: low 8 bits of the sum of all previous bytes, including report ID.
  Example request: `[13, cmd, 01, ...zeros..., checksum]`.

#### Read request

Typical read request (`protocol/receiver.rs::read_request`):

```text
[0x13, command, 0x01, 0x00, ...zeros..., checksum]
```

- Model signature command `0x05`: read-only request whose reply's first 6 bytes select
  the registry entry (`G75 Pro` = `03 00 00 00 01 15`). Resolution happens in
  `resolve_wireless_model` during wake and is reported by
  `--probe-receiver-signature` / `--probe-receiver-link`; unmatched signatures fall back
  to G75 Pro with `detected = false`.
- Key-layer read command `0x41`: byte 3 = `layer << 4` to select layer 0/1/2.
- Macro read command `0x43`: page 0 request is the simple `read_request(0x43)` form
  used by this app; live reads of G75 Pro return 37 packets, with 512 bytes retained.
  (Reference MchoseHub uses a different 7-byte feature read header `0x82` with a
  `10 03 02` selector; don’t blindly replace the working live request.)
- Other read commands:
  - `0x42` DIY/per-key RGB
  - `0x44` performance/settings
  - `0x49` lighting colors
  - `0x4a` battery

#### Reply / write packet

```text
[command, total_packets, sequence, YY, 14 payload bytes (zero padded), checksum]
```

- `YY` high nibble = layer/page metadata (key layer on `0x41` replies, macro page on
  `0x43` replies); low nibble = payload length (normally `0x0e` = 14).
- Parser validates checksum, count/sequence bounds, payload length ≤14, and the
  services layer filters replies by expected layer/page nibble.
- Read assembly retries and merges packets across attempts:
  - Dongle path: retries up to 40 attempts / 20 s total, 150 ms gap, 2 s per retry
    window, 180 ms idle stop, first attempt up to 5 s.
  - BLE path (**currently disabled**): live diagnostics found most notifications in a
    multi-packet BLE reply are dropped; only repeated requests recover the union, which
    is slow and can lag input (see §1/§8). The legacy code in
    `services/receiver.rs::read_receiver_payload_bluetooth` polls ~4 ms / re-sends
    every ~15 ms, but it is unreachable because `open_receiver()` rejects Bluetooth with
    `BLUETOOTH_DISABLED_MESSAGE`.
- Write packets are sent one at a time. After each packet, wait for an ACK reply matching
  `command`, same `sequence`, and expected total `count` (6 attempts, 600 ms window,
  60 ms gap). Do not repeat blindly after uncertain application; failures stop the
  write.

#### Write packet builder (`protocol/receiver.rs::write_packets`)

`chunks = payload.chunks(14)`, `total = chunks.len()`; each packet starts as
`[0x13, command, total, sequence]`.

Header byte 3 (`YY`) rules:

- `command == 0x01` (key layer): every packet gets `0x0e | (layer << 4)`. On the last
  packet, trailing zero bytes are trimmed from the length (while keeping layer nibble).
- `command == 0x09` (lighting colors): last packet trims trailing zeros from length.
- `command == 0x03` (macro table): high nibble = `(sequence * 14 / 512) << 4`, low nibble
  = chunk length (or 14 for normal chunks).
- `command == 0x04` (performance): non-last packets length 14, last packet length =
  final chunk size.
- Other commands (`0x02`, `0x06`): length 14 (last packet chunk length or as coded by
  the shared builder).

#### Data block layouts

All lengths/offsets come from `model::active()`; values below are the G75 Pro baseline
unless noted. Non-G75 Pro values are schema-derived and unverified.

- **Performance block — 128 bytes** (`0x44` read / `0x04` write), checked by
  `model.validate_performance_block()` (length, `5a a5` trailer, brightness range):
  - G75 Pro offsets: `perf_polling = Some(1)` (1=250 Hz, 2=500 Hz, 3=1000 Hz);
    `perf_latency = 3` (0 speed/low-latency, 2 standard); `perf_light_type = 9` (1 =
    Custom effect; 0 = music overlay); `perf_light_mode = 10` (0..21; 21 = custom
    per-key; 11 = `0x08` music overlay, live-verified 2026-12-28);
    `perf_win_lock = 15` (0/1); `perf_sleep = 24` (minutes × 2, 0 = never);
    `perf_mac_switch = 27` (`mac_switch_on = 2` on G75 Pro; 0 = Windows/Custom).
  - Other models move these fields per schema: group-B models have
    `perf_polling = None` (no polling selector), `perf_latency = 2`,
    `perf_light_type = 32`, `perf_light_mode = 33`, `perf_win_lock = 11`,
    `perf_sleep = 9`, `perf_mac_switch = 4`; `mac_switch_on` is generated as 2 or 1
    depending on model (2 for G87/G87_V2/G98/G75_Pro/G75_V2/GX87/GX87_V2/KX75/X75;
    1 for the other entries). The Z75-family entries carry `perf_mode`; latency mode 1
    is enabled only where `supports_latency_one` is true (currently Z75 in the
    generated data), writing `perf_latency = [0, 1, 3]` and `perf_mode = [0, 3, 10]`.
  - G75 Pro uses discrete brightness levels `1–9` (live hardware, `factory.json`, and
    the community MChoseBar app all report `1..=9`, max `9`). Writes on G75 Pro validate
    `1..=9` and the UI shows `1–9` buttons / `X / 9` (showing `X (raw)` if a slot holds
    another byte, e.g. `100` from the earlier `%` UI). `validate_performance_block`
    still allows `<= 100` on read so non-`1..=9` bytes already stored on hardware do not
    break Sync. Other schema-derived models keep the MchoseHub `0..=100%` scale until
    their native step counts are live-verified. Only wired steady-mode brightness 2→3
    has been live-verified on G75 Pro. Sleep accepts 0 (Never) through 30 minutes
    and stores `minutes * 2` (`model.perf_sleep`).
  - Lighting per-effect slots: `model.effect_slots` maps mode → brightness byte; the
    packed `speed << 4 | multiColor` byte sits at `brightness + 1` (multi nibble 7
    means multi-color). G75 Pro slots start at `perf[58]`. Use `model.light_slot(mode)`
    instead of fixed offsets.
  - `perf[126..128]`: fixed signature `[0x5a, 0xa5]`; validation rejects blocks without
    it. On the live G75 Pro dongle `--probe-receiver-link`, `perf[27]` = `0x02`.
- **Lighting colors — `model.light_len`** (`0x49` read / `0x09` write): 490 bytes on
  group A, 483 bytes on group-B models.
  - 21-byte stride per lighting effect slot; RGB color in first 3 bytes of each
    color-capable effect slot. `model.color_slots` maps mode → offset; group-B custom
    lighting mode is `19` (not `21`) and supported effect modes differ. Use
    `model.color_offset(mode)` / `model.supports_mode(mode)` in `services/keyboard.rs`.
- **Per-key RGB — 378 bytes** (`0x42` read / `0x02` write):
  - Three channel planes of `model.led_count` (126) LEDs each: R[0..126], G[0..126],
    B[0..126]. Treat the 126-LED index space as distinct from the model's key-record
    slots (96–126 depending on model); no verified key↔LED index mapping exists yet.
- **Key layer read — `model.key_table_len` bytes of key records** (`0x41` read):
  - G75 Pro: 96 records = 384-byte key table (the live reply was 36 packets × 14 =
    504 bytes, with the trailing area zero). Other models use 96/102/103/113/126
    records (384/408/412/452/504-byte tables); the app reads `key_table_len` bytes.
  - G75 Pro layout: 82 physical keys in `keyList` order with spacing/reserved slots;
    observed default mapping Layer 0 has 83 populated records, Layer 1 has 32
    populated (Fn media/function layer), Layer 2 empty. HID A usage `0x04` lives at
    raw slot 9 on Layer 0. Record slot order matches the G75 Pro `keyList` order for
    all observed keys (A=9, B=34, Z=10, Q=8, Space=35, etc.; full map in
    `research/macro-profile-support.md`).
- **Key layer write — `model.key_wire_len` bytes (≤512)** (`0x01` write):
  - Wire data = **`key_table_len` key table** + **`model.key_space15` default tail** +
    **2 bytes `fix` = `[0x5a, 0xa5]`**. G75 Pro: 384 + 126 zeros + 2 = 512 bytes;
    G87_V2: 504 + 4 + 2 = 510 bytes. `model.build_key_write_payload(table)` constructs
    this; do not hardcode table lengths, tails, or apply fixed G75 Pro offsets to other
    models.
  - Each 4-byte key record encodes key actions; macro assignment record is
    `[0x03, mode, 0x01, macro_index]` with `mode ∈ {1, 2, 4}` (reference trigger labels:
    1=once, 2=toggle, 4=hold/repeat-while-held).
- **Macro table — 512 bytes** (`0x43` read / `0x03` write):
  - Layout in `protocol/macro_table.rs`:
    - Directory of N × 4-byte entries at offset 0:
      `[address_le_u16, body_length_le_u16]`, first entry address = `N*4`.
    - Bodies concatenated at their directory addresses:
      `[name_len_u8][name UTF-8][events 4 bytes each]`.
    - Event 4 bytes: first byte bits: release flag bit7 (`1` = key up), event type
      bits 4..6 (`0`/`1` = key, `2` = mouse), high delay bits bits 0..2; followed by
      delay middle byte, delay low byte, HID usage byte. Delay is 19-bit milliseconds.
  - Empty table is 512 zero bytes (or encoder returns 4 zero bytes; padded to 512 on
    write). Encoder currently requires macro names 2–15 UTF-8 bytes; reference allows
    1–255, be aware if importing reference macros.
  - Reference macro index binding writes index byte (0-based), but live experiments
    showed readback weirdness around the last byte (observed a `04` after writing
    index 0 in an older test); verify carefully against actual table directory/body
    offsets if macro lookup fails.
- **Macro lookup/assignment path:** `services/receiver.rs::write_macros_and_assign`
  uses the active model's `perf_mac_switch` and key table length: reads the existing
  macro table and performance block, decodes existing macros, merges drafts by name,
  writes and reads back the 512-byte table, updates the selected key layer record,
  writes/reads it back, then forces `perf[mac_switch] = 0` if non-zero, and restores
  all touched blocks (performance, key layer, macro table) in reverse on failure with
  verification.

### 6.3 Local library file

`services/local_library.rs` stores macros and local profile snapshots as JSON at:

- macOS: `~/Library/Application Support/MCHOSE Control/library.json`
- Windows: `%APPDATA%/MCHOSE Control/library.json`
- Linux: `$XDG_CONFIG_HOME/MCHOSE Control/library.json` or `~/.config/...`

Saving uses temp file + `.bak` backup + rename. Profiles are computer-local snapshots
(raw performance, lighting color block, three raw key layers, raw RGB); they are not
onboard keyboard profiles.

## 7. Reference sources and exact MchoseHub comparison

Third-party evidence lives under `research/` (some files gitignored/untracked) and
temporary reference checkouts were placed in `/tmp/mchosehub` during investigation.

### 7.1 `wzk112/MchoseHub` (macOS Swift reference)

Repository: `https://github.com/wzk112/MchoseHub` (branch `main`). Files fetched into
`/tmp/mchosehub/macos/Sources/...`:

- `MchoseCore/Resources/models.json`
- `MchoseCore/Schema.swift`
- `MchoseCore/PayloadCodec.swift`
- `MchoseCore/Profile.swift`
- `MchoseCore/ProfileEditing.swift`
- `MchoseCore/Wireless.swift`
- `MchoseCore/KeyboardSession.swift`
- `MchoseCore/Macros.swift`
- `MchoseHID/MacHID.swift`
- `MchoseApp/FeaturePanels.swift`, `MchoseApp.swift`

Key facts extracted:

- Wireless model identification signature prefix for G75 Pro: six bytes
  `03 00 00 00 01 15` (`"030000000115": "G75_Pro"` in `Wireless.signatures`); signature
  read command is `0x05` returning ≥6 bytes. **Confirmed live on the G75 Pro dongle
  (2026-12-18): `--probe-receiver-signature` returned 1/1 packets, 10 bytes
  `[03, 00, 00, 00, 01, 15, 01, 00, 00, 00]` when the keyboard was awake.** Wireless
  reads get no reply at all while the keyboard is asleep/off (battery/perf/signature
  all silent), so wake the keyboard first. The 18 signature mappings (including this
  one) are vendored in `assets/wireless_signatures.json`; resolution is wired into
  `services/receiver.rs` (`resolve_wireless_model`) and reported by the signature/link
  probes and discovery status.
- G75 Pro schema in `models.json`:
  - `keyList` has **96 four-byte entries** (82 real keys + spacing/reserved records).
  - `getKeySetting` = `space0` (6-byte header) + `#keyList` (96 keys).
  - `setKeySetting` = `command` (u8) + `space0` (var) + 96 key vars + `space15` (var
    126 bytes) + `fix` (var 2 bytes).
  - `keyWriteCommon` provides zeros for `space1..space13` (52 bytes, interleaved in the
    96-field order), `space15` = 126 zeros, `fix` = `[0x5a, 0xa5]`.
- `Profile.compileWrites`:
  - Builds tail 22 bytes (or 29 for group B), with `5a a5` at end-6/-5 positions for
    lighting.
  - For each of 3 key layers, `PayloadCodec.encode(setKeySetting, expanded, command: 3)`
    produces `[0x03, layer, 0,1,0,248,1, key bytes..., space15, 5a a5]`; total 519.
  - Wired sends those 519 bytes with feature report ID `0x06`; wireless
    `WirelessChannel.sendFeature` sees first byte `< 0x80`: maps outer write command
    `3 → 1` (key), `4 → 4` (performance), `6 → 2` (DIY RGB), `10 → 9` (light color),
    drops the first 7 bytes, and calls `WirelessChannel.write(command: 1, data:
    payload.dropFirst(7), layer: payload[1])`.
  - Thus wireless key write payload is exactly 512 bytes = key table (384) + space15
    (126) + fix (`5a a5`), with layer byte `payload[1]`; this matches our current
    `key_write_payload` layout byte-for-byte for the G75 Pro (assuming zero spacing/tail).
  - `WirelessProtocol.writePackets`: same 14-byte chunks, per-packet ACK required
    matching command+sequence; `YY` rules match our builder: command 1 gets layer nibble
    in **every** packet; last packet trims trailing zeros for commands 1/6/9; command 4
    last packet length = chunk.count; macro command 3 encodes page nibble.
  - Write spacing in `KeyboardSession.restore`: at least 1.5 s between section writes;
    after send feature write, sleep 0.25 s before verify read; read stable twice.
  - Read loop: up to 3 attempts, 10 s deadline; expects 19-byte packets, validates count
    and sequence, accumulates until all packets arrive.
- `KeyboardSchema.customLightMode`: G75 Pro is not in `groupB`, so custom light mode =
  21 and wired report ID = 6; `macSwitchOn` = 2 for G75 Pro.
- `Profile.restore` writes only sections in a set when supplied; its `apply` equivalent
  filters changed sections, so it normally writes only changed key layers, not necessarily
  all three. But reference key remap demonstration was only documented/validated on K87
  (`Default.Scroll → F1 → restore`), **not behaviorally proven on a G75 Pro**. It is
  nonetheless the strongest byte-level protocol match we have for G75 Pro key layers.
- `Macros.swift`: macro binding bytes map trigger `.hold → 4`, `.toggle → 2`,
  `.once → 1` into `[3, mode, 1, index]`; bank format matches our macro table codec
  (directory [addr,length], body [name_len,name,events]; event type is 2=mouse, 1=extended
  key, 0=normal key).
- Reference discovered a G75 Pro model signature and feature schema, but its docs do not
  claim G75 Pro physical wireless remap playback was tested.

### 7.2 Community G75 Pro macOS app (`research/community-mchosebar`, kuz-1/MchoseBar)

- GPL-3.0 project; targeted and tested on G75 Pro over the **2.4 GHz dongle**.
- Confirms `41E4:2001`, usage page `FF02`, report `0x13`, 19-byte packets, checksum sum
  including report ID.
- Read/write command table and offsets used by our app:
  - Settings read `0x44` / write `0x04`, 128 bytes; colors read `0x49` / write `0x09`,
    490 bytes; battery read `0x4a`.
  - Settings offsets: 1 polling, 3 low latency (0 on/2 off), 10 effect, 15 Win lock,
    24 sleep, 27 mode (2 Mac / 0 Win), 58+ per-effect `[brightness, speed<<4 | multi]`.
- Its `writePackets` implementation is simpler than `Wireless.swift` (does not include
  layer high nibble / special `YY` rules for key layers) and its logs echo packets from
  the keyboard. It does not implement macro assignment/playback or layer remap details.
- Its README reports features only on dongle; Bluetooth was not part of that app.

### 7.3 Official web/desktop artifacts (`research/web-driver`, `research/assessment.md`)

- Current web catalog (`research/web-model-inventory.json`) lists `G75 V2` but **not
  `G75 Pro`**. Do not infer G75 Pro support from the generic web bundle.
- Official M HUB web bundle contains a separate `Qhw` channel / output report `0x4D`
  (commands 2318 macro index list, 2316/2315 macro read/write, 2309 profile name,
  2310 profile switch, 517/779 profile config read/write), plus magnetic/Hall-effect
  features (RT, DKS, SOCD, TGL, MT, RS, calibration) that do not apply to G75 Pro.
- The Windows installer was extracted/analyzed; main-process code is partially V8
  bytecode, no usable G75 Pro protocol was extracted.
- Wired G75 Pro descriptor lacks output report `0x4D`, and Qhw probes fail. No G75 Pro
  onboard profile command is known in this repo. Profiles in our app are local-only.

### 7.4 Other references

- `research/community-mchose-linux` (`aipno/mchose-linux`, K99 V2): source of wired
  feature-report framing and key/action catalogs. Validated on K99 V2, not G75 Pro; only
  reads/brightness/RGB paths have been partially confirmed here.
- `ddmt0000/MCHOSE-HUB` (Rust, K99 V2), `brayanspagnol/OpenMHub` (UT98/G98 V2
  Sinowealth): macro assignment format clues only, not G75 Pro proof.
- `research/macro-profile-support.md` records chronological live experiments and
  caveats. Read it alongside this file.

## 8. Current implementation status and verified wireless behavior

### Confirmed on live G75 Pro

- **Wired read-only probe passed**: all seven blocks returned stable matching-length
  replies (battery 2, performance 128, lighting colors 490, key layers 452 ×3, RGB 378),
  with expected headers and `5a a5` marker in performance.
- **Wired steady-mode brightness** test passed twice (performance brightness byte 2→3,
  readback verified, original restored/verified; output in
  `/tmp/mchose-control-brightness-test.txt`).
- **Wired single-LED RGB** test passed (LED index 1 changed to green, readback, RGB and
  performance restored/verified).
- **2.4 GHz dongle reads** passed repeatedly with `MCHOSE_TRANSPORT=receiver`:
  - Link probe: battery `[64, 01]`, performance 128 bytes (10/10 packets; `perf[27]` = 2
    in captured state; signature `5a a5`).
  - Keymap probe: Layer 0 504 B, 83 populated records, HID A at slot 9; Layer 1 32
    populated; Layer 2 empty; slots 96–112 and reserved tail zeros.
  - Macro read: 37/37 packets, 512+ bytes; existing macro table observed with a macro
    named `Macro 1` (body encoding B press+release with 50 ms delay).
  - Physical key-to-slot mapping collected and matches G75 Pro `keyList` layout order.
- **2.4 GHz dongle reversible writes**: macro table upload/merge/readback, key layer
  assignment write/readback, performance write/readback, and byte-for-byte restore were
  verified.
- **2.4 GHz dongle physical remap (verified 2026-12-18)**: guarded `--test-receiver-key-slot`
  with `macSwitch` forced `2 → 0` (verified by readback and fresh receiver handle) made
  physical A emit HID usage `0x05` (B); user confirmed typing `b` in a fresh field.
  Original layer and performance (including `macSwitch`) restored and verified. Log:
  `/tmp/dongle-slot-test.txt`.
- **2.4 GHz dongle physical macro playback (verified 2026-12-18)**: guarded
  `--test-receiver-macro-playback` uploaded `MBProbe` (B key), assigned it to physical A,
  verified macro table/key/perf readbacks (which forces `macSwitch=0`), and the user
  confirmed physical A typed `b` in a fresh text field. Original macro/key/perf restored
  and verified. Log: `/tmp/dongle-macro-playback.txt`.
- **Historical Bluetooth LE results (verified 2026-12-18, before Bluetooth was disabled)**:
  with the keyboard in Bluetooth mode
  (`3554:FA07`, `MCHOSE G75 5.0`, forced with `MCHOSE_TRANSPORT=bluetooth`):
  signature prefix `030000000115`; link battery `[64,01]` + performance 10/10 packets;
  key layers 36/36 each with 83/32/0 populated records; macro table 37/37 with
  `Macro 1`; full `--probe-receiver-state` read passed.
- **Historical Bluetooth LE reversible writes (verified 2026-12-18, before disabling)**:
  - `--test-receiver-light-visible`: lighting effect switched `21 → 3` (Rainbow) for
    ~10 s, user confirmed visible change; restored and verified (11716 ms).
  - `--test-receiver-rgb-visible`: all 126 per-key LEDs set green for ~10 s, user
    confirmed green; RGB + performance restored and verified (18374 ms).
  - `--test-receiver-key-slot`: physical A→B remap with verified `macSwitch 2 → 0`;
    captured standard 9-byte Bluetooth report `[01, 00, 00, 05, ...]`, HID usage `0x05`
    (B); user confirmed physical A typed `b`; fresh-handle readback matched; original
    layer and performance restored and verified. Log: `/tmp/bt-slot-test3.txt`.
  - `--test-receiver-macro-playback`: macro `MBProbe` assigned to physical A with
    verified `macSwitch=0`; user confirmed physical A typed `b` in a fresh text field.
    An earlier run also captured 4 non-empty reports with HID key-down usage `0x05`
    (B). Original macro/key/perf restored and verified. Logs:
    `/tmp/bt-macro-playback.txt`, `/tmp/bt-macro-playback3.txt`.
- **Bluetooth keyboard input framing (verified live)**: Bluetooth LE HID keyboard
  collection reports standard key reports as **9 bytes** with report ID `0x01` first
  (`[01, 00, 00, 05, 00, 00, 00, 00, 00]` for B); dongle keyboard collection reports
  bare **8-byte** reports (`[00, 00, 05, 00, 00, 00, 00, 00]` for B). Both transports
  can also emit 20-byte vendor report `0x13` frames on the keyboard input collection;
  capture/decode helpers must ignore non-standard lengths/report IDs.
- **Foreground auto-rescan**: while the MCHOSE window is active, a background loop
  re-enumerates HID devices every 30 s. It updates the device list and only triggers a
  keyboard snapshot sync when the scanned device set/status changes, keeping the
  periodic check lightweight. Manual Rescan still scans and syncs; Sync Keyboard
  re-reads settings for the current device.
- **Bluetooth disabled transport gate**: when a Bluetooth G75 is present (or
  `MCHOSE_TRANSPORT` forces Bluetooth), `open_receiver()` /
  `open_receiver_keyboard_inputs()` return `BLUETOOTH_DISABLED_MESSAGE`; a dongle left
  plugged in while the keyboard is in Bluetooth mode is not queried. The UI keeps the
  Bluetooth device visible with a clear disabled notice and short-circuits sync/actions.
  `read_control_state` still detects Bluetooth via `is_bluetooth_device()` for the
  legacy snapshot flag.

### Multi-model registry and 2026-12-19 changes (schema-derived, unverified for non-G75 Pro)

- **Registry and generation:** `src/model.rs` plus generated `src/model_data.rs` contain 18 `ModelSpec`
  entries generated by `scripts/generate_models.py` from `assets/models.json` (vendored
  MchoseHub schema) and `assets/wireless_signatures.json` (18 signatures). Only
  `G75_Pro` has `verified: true`. `model::active()` falls back to G75 Pro;
  `active_is_detected()` distinguishes a live signature/product-string match from the
  fallback.
- **Detection:** wired open matches the HID product string against registered ids
  (unmatched or generic strings → G75 Pro fallback, `detected = false`). Receiver wake
  reads signature command `0x05` and applies the 6-byte prefix
  (`resolve_wireless_model`); unknown signatures fall back to G75 Pro with
  `detected = false`. `--probe-receiver-link` / `--probe-receiver-signature` report the
  resolved model and verification status; discovery's receiver status shows the model
  name when detected.
- **Per-model protocol differences:** `report_id` (`0x06` vs `0x09`), `custom_light_mode`
  (`21` vs `19`), `mac_switch_on` (`2` vs `1`), `key_records` (`96`/`102`/`103`/`113`/
  `126`), `key_wire_len` (table + `space15` + `5a a5`, ≤512), `light_len` (`490`/`483`),
  `rgb_len` (378), `led_count` (126), per-model `effect_slots` / `color_slots`,
  `perf_*` offsets, optional `perf_polling` and Z75-family `perf_mode`. Group-B models
  (`G87_V2`, `G98_Pro`, `G98_V2`, `UT98`, `Z75`, `Z75S`) use report `0x09`, 483-byte
  lighting colors, custom mode `19`, `perf_*` offsets 2/32/33/11/9/4 and no polling
  selector.
- **Services:** wired (`services/keyboard.rs`, `protocol/keyboard.rs`) and wireless
  (`services/receiver.rs`) paths resolve `model::active()` and use its lengths/offsets
  rather than G75 Pro constants. Write readback/rollback and receiver ACK/settle remain
  in place; wired throttle stays ≥1.2 s.
- **`macSwitch` handling and rollback:** `macSwitch` is `model.perf_mac_switch` (27 on
  most models, 4 on group B). `set_key_mapping` (wired and receiver) and
  `write_macros_and_assign` (wired and receiver) force it to `0` where applicable and
  now restore the original key layer on a mode-switch/verify failure with verification;
  `write_macros_and_assign` also rolls back the macro table and performance block.
- **Wired macro upload (C-1 fail-closed):** it requires a stable read of the existing
  table through M HUB's `0x82` getMacro header before writing, merges drafts, verifies
  readback through the same read, captures key-layer/performance blocks, and rolls back
  and verifies each touched block on failure. If `0x82` is not answered, it refuses to
  write because there is no restorable baseline. Still unverified physically on G75 Pro.
- **Key-layer restore (M-4 changed):** the Keys page restores layer 0 and layer 1 from
  the active model's generated `default_code` / `default_fn_code` and labels layer 2
  "Clear Fn2 Layer" (clears it). Defaults are schema-derived for non-G75 models; the
  G75 Pro labels/modifiers come from the parsed `G75_PRO_KEYS` block.
- **UI:** uses `model::active().display_name` / `.layout` for the header, keyboard
  canvas, key mapping, performance modes and an unverified notice on Overview when
  `!verified`. No non-G75 model has been physically tested.

### Resolved investigation notes

- **Root cause of earlier wireless remap/macro failures:** G75 Pro firmware ignores
  Layer 0 custom bindings and macros while `macSwitch` (`perf[27]`) is non-zero; captured
  devices were in Mac mode (`macSwitch = 2`). Forcing `perf[27] = 0` (Windows/Custom
  mode) and verifying the write makes remaps and macro playback take effect physically
  on both dongle and Bluetooth. Production `set_key_mapping` (receiver and wired) and
  `write_macros_and_assign` (receiver) already force `macSwitch = 0`. Note that a
  non-zero `macSwitch` (Mac mode) intentionally disables Layer 0 custom bindings until
  Windows/Custom mode is active.
- **Earlier failure logs:** `/tmp/mchose-receiver-slot-test.txt` and older macro logs
  recorded failures from before the corrected guarded sequence (verified `macSwitch=0`,
  settled readback, fresh-handle check, proper input-report parsing). Those old conclusions
  are superseded by the verified results above; do not cite them as current status.
- **Input-capture sleep caveat:** Bluetooth (and occasionally wireless dongle) keyboards
  sleep quickly. Pressing a key to wake the keyboard may type/play normally to macOS
  while an already-open hidapi keyboard handle misses that first report; several macro
  runs reported `captured 0 non-empty report(s)` even though the user saw `b` and one
  earlier Bluetooth run captured usage `0x05`. For clean HID capture, wake with Space,
  wait 1–2 s, then press the test key while capture is open. User-visible output in a
  fresh text field plus at least one HID-captured run is the accepted evidence.

### Still unverified / known limitations

1. **Non-G75 Pro models (17 entries) are schema-derived only:** no physical hardware
   test has been run for any of them (wired or wireless). Their layouts, block
   lengths, offsets, defaults and signatures come from the vendored
   `models.json` / `wireless_signatures.json` schema; treat as
   implemented-but-unverified and label them so.
   Verify one model at a time with guarded tests before claiming support.
2. **Wired key remap and wired macro behavior** have not been physically verified end to
   end on this G75 Pro (only wired reads, brightness, and single-LED RGB were physically
   tested).
3. **Wired macro upload is fail-closed but physically unverified:** it requires the M HUB
   `0x82` getMacro read before writing, merges drafts, verifies readback through the same
   read, and rolls back/verifies macro/key/performance blocks on failure. If the firmware
   does not answer `0x82`, it refuses to overwrite the macro table because no restorable
   baseline can be captured. Do not present wired macros as
   verified.
4. **Bluetooth LE is temporarily disabled** (see §1/§8): read replies drop most
   packets, so syncs are slow/unreliable and can lag typing. Do not re-enable without a
   verified low-interference read strategy.
5. **Per-key RGB key↔LED mapping** is still unverified; the
   126-LED table is written directly and should not be assumed to align with key-layer
   slots (which vary 96–126 records per model).
6. **Onboard profiles, profile switch key, factory reset, firmware info/update:** no
   verified G75 Pro command path; Profiles page is local-only by design.
7. **Model detection ambiguity:** wired identification depends on the product string
   and falls back to G75 Pro; a non-G75 model whose wired product string is generic
   would be treated as G75 Pro (`detected = false`). Wireless detection depends on a
   successful `0x05` signature read while awake. Model-specific operations before
   detection (or after an unmatched signature) use the G75 Pro profile.
8. **Windows/Linux runtime boundary:** Windows ARM64 was validated inside a Windows 11
   ARM64 VM with a passed-through 2.4 GHz dongle (see below); x86_64 Windows runtime,
   physical Windows machines, wired/Bluetooth on Windows, and the latest Device
   overview card visual recheck remain unverified. Linux runtime is unverified.

### Current live testing notes (as of 2026-12-25)

- **Windows 11 ARM64 VM validation (2026-12-25, physical G75 Pro 2.4 GHz dongle
  passed through):** cross-built native ARM64 release binary (static MSVC CRT, GUI
  subsystem) and Inno Setup 6.7.4 installer installed, hash-verified, listed the
  receiver via `--list-devices`, uninstalled cleanly; interactive
  `--probe-receiver-link` resolved G75 Pro from signature `0x05` and read battery
  `[64, 01]` + 128-byte performance 10/10 packets after replacing Windows-native
  `send_output_report` with `HidDevice::write` (`src/device/receiver.rs`);
  GUI launched without console and showed synced G75 Pro over 2.4 GHz.
- **Windows GUI active-device selection fix:** `select_active_device` uses wired →
  Bluetooth-disabled → 2.4 GHz receiver → first unmatched HID precedence, matching
  service routing so VMware virtual HID devices do not shadow the MCHOSE receiver in
  the Device overview. Unit-tested; latest card rendering not yet re-captured.
- **No non-G75 model has been live-tested in this repository.** The 18-model work is
  derived from reference schema plus code refactor; live evidence remains G75 Pro only
  (wired probe/brightness/RGB; dongle reads/remap/macro playback; historical
  Bluetooth LE results before disablement).
- Historical transports were exercised on 2026-12-18: keyboard switched between
  2.4 GHz dongle (`41E4:2001`) and Bluetooth LE (`3554:FA07`, `MCHOSE G75 5.0`). Use
  `MCHOSE_TRANSPORT=receiver` or `MCHOSE_TRANSPORT=bluetooth` to force a transport when
  both are enumerated (dongle stays plugged in while keyboard is in Bluetooth mode).
- Bluetooth configuration/sync is disabled at the device-open gate; UI shows the
  disabled notice on Overview, sidebar, and header chip. `MCHOSE_TRANSPORT` override and
  wireless diagnostics remain for the 2.4 GHz dongle path (forced Bluetooth returns the
  disabled message).
- Regenerate with `python3 scripts/generate_models.py` after changing `assets/models.json`
  or `assets/wireless_signatures.json`; never hand-edit `src/model_data.rs`.
- Base commit at last docs update: `b7c705b` (“Disable unreliable Bluetooth mode with
  clear UI notice”) plus the in-progress multi-model changes (see `git status`).
- Rebuild/sign `dist/MCHOSE Control.app` after code/doc changes; verify codesign.

### Suggested follow-up checks (optional)

1. Verify wired Layer 0 remap + macro behavior with a guarded cable-connected test
   (including whether the wired `0x82` getMacro read answers on G75 Pro; the current
   path refuses macro writes if it does not); confirm C-1 is fully covered or keep the
   experimental label.
2. Live-verify non-G75 models one by one: first confirm wired product-string vs
   wireless-signature resolution, then guarded readback/restore tests per model class
   (group-B report `0x09`/483-byte lighting; Z75-family `perf_mode`; non-96 record
   key tables).
3. Establish key↔LED mapping for per-key RGB (M-1).
4. If Bluetooth is revisited, investigate why BLE notifications are dropped at the
   device/OS boundary and design a reliable, low-interference read strategy.

## 9. Safety invariants and protocol gotchas

- Serialize device transactions with the existing `Mutex`es (`DEVICE_TRANSACTION` in
  wired service, `RECEIVER_TRANSACTION` in receiver service); do not introduce concurrent
  device writes from UI threads. All hardware HID work runs off the render thread.
- Always capture originals before writes and verify readback; restoration must itself be
  read back and verified. On rollback failure, report it loudly instead of claiming
  restored.
- Wireless writes stop/rollback on first ACK/verify failure. Write throttle on wired is
  ≥1.2 s; reference uses ≥1.5 s between sections. Receiver ACK is per packet and does not
  guarantee commit; allow settle/readback retries.
- **Never assume keyboard input reports are 8 bytes.** 2.4 GHz dongle keyboard
  collections deliver standard reports as 8 bytes (`[modifier, 0, key1..key6]`);
  Bluetooth LE keyboard collections deliver the same report as 9 bytes prefixed with
  report ID `0x01` (`[01, modifier, 0, key1..key6]`). Both collections can also emit
  20-byte vendor report `0x13` packets on the keyboard interface. `standard_keyboard_report()`
  accepts only the 8-byte and 9-byte-`0x01` shapes; capture/decode helpers must ignore
  other shapes before slicing/decoding.
- `keyboard_report_usages()` decodes the standard boot report after stripping any
  Bluetooth report-ID prefix: byte 0 = modifier bits (sets usages `0xE0..0xE7`), bytes
  2..8 = HID usages filtered to `0x04..=0xE7`.
- Bluetooth keyboards sleep quickly; wake them with a key press before opening capture
  handles or keep a capture window open across wake (first report after sleep may not
  reach an already-open hidapi handle).
- Wireless parser uses low nibble of reply byte 3 as payload length and high nibble as
  layer/page metadata. Check `expected_nibble` filtering and checksum when changing read
  paths.
- Parser `parse_packet_any` accepts both replies with/without report-ID prefix and
  validates checksums; preserve both formats for dongle/BLE quirks.
- **Bluetooth is disabled at the device-open gate.** Do not bypass
  `open_receiver()`/`open_receiver_keyboard_inputs()` or re-enable BLE opens without
  solving dropped BLE notifications and verifying live reads plus typing responsiveness.
  The legacy BLE read loop floods requests (~15 ms) and was the source of input lag.
- Don’t write to unknown/unsupported commands or send wired `0x4D` commands over the
  wireless interface. Don’t apply wired K99 commands to receiver.
- Don’t confuse key-layer slot indices (96–126 records depending on model) with per-key
  RGB LED indices (126 LEDs).
- UI calls hardware only through `Dashboard::run_control_action` / service functions;
  keep action refresh/state and queued/running state race-safe.
- **`macSwitch` (`model.perf_mac_switch`: 27 on most models, 4 on group B) gates Layer 0
  custom bindings/macros.** Verified live on G75 Pro: `macSwitch = 2` (Mac mode) ignores
  Layer 0 remaps and macros; `0` (Windows/Custom mode) activates them. Production
  `set_key_mapping` (wireless and wired) and receiver/wired `write_macros_and_assign`
  force `macSwitch = 0`. Do not assume a remap or macro will fire physically while
  `macSwitch` is non-zero. Keep the write + mode switch in the verified
  transaction/rollback path; on mode-switch failure the original key layer is restored
  and rollback failures are reported loudly.
- `README.md`, `src/protocol/receiver.rs` comments, and `research/macro-profile-support.md`
  were updated to reflect the verified 2026-12-18 wireless remap/macro results. Keep
  them consistent with repeated live evidence rather than older failure logs.

## 10. Known gaps

Current high-level gaps:

- Onboard keyboard profiles, profile switch key, whole-device factory reset, firmware
  info/update: no known G75 Pro command path; profiles page is local-only by design.
- **Non-G75 models (17 entries) are unverified:** code paths are model-aware but only
  G75 Pro has live hardware evidence. Keep schema-derived labels on these models.
- **Wired macro upload is fail-closed and physically unverified:** wired
  `write_macros_and_assign` requires a stable read of the existing macro table through
  the M HUB `0x82` getMacro header before writing, merges drafts, verifies readback
  through the same read, captures the key layer and performance block, and rolls back
  and verifies macro/key/performance blocks on failure. If `0x82` is unanswered it
  refuses to overwrite the table because no restorable baseline exists. Wired key
  remaps and macros have not been physically verified end to end on G75 Pro.
- **Transactional pair rollback is implemented:** wired and wireless `set_key_mapping`
  restore the original key layer if forcing `macSwitch = 0` fails; receiver
  `write_macros_and_assign` rolls back macro table, key layer and performance block.
  Re-verify on hardware after changing these paths.
- Per-key RGB key↔LED mapping unverified (M-1): UI uses key-layer slot numbers as LED
  indices; 126 LEDs vs 96–126 key records.
- **Music Sync:** wired G75 Pro only, streaming over the live-verified `0x08` overlay at
  ~25 fps with system-output audio capture (macOS runtime verified; other OS runtimes
  unverified). Refused on non-G75 models until their own `0x08` behavior is physically
  verified. Never use `0x06` RGB streaming; it blanks the LEDs for ~0.2–0.3 s (see §1).
  A single-LED white-dot test lit two physical keys, so audio-reactive output is visible
  but exact per-key spatial mapping of the 126 LED indices remains unverified. A
  user-supplied recording during Old Town Road (2026-12-29) confirmed the column bars
  are visibly working on the physical keyboard; the refined per-band AGC/dynamics
  renderer and palette options are unit-tested (layout, gap columns, gradients/palettes,
  sensitivity, brightness, silence, band peak/release) but the refined dynamics and
  alternate palettes have not yet been confirmed visually on hardware.
- Layer restore uses generated per-model defaults: Layer 0 `default_code`, Layer 1
  `default_fn_code`, and Layer 2 is explicitly “Clear Fn2 Layer” (clears it).
- Wired device selection uses the shared `258A:010C` ID plus best-effort product-string
  match; unmatched/generic strings fall back to G75 Pro (`detected = false`).
- Bluetooth LE configuration/sync is disabled at the device-open gate due to dropped
  BLE packet deliveries and input-lag risk.
- Test coverage is small but growing: registry/layout invariants, G75 Pro and group-B
  profile invariants, signature/product-string matching, key-write payload layout,
  protocol framing/checksum, keyboard report shapes, and macro delay handling. Use
  `cargo test` as the source of truth for the current count.

## 11. Live artifacts / useful temp files

- `/tmp/mchose-receiver-link-read.txt`, `/tmp/mchose-receiver-state-read.txt` — latest
  wireless state reads (dongle/Bluetooth).
- `/tmp/mchose-receiver-keymap-read.txt`, `/tmp/mchose-receiver-macro-read.txt` — latest
  wireless key-layer and macro-table reads.
- `/tmp/mchose-receiver-key-batch.txt`, `/tmp/mchose-receiver-key-capture.txt` — observed
  physical key usages from receiver keyboard input.
- `/tmp/bt-slot-test3.txt` — verified Bluetooth A→B remap capture (HID usage `0x05`) and
  restore verification.
- `/tmp/bt-macro-playback.txt`, `/tmp/bt-macro-playback3.txt` — Bluetooth macro playback
  runs (first: captured `0x05`; third: user confirmed `b` in fresh field).
- `/tmp/bt-rgb-visible.txt`, `/tmp/bt-light-visible-out3.txt` — Bluetooth visible lighting
  and RGB write tests.
- `/tmp/dongle-slot-test.txt` — verified 2.4 GHz dongle A→B remap capture (HID `0x05`)
  and restore verification.
- `/tmp/dongle-macro-playback.txt` — 2.4 GHz dongle macro playback run (user confirmed
  `b`; capture handle missed after sleep; restored/verified).
- `/tmp/mchose-control-probe-result.txt`, `/tmp/mchose-control-brightness-test.txt`,
  `/tmp/mchose-control-rgb-test.txt` — wired probe/test outputs.
- `/tmp/mchosehub2/...` — temporary downloaded MchoseHub C#/Swift reference sources and
  `models.json` (may need recreation if missing).
- `research/macro-profile-support.md` — full experiment chronology and observed slot
  maps/caveats, including the 2026-12-18 resolution.

## 12. Quick orientation for a new agent

1. Read this file, `research/macro-profile-support.md`,
   `research/multi-model-support.md`, and `DESIGN_GUIDE.md`.
2. Check `git status` and `git diff` before editing; `src/device/receiver.rs` and
   `src/services/receiver.rs` contain wireless diagnostics/test harnesses and transport
   fixes.
3. For model work, inspect `src/model.rs`, generated `src/model_data.rs`,
   `scripts/generate_models.py`, `assets/models.json`, and
   `assets/wireless_signatures.json`; never hand-edit `src/model_data.rs`. Keep
   `G75_PRO_KEYS` in `src/ui/keyboard_layout.rs` intact for the generator.
4. If working on wireless remap/macros, inspect `services/receiver.rs`
   (`write_macros_and_assign`, `set_key_mapping`, `test_macro_playback`,
   `test_receiver_key_slot`, `key_write_payload`, `read_key_layer_table`,
   `write_receiver_packets`, `standard_keyboard_report`, `apply_mac_layout_blocks`) and
   `protocol/receiver.rs` (`write_packets`, request/parser), plus reference
   `Wireless.swift`/`Profile.swift` behavior in §7.1.
5. Remember `macSwitch = 0` is required for Layer 0 remaps/macros to execute physically.
   Keep writes transactional with readback/rollback; test with the user physically
   present, rebuild/sign the app bundle, update docs, run clippy/tests, and commit
   (never commit `/tmp` logs). Do not claim support for non-G75 Pro models without live
   verification.
