# MCHOSE Control — Project Handbook for AI Agents

> Last updated: 2026-12-18
>
> This file is the A-to-Z handoff for anyone (human or AI) continuing work on this
> repository. Read it before changing protocol code, hardware-test code, or the UI.
> Keep it updated when a hardware fact, support boundary, or work-in-progress finding
> changes.

## 1. What this project is

`mchose-control` is a native Rust + GPUI desktop application for configuring the
**MCHOSE G75 Pro** keyboard on macOS (source is structured to compile on macOS,
Windows, and Linux, but only macOS has been verified locally).

Transports supported:

| Transport | USB / BLE identity | Notes |
| --- | --- | --- |
| USB-C wired | `258A:010C`, vendor usage page `FF00` | Shared USB ID; model identity is inferred, not proven. All service calls dispatch here whenever `has_wired_device()` is true. |
| 2.4 GHz dongle | `41E4:2001`, vendor usage page `FF02`, usage `0002` | Product strings in the wild: `Compx / MCHOSE 2.4G Wireless / 41E4:2001`. |
| Bluetooth LE | `3554:FA07`, vendor usage page `FF02`, usage `0002` | Product string observed/documented as `MCHOSE G75 5.0`. **Configuration/sync temporarily disabled (2026-12-18)**: BLE vendor reads drop most packets, so the app shows a disabled notice and refuses Bluetooth operations; use 2.4 GHz or USB-C. Detection/list still works. |

Core features implemented: device discovery, snapshot/readout, performance settings,
lighting effects/brightness/speed/colors, per-key RGB, three key layers and remapping,
local macros and receiver macro upload/assignment, local profile snapshots, guarded
diagnostic CLI tests, and a native macOS app bundle.

### Current status: Bluetooth disabled; 2.4 GHz and wired active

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

**Resolved 2026-12-18 (earlier, before Bluetooth was disabled):** guarded reversible hardware tests on the physical G75 Pro
confirmed that Layer 0 remaps and macro assignment/playback work over **both the 2.4 GHz
dongle and Bluetooth LE** once performance byte `macSwitch` (`perf[27]`) is `0`
(Windows/Custom mode). While `macSwitch` is non-zero (for example `2` = Mac mode), the
firmware ignores Layer 0 custom bindings and macros. Verified over Bluetooth: remap
A→B (HID usage `0x05` captured), macro playback (probe macro typed `b` in a fresh text
field), lighting-effect change, per-key RGB change, and all reads. Verified over the
2.4 GHz dongle: remap A→B (HID usage `0x05` captured) and macro playback (probe macro
typed `b`). Every write test restored and verified the original blocks. See §8.

**Remaining focus:** keep wired-macro/remap verification boundaries accurate; Bluetooth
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
- **Docs must not overclaim.** Several existing docs/comments contain contradictory
  claims about macro playback and `macSwitch`; see §8 and §10. Trust repeated live
  hardware evidence over comments.

## 3. Commands, build, and CLI diagnostics

### Build and test

```sh
cargo test
cargo clippy
cargo run                       # launch app
./scripts/bundle-macos.sh       # cargo build --release, populate dist/MCHOSE Control.app, codesign
codesign --verify --deep --strict "dist/MCHOSE Control.app"
```

`scripts/bundle-macos.sh`:

- Builds `target/release/mchose-control`.
- Copies the binary, `assets/AppIcon.icns`, and `assets/logo.png` into
  `dist/MCHOSE Control.app/Contents/{MacOS,Resources}`.
- Writes `Info.plist` (`dev.local.mchose-control`, version `1.0.0`).
- Signs with the first available local `Apple Development` identity, else ad-hoc. A
  stable signing identity is important so macOS preserves Input Monitoring permission.

On macOS, HID vendor access requires **System Settings → Privacy & Security → Input
Monitoring** permission for MCHOSE Control. If access is denied, remove/re-add the app
for that permission.

### CLI flags (`src/app.rs`)

Each flag runs a headless diagnostic and writes a result file under `/tmp`.

| Flag | Purpose | Output |
| --- | --- | --- |
| `--list-devices` | Enumerate external HID devices and matched transport status | stdout |
| `--probe-wired` | Read-only wired probe of battery, performance, lighting colors, 3 key layers, RGB | `/tmp/mchose-control-probe-result.txt` |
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
| `src/device/mod.rs` | Re-exports device helpers. |
| `src/device/transport.rs` | Wired device detection/open (`258A:010C`, `FF00`). |
| `src/device/receiver.rs` | Dongle discovery/open (`41E4:2001`, `FF02:0002`) and keyboard input collections (`0001:0006`); current `MCHOSE_TRANSPORT` override. |
| `src/device/bluetooth.rs` | BLE discovery/open (`3554:FA07`, `FF02:0002`) and keyboard inputs. |
| `src/device/discovery.rs` | Device summaries for UI/`--list-devices`; matches known IDs and reports permission/transport status. |
| `src/protocol/mod.rs` | Exports protocol helpers. |
| `src/protocol/keyboard.rs` | Wired `0x06` 519-byte feature-report reads/writes, block headers, throttle, macro chunks. |
| `src/protocol/receiver.rs` | Wireless/BLE 19-byte report `0x13` framing, checksum, read requests, write packet builder, parser, macro key-record codec. |
| `src/protocol/macro_table.rs` | 512-byte macro-table encode/decode (directory + names + 4-byte events). |
| `src/protocol/mhub.rs` | Separate M HUB Qhw channel report `0x4D` probe helpers. |
| `src/services/keyboard.rs` | Wired + shared service: snapshot creation, validation, wired read/write blocks, performance/lighting/RGB/key/profile/macro operations, wired guarded CLI tests, dispatch to receiver path when no wired device. |
| `src/services/receiver.rs` | All wireless (dongle + BLE) operations: reads/writes/transactions, macro assignment, profile apply, key-layer reads, capture and temporary test harnesses. |
| `src/services/local_library.rs` | Local `library.json` persistence (macros + profile snapshots) per platform config dir. |
| `src/services/mod.rs` | Service exports. |
| `src/ui/mod.rs` | Dashboard shell, page routing, sync/action state, sidebar/header/footer, macOS menus. |
| `src/ui/components.rs` | Shared cards/buttons/notices/keyboard canvas helpers, control action runner. |
| `src/ui/theme.rs` | All color tokens (do not hardcode colors in pages). |
| `src/ui/keyboard_layout.rs` | G75 Pro physical key layout, key/LED/slot mapping data, key-action catalogs and code decoding. |
| `src/ui/pages/overview.rs` | Device page: identity, transport, battery, quick actions/current settings. |
| `src/ui/pages/keys.rs` | Key Mapping: 3 layers, key canvas, action pickers, Mac layout presets, restore controls. |
| `src/ui/pages/lighting.rs` | Effects, brightness/speed, color mode/color swatches, per-key RGB editor. |
| `src/ui/pages/macros.rs` | Local macro list/editor and wireless save/assign workflow. |
| `src/ui/pages/performance.rs` | Polling, latency, Win lock, Mac/Windows mode, sleep, maintenance. |
| `src/ui/pages/profiles.rs` | Local profile save/apply/duplicate/delete. |
| `scripts/bundle-macos.sh` | macOS release bundle + codesign. |
| `scripts/make-logo.swift` | Logo generator (historical). |
| `assets/` | App icon and logo. |
| `dist/MCHOSE Control.app` | Built/signed app bundle (needs rebuilding after code changes). |
| `research/` | Evidence, protocol assessments, third-party reference clones/submodules/extracts (many large files gitignored/untracked). |
| `research/macro-profile-support.md` | Running experiment log for G75 Pro wireless macro/key experiments. |
| `research/assessment.md` | Protocol/model assessment and evidence boundary. |
| `FEATURE_PARITY.md` | Feature-by-feature parity audit vs M HUB evidence, with gaps/plans. |
| `BUG_AUDIT.md` | Source audit with safety/bug findings (some already fixed since it was written; verify against current code). |
| `DESIGN_GUIDE.md` | UI design system and page rules. |

## 5. Device selection and transport behavior

Wired takes precedence at the service layer:

- `KeyboardService` methods check `has_wired_device()` and route to wired
  `services/keyboard.rs` implementations; otherwise they call `services/receiver.rs`.
- `has_wired_device()` only checks for a HID interface with `258A:010C`, usage page
  `FF00`.
- `open_wired_device()` requires exactly one matching collection (returns an error if
  none/multiple). Note: the wired ID is shared by other keyboards; model identity is not
  verified from descriptors (see `FEATURE_PARITY.md`, `BUG_AUDIT.md` M-11).

Wireless selection (`device/receiver.rs`):

1. If `MCHOSE_TRANSPORT` forces Bluetooth, or not forced to receiver and
   `has_bluetooth_device()` is true (any `3554:FA07` interface present), return
   `BLUETOOTH_DISABLED_MESSAGE`; Bluetooth configuration/sync is temporarily disabled.
2. Otherwise open the single dongle interface matching `41E4:2001`, usage page `FF02`.
3. If multiple vendor interfaces match, the app refuses to guess.
4. `open_receiver_keyboard_inputs()` uses the same Bluetooth-disabled gate.

Keyboard input capture (`open_receiver_keyboard_inputs`) opens all interfaces matching
the transport’s vendor/product and usage page `0001`, usage `0006` (standard keyboard
collection). On the dongle, macOS can expose keyboard collections on interfaces 0 and 1;
capture loops over all of them and decodes only standard 8-byte boot-style reports.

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
this G75 Pro).

- Feature report ID: `0x06`.
- Payload is 519 bytes, sent as a 520-byte report with report ID prefix (padding zeros
  after payload).
- Read request: 7-byte header + zero padding. Wait ~160 ms, then `get_feature_report`
  (520 bytes), require echo of the 7-byte header, reject stale replies whose data starts
  with the request’s first 4 bytes, and require two matching stable reads.
- Writes are throttled to at least **1.2 s** between config payloads, matching the
  community warning that faster consecutive writes may stall the channel.
- Wired writes are followed by full-block readback and rollback verification in
  `services/keyboard.rs` (`modify_verified_block` and friends).

Observed/used read/write block headers and sizes:

| Section | Read header (7 B) | Write command/header | Data length |
| --- | --- | --- | --- |
| Battery | `87 00 00 01 00 02 00` | none | 2 B |
| Performance | `84 00 00 01 00 80 00` | command `0x04` + `00 00 01 00 80 00` | 128 B |
| Lighting colors | `8a 00 00 01 00 00 02` | command `0x0a` + header | 490 B (+ tail/padding as built in `send_lighting_block`) |
| Per-key RGB | `86 00 00 01 00 7a 01` | command `0x06` + `00 00 01 00 80 01` | 378 B |
| Key layer 0 | `83 00 00 01 00 f8 01` | command `0x03`, layer `0` + `00 01 00 f8 01` | 452 B |
| Key layer 1 | `83 01 00 01 00 f8 01` | command `0x03`, layer `1` | 452 B |
| Key layer 2 | `83 02 00 01 00 f8 01` | command `0x03`, layer `2` | 452 B |
| Macro upload | (no verified wired read) | command `0x05`, 512-byte chunks with index/length header | arbitrary ≤512 per chunk, payload zero-padded to 512 |

Wired macro upload currently builds a table from local drafts only, has no verified
readback/rollback, and is not a safe way to preserve existing macros (see
`BUG_AUDIT.md` C-1). Treat wired macros as experimental/incomplete until fixed.

The separate M HUB Qhw channel uses report ID `0x4D` (31-byte frames, 16-bit commands,
XOR checksum) via `protocol/mhub.rs`. The attached wired G75 Pro descriptor does not
advertise output report `0x4D`; write/read probes fail there. Do not confuse this with
the verified `0x06` feature-report protocol.

### 6.2 Wireless — 2.4 GHz dongle and BLE (`FF02:0002`)

Both transports speak the same vendor protocol observed via `MchoseBar` on a G75 Pro
dongle and implemented in `protocol/receiver.rs` / `services/receiver.rs`.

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

Observed/supported wireless data payloads:

- **Performance block — 128 bytes** (`0x44` read / `0x04` write):
  - `perf[1]`: polling rate index (1=250 Hz, 2=500 Hz, 3=1000 Hz)
  - `perf[3]`: latency mode (0 speed/low-latency, 2 standard)
  - `perf[9]`: custom lighting flag (1 = Custom effect)
  - `perf[10]`: lighting effect mode (0..21; 21 = custom per-key)
  - `perf[15]`: Win key lock (0/1)
  - `perf[24]`: sleep timeout = minutes × 2, 0 = never
  - `perf[27]`: `macSwitch` — reference uses `2` = Mac mode, `0` = Windows mode
  - `perf[28]`: winKeySwitch? (depending on model fields; see existing UI**
    snapshot code / performance page for exact in-app meanings)
  - Lighting per-effect slots start around `perf[58]`; each slot has brightness byte
    then packed `speed << 4 | multiColor` (multi value 7 means multi-color). Use
    `light_slot()` / `validate_performance_block()` in `services/keyboard.rs` rather
    than recomputing.
  - `perf[58]`: brightness first slot (observed verified on wired steady mode)
  - `perf[126..128]`: fixed signature `[0x5a, 0xa5]`. Validation rejects blocks
    without this signature.
  - On the live dongle `--probe-receiver-link`, `perf[27]` was observed as `0x02`.
- **Lighting colors — 490 bytes** (`0x49` read / `0x09` write):
  - 21-byte stride per lighting effect slot; RGB color in first 3 bytes of each
    color-capable effect slot. Use `color_offset(mode)` in `services/keyboard.rs`.
- **Per-key RGB — 378 bytes** (`0x42` read / `0x02` write):
  - Three channel planes of 126 LEDs each: R[0..126], G[0..126], B[0..126] (depending on
    channel order as coded in `protocol/keyboard.rs`/receiver RGB helpers). Treat
    126-LED index space as distinct from the 96/113 key-layer record slots; no verified
    key↔LED index mapping exists yet (this is a known gap in `BUG_AUDIT.md` M-1).
- **Key layer read — 504 bytes** (`0x41` read):
  - 36 packets × 14 bytes = 504 bytes.
  - First 384 bytes = 96 four-byte key records in G75 Pro layout order (82 physical keys
    plus spacing/reserved slots; reference schema `keyList` has 96 entries).
  - Bytes 384..504 observed all zero on the live G75 Pro, except current code’s legacy
    “113-slot” view treats first 452 bytes as key data and remaining 52 as reserved
    tail. Be careful: the actual wire write payload is built as 512 bytes
    (see next bullet), not 504.
  - Observed default mapping: Layer 0 has 83 populated records; Layer 1 has 32 populated
    (Fn media/function layer); Layer 2 empty. HID A usage `0x04` lives at raw slot 9 on
    Layer 0. Record slot order matches the G75 Pro `keyList` order for all observed
    keys (A=9, B=34, Z=10, Q=8, Space=35, etc.; full map in
    `research/macro-profile-support.md`).
- **Key layer write — 512 bytes** (`0x01` write):
  - Wire data = **384 bytes key table (96 × 4)** + **126 bytes `space15` (zeros)** +
    **2 bytes `fix` = `[0x5a, 0xa5]`** = 512 bytes.
  - `key_write_payload()` in `services/receiver.rs` currently builds 512 bytes as
    `entries[..452] + 58 zero bytes + [5a, a5]`, which is byte-identical to the reference
    layout as long as bytes 384..452 are the all-zero spacing area (they are on the live
    G75 Pro). If you alter key-record handling, preserve this exact 512-byte wire
    layout.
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
  reads the existing macro table and performance block, decodes existing macros, merges
  drafts by name, writes and reads back the 512-byte table, updates the selected key
  layer record, writes/reads it back, then forces `perf[27] = 0` if non-zero, and
  restores all touched blocks in reverse on failure with verification.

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
  all silent), so wake the keyboard first. A possible model-identity probe for the
  wireless transports; not yet wired into discovery/UI.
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

1. **Wired key remap and wired macro behavior** have not been physically verified end to
   end on this G75 Pro (only wired reads, brightness, and single-LED RGB were physically
   tested).
2. **Wired macro upload remains unsafe as written:** it overwrites with local drafts only
   (no device macro-table merge/readback/rollback); see `BUG_AUDIT.md` C-1. Do not
   present it as verified.
3. **Bluetooth LE is temporarily disabled** (see §1/§8): read replies drop most
   packets, so syncs are slow/unreliable and can lag typing. Do not re-enable without a
   verified low-interference read strategy.
4. **Per-key RGB key↔LED mapping** is still unverified (see `BUG_AUDIT.md` M-1); the
   126-LED table is written directly and should not be assumed to align with key-layer
   slots.
5. **Onboard profiles, profile switch key, factory reset, firmware info/update:** no
   verified G75 Pro command path; Profiles page is local-only by design.

### Current live testing notes (as of 2026-12-18)

- Both transports were exercised live today: keyboard switched between 2.4 GHz dongle
  (`41E4:2001`) and Bluetooth LE (`3554:FA07`, `MCHOSE G75 5.0`). Use
  `MCHOSE_TRANSPORT=receiver` or `MCHOSE_TRANSPORT=bluetooth` to force a transport when
  both are enumerated (dongle stays plugged in while keyboard is in Bluetooth mode).
- Bluetooth configuration/sync is disabled at the device-open gate; UI shows the
  disabled notice on Overview, sidebar, and header chip. `MCHOSE_TRANSPORT` override and
  wireless diagnostics remain for the 2.4 GHz dongle path (forced Bluetooth returns the
  disabled message).
- Base commit at last docs update: `7fcb918` (“Add Bluetooth support and streamline the
  dashboard UI”).
- Rebuild/sign `dist/MCHOSE Control.app` after code/doc changes; verify codesign.

### Suggested follow-up checks (optional)

1. Verify wired Layer 0 remap + macro behavior with a guarded cable-connected test and
   fix wired macro upload safety (C-1).
2. Establish key↔LED mapping for per-key RGB (M-1).
3. If Bluetooth is revisited, investigate why BLE notifications are dropped at the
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
- Don’t confuse key-layer slot indices (96/113 records) with per-key RGB LED indices
  (126 LEDs) — see `BUG_AUDIT.md` M-1.
- UI calls hardware only through `Dashboard::run_control_action` / service functions;
  keep action refresh/state and queued/running state race-safe (see `BUG_AUDIT.md` H-3,
  M-10).
- **`macSwitch` (`perf[27]`) gates Layer 0 custom bindings/macros on G75 Pro.** Verified
  live: `macSwitch = 2` (Mac mode) ignores Layer 0 remaps and macros; `0`
  (Windows/Custom mode) activates them. Production `set_key_mapping` (wireless and wired)
  and receiver `write_macros_and_assign` force `macSwitch = 0`. Do not assume a remap or
  macro will fire physically while `macSwitch` is non-zero. Keep the write + mode switch
  in the verified transaction/rollback path; if the mode switch fails after a key write,
  restore the original key layer and report any rollback failure loudly.
- `README.md`, `src/protocol/receiver.rs` comments, and `research/macro-profile-support.md`
  were updated to reflect the verified 2026-12-18 wireless remap/macro results. Keep
  them consistent with repeated live evidence rather than older failure logs.

## 10. Known gaps / broader audit items

`FEATURE_PARITY.md` and `BUG_AUDIT.md` are historical audit snapshots; re-check current
code before acting on individual items. Current high-level gaps:

- Onboard keyboard profiles, profile switch key, whole-device factory reset, firmware
  info/update: no known G75 Pro command path; profiles page is local-only by design.
- **Wired macro upload is destructive/unverified (C-1)**: wired `write_macros_and_assign`
  overwrites with local drafts only, without reading/merging the device macro table or
  full readback/rollback. Wired key remaps and macros have not been physically verified
  end to end on this G75 Pro.
- **Transactional pair gap:** wired and wireless `set_key_mapping` verify the key write,
  then force `macSwitch = 0`; if the mode switch fails, the new key mapping is left
  applied (the failure is reported). Prefer restoring the original layer when touching
  this code.
- Per-key RGB key↔LED mapping unverified (M-1): UI uses key-layer slot numbers as LED
  indices.
- Fn/Fn2 “Restore factory defaults” zeroes layers because no defaults are known (M-4).
- Wired device selection trusts shared `258A:010C` ID without model verification (M-11).
- Bluetooth LE configuration/sync is temporarily disabled due to unreliable BLE packet
  delivery and input lag risk.
- Test coverage is still small (9 unit tests: framing/checksum/macro request, key-write
  payload layout, input report shapes, macro wait-step conversion).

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

1. Read this file, `research/macro-profile-support.md`, `FEATURE_PARITY.md`, and
   `DESIGN_GUIDE.md`.
2. Check `git status` and `git diff` before editing; `src/device/receiver.rs` and
   `src/services/receiver.rs` contain wireless diagnostics/test harnesses and transport
   fixes.
3. If working on wireless remap/macros, inspect `services/receiver.rs`
   (`write_macros_and_assign`, `set_key_mapping`, `test_macro_playback`,
   `test_receiver_key_slot`, `key_write_payload`, `read_key_layer_table`,
   `write_receiver_packets`, `standard_keyboard_report`, `apply_mac_layout_blocks`) and
   `protocol/receiver.rs` (`write_packets`, request/parser), plus reference
   `Wireless.swift`/`Profile.swift` behavior in §7.1.
4. Remember `macSwitch = 0` is required for Layer 0 remaps/macros to execute physically.
   Keep writes transactional with readback/rollback; test with the user physically
   present, rebuild/sign the app bundle, update docs, run clippy/tests, and commit
   (never commit `/tmp` logs).
