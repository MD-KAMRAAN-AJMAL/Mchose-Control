# M HUB Feature Parity Audit — MCHOSE G75 Pro

> **Later updates (2026-12-19) — supersede parts of this historical audit:**
> - **Multi-model registry:** the app now covers 18 MCHOSE models schematically via
>   `src/model.rs` + generated `src/model_data.rs` from `assets/models.json` and
>   `assets/wireless_signatures.json`. **Only G75 Pro is live-verified**; the other 17
>   models are schema-derived, carry `verified: false`, and are labeled unverified in the
>   UI. Model-specific report IDs, lengths, offsets, lighting tables, layouts, and
>   signatures come from the registry. The "multi-model support" row below (originally
>   out of scope) is superseded. See `AGENTS.md` and `research/multi-model-support.md`.
> - **Wireless remap/macro result resolved:** guarded reversible tests on 2026-12-18
>   confirmed physical Layer 0 remap (A→B) and macro playback on G75 Pro over the
>   2.4 GHz dongle once `macSwitch` (`perf[27]`) is set to `0`; the same was verified
>   over Bluetooth LE before Bluetooth mode was disabled. Earlier failure notes below
>   predate this root-cause fix. Bluetooth LE configuration/sync is now disabled at the
>   device-open gate due to dropped BLE notifications.
> - **Wired macro upload (C-1) is fail-closed:** wired `write_macros_and_assign`
>   requires a stable read of the existing macro table via the M HUB `0x82` getMacro
>   header before writing, merges drafts, verifies readback through the same read, and
>   rolls back and verifies macro/key/performance blocks on failure. If `0x82` is
>   unanswered it refuses to overwrite the table (no restorable baseline). Wired key
>   remap and wired macro behavior remain physically unverified on G75 Pro.
> - **Brightness range:** G75 Pro uses discrete `1–9` levels (live hardware,
>   `factory.json`, and MChoseBar all agree on `1..=9`), so writes on G75 Pro validate
>   `1..=9` and the UI shows `1–9` buttons / `X / 9` (other bytes display as raw values
>   so read validation stays `<=100`). Other unverified schema-derived models keep
>   MchoseHub's `0–100%` presets until their native step counts are tested live. Only
>   wired steady-mode brightness `2 → 3` is live-verified on G75 Pro.
> - **Transactional rollback added:** wired/wireless `set_key_mapping` restore the
>   original key layer if the `macSwitch = 0` write fails; receiver
>   `write_macros_and_assign` rolls back all touched blocks. Wired/wireless services now
>   resolve active-model lengths/offsets instead of G75 Pro constants; key-layer restore
>   uses generated per-model defaults (Layer 1 `default_fn_code`, Layer 2 clears). Most
>   "unverified" markers in this audit apply to G75 Pro wired writes unless noted, and
>   all apply to non-G75 Pro models. Verify against current code and `AGENTS.md` before
>   acting on individual rows/line references. Earlier audit references to
>   113-slot/452-byte key-layer blocks reflect an older G75 Pro reading; the current
>   generated schema has 96 key records (384-byte table) with a 126-byte tail and
>   512-byte wire payload, and runtime code uses `model.key_table_len` / related
>   generated values. Current service sleep validation accepts 0–30 minutes (UI presets
>   up to 30 min), wider than the historical 1–20 note.

Audited: 2026-12-17  
Target app: `/Users/ajju/Desktop/Projects/mchose-g75-control` (Rust/GPUI)  
Scope: every M HUB feature evidenced for the MCHOSE G75 Pro, compared with this app's wired USB-C (`258A:010C`, `FF00`) and 2.4 GHz receiver (`41E4:2001`, `FF02`) implementations.

## How to read this document

### Status legend

| Status | Meaning |
| --- | --- |
| **Implemented** | Code path exists and is complete for the evidenced requirement. |
| **Implemented ⚠** | Code path exists, but the write path (or its end-to-end physical effect) has **not** been behaviorally confirmed on G75 Pro hardware, or repository evidence contradicts itself. |
| **Partial** / **Partial ⚠** | Some of the feature exists; a concrete gap remains (described in the plan column). ⚠ = also unverified on hardware. |
| **Missing** | No code path exists. |
| **Not applicable to G75 Pro protocol** | Evidenced protocol/feature belongs to a different MCHOSE product class or a channel this keyboard does not expose. |

### Priority legend

| Priority | Meaning |
| --- | --- |
| **P0** | Clear, low-risk gap: UI honesty/safety, validation, rollback, or missing handling of already-read data. |
| **P1** | Guarded hardware verification of existing paths, correctness hardening, or a well-understood enhancement. |
| **P2** | Speculative, protocol-unknown, hardware-risky, editor-depth, or out-of-scope work. |
| **N/A** | Not planned for G75 Pro. |

`Plan X-Y` references the implementation plans in the second half of this document.

### Evidence basis and hard caveats

1. **No official G75 Pro model entry exists in the local M HUB web-driver catalog.** `research/web-model-inventory.json` lists `G75 V2` and 29 other models (`g75_v2_listed: true`), and explicitly records `g75_pro_listed: false`. `research/assessment.md:18` states the same. Feature names below therefore come from:
   - the official M HUB support-page category summary (key remapping, lighting, macros, polling rate, onboard profiles; plus web lighting-sync limitation) recorded in `research/assessment.md:17`;
   - the G75 Pro community macOS app whose protocol was tested on the G75 Pro 2.4 GHz dongle (`research/community-mchosebar/`; `README.md:5-8,40-54`; `Sources/Core/Models.swift`);
   - the community K99 V2 wired protocol (`research/community-mchose-linux/docs/KEYBOARD.md`);
   - the generic official web bundle (`research/web-driver/cizhou-main.js`), which contains both mechanical and Hall-effect/magnetic key features; **generic bundle presence does not prove G75 Pro support**;
   - this repository's own live-device evidence (`research/assessment.md:9-13,29`; `research/macro-profile-support.md:1-132`; `README.md:46-60`).
   - Web search was unavailable during this audit (`websearch` returned HTTP 402); the official product page category listing (mechanical keyboard) and support summary are the only official product-level evidence used.
2. **Hardware-verified on this G75 Pro so far:**
   - Wired USB-C read-only probe: battery, performance (128 B), lighting colors (490 B), three key layers (452 B each), per-key RGB (378 B) returned stable replies (`research/assessment.md:9-13`; `src/services/keyboard.rs:625-644`).
   - Wired brightness test: steady-mode brightness byte 2 → 3, full 128-byte performance readback, exact restore verified (`research/assessment.md:13`; `src/services/keyboard.rs:1000` `brightness_write_test`).
   - Wired per-LED RGB test: LED 1 changed to green, RGB block read back, original RGB + performance restored (`README.md:52`; `src/services/keyboard.rs:863` `rgb_write_test`).
   - Receiver: 512-byte macro table and 3 × 113-slot key-layer tables read back; temporary writes read back and original tables restored byte-for-byte (`research/macro-profile-support.md:26,39-52`; `src/services/receiver.rs:1254,1285,1309,1316`).
3. **Earlier physical failures (superseded 2026-12-18):**
   - After a temporary raw-slot A→B remap, the physical A key initially still emitted HID A (`research/macro-profile-support.md:40-44,63-67`; `research/assessment.md:29`). This failure predated the `macSwitch = 0` fix; guarded retests confirmed A→B on both dongle and Bluetooth LE (before Bluetooth was disabled).
   - Macro table and assignment read back, but an earlier physical A trigger captured only HID usage `0x04` (A), not B (`research/macro-profile-support.md:48-52`). Guarded retests with verified `macSwitch = 0` confirmed playback typing `b` on both dongle and Bluetooth LE (before disablement).
4. **Documentation contradiction (resolved in current docs):**
   - This historical audit flagged conflicts between older README/protocol comments about macro/remap behavior. Current `README.md` and `AGENTS.md` reflect the verified 2026-12-18 dongle/BLE results and the `macSwitch = 0` requirement; Bluetooth mode is disabled in the current build. Treat old line references in this audit as historical.
5. **No G75 Pro onboard-profile or firmware-upgrade command path has been identified** (`research/macro-profile-support.md:129-132`; `README.md:36,56`). The official bundle's Qhw channel (output report `0x4D`, commands 2309/2310/517/779 and 2316/2318/2315) is unavailable on this wired keyboard: its HID descriptor has feature reports `0x05`/`0x06` and no output report `0x4D` (`research/macro-profile-support.md:10-17`; `src/services/keyboard.rs:839-861`). The receiver uses a different report `0x13` framing with no known profile command.

---

## Feature parity tables

### 1. Lighting

| Feature | M HUB behavior (evidence) | Our app status | Evidence in our code | Priority |
| --- | --- | --- | --- | --- |
| Effect selection (16 effects) | Lighting effects Off(0), Steady(1), Breathing(2), Rainbow(3), Reactive/Flash-away(4), Rain(5), Ripple(7), Stars(8), Stream(10), Wave(11), Shadow(12), Sine(13), Pinwheel(15), Waterfall(16), Bloom(17), Custom(21); community G75 Pro app defines exactly these 16 IDs (`research/community-mchosebar/Sources/Core/Models.swift:10-13`). Stored in `perf[10]` with `perf[9]` custom flag (`Models.swift:101-108`; `research/community-mchosebar/README.md:52`). | Implemented ⚠ | `src/ui/pages/lighting.rs:50-68` (16 buttons); `src/services/keyboard.rs:116-126` `set_lighting_mode` writes `block[9] = mode == 21`, `block[10] = mode`; snapshot names `keyboard.rs:669-686`; transport dispatch `keyboard.rs:528-536` → `receiver.rs:857` `modify_performance`. Only wired steady-mode brightness has hardware confirmation; effect-mode writes need hardware test (`Plan L-C`). | P1 · Plan L-C |
| Brightness (0–100%) | Per-effect brightness slots from model schema; current code accepts 0–100 and shows 0–100% presets following MchoseHub `FeaturePanels.swift`/`Profile.swift` (`Models.swift` clamps 1–9). | Implemented | `src/ui/pages/lighting.rs`; `src/services/keyboard.rs` `set_lighting_brightness`; `model.light_slot`; snapshot brightness display. Hardware-verified only for wired steady mode 2→3 and restore (`research/assessment.md:13`; `brightness_write_test`). | P1 verify other effects and range behavior on hardware |
| Animation speed (1–5, encoded 0–4) | Packed high nibble `speed << 4 \| multi` in the effect slot (`Models.swift:59-63,111,119-123`; `research/community-mchosebar/README.md:52`). | Implemented ⚠ | `src/ui/pages/lighting.rs:161-182`; `keyboard.rs:139-152`; snapshot `keyboard.rs:690-694`. Writes not hardware-confirmed. | P1 · Plan L-C |
| Single-color / Multi-color mode | Multi-color flag = low nibble `7` in the effect slot; only color-capable, non-Rainbow effects support color and multi-color (`Models.swift:40-41,59-63,112,125-128`; color-capable set at `Models.swift:161-165`). | Partial ⚠ | Toggle is implemented and always visible: `lighting.rs:184-215`; `keyboard.rs:154-163` writes multi `7` via `light_slot`; `set_effect_color` clears multi (`keyboard.rs:190-207`). Gap: the toggle/service accept Rainbow (mode 3), Off, Pinwheel, Waterfall, Bloom, Custom even though community model marks them unsupported (`Models.swift:40-41,161-165`); `light_slot` returns a slot for modes 3 and 15–17 (`keyboard.rs:597-606`). Writes unverified. | P0 · Plan L-A |
| Effect color (single-color effects) | 490-byte table, 21-byte stride; 11 color-capable effects (modes 1,2,3,4,5,7,8,10,11,12,13); RGB in first 3 bytes of each slot (`Models.swift:158-186`). | Implemented ⚠ | `lighting.rs:219-245` swatches; `keyboard.rs:165-207` `set_effect_color` plus auto-switch to single color; `color_offset` `keyboard.rs:608-623` matches all 11 evidenced effects; full-block readback/rollback via `modify_verified_block` (`keyboard.rs:554`). Write not hardware-confirmed. | P1 · Plan L-C |
| Per-key RGB (126 LEDs): read/render, paint one LED, fill all | Custom effect 21; RGB block is 378 bytes = 3 channel planes × 126 LEDs (`keyboard.rs:632-642,736-742`; `protocol/keyboard.rs:82-94`). M HUB Custom mode UI details are not in local artifacts (only effect IDs in community model). | Implemented ⚠ | `lighting.rs:293-331,443-480` (paint-on-click, paint one, fill all); `keyboard.rs:387-420` `set_all_per_key_colors`; `keyboard.rs:454-526` `set_per_key_color` (sets perf[9]=1, perf[10]=21, writes, reads back, restores on mismatch); `protocol/keyboard.rs:82-94` `send_rgb_block`; `rgb_write_test` `keyboard.rs:863` passed on LED 1 (README.md:52). Fill-all and broader per-key writes have not been hardware-confirmed. | P1 · Plan L-D (verify fill-all + guarded batch writes) |
| Per-key RGB editor depth | M HUB uses a keyboard-canvas per-key editor for Custom mode; exact G75 Pro tools (multi-select, eraser, copy/paste, color picker) are **unverified** in local artifacts. | Missing | `lighting.rs:443-480` supports only fixed swatch palette, click-to-paint, and fill-all; no eraser, multi-select, copy/paste, custom color picker, or per-key undo. | P2 · Plan L-D |
| Music-rhythm / audio-reactive lighting | Community K99 V2 project lists music-rhythm lighting among M HUB features it does not implement (`research/community-mchose-linux/docs/KEYBOARD.md:8`); G75 Pro protocol for it is unknown. | Missing | No audio/music code path in `src/`. | P2 · Plan L-E |
| Multi-device lighting sync | Official M HUB support note says some lighting-sync features are missing from the web version (`research/assessment.md:17`); explicitly outside scope in `README.md:36`. | Missing | None; `README.md:36` declares out of scope. | P2 · Plan L-F |

**Lighting summary:** Core lighting is broad and well-structured (all 16 effects, brightness/speed/color, 126-LED custom painting, rollback). The only concrete code gap is unsupported-effect gating/validation for multi-color and brightness. Almost all lighting writes except wired steady brightness and LED-1 RGB remain unverified on G75 Pro hardware.

---

### 2. Key Mapping / Remap

| Feature | M HUB behavior (evidence) | Our app status | Evidence in our code | Priority |
| --- | --- | --- | --- | --- |
| Full key remap across 3 layers (Default, Fn, Fn2) | M HUB offers key remapping (`assessment.md:17`); G75 Pro layout has 82 physical keys matching M HUB `keyList$6` (`README.md:33`); wired key-layer blocks are 452 bytes (113 four-byte records) for 3 layers; receiver exposes three 113-slot layers (`research/macro-profile-support.md:26`; `README.md:33`). | Implemented ⚠ | Layout `src/ui/keyboard_layout.rs:20` `G75_PRO_KEYS`; 3-layer UI `src/ui/pages/keys.rs:24-63,92-137`; writes via `keys.rs` action handlers (e.g. `keys.rs:340-400`); services `keyboard.rs:208-233` (wired) and `receiver.rs:920-935` (receiver); protocol `protocol/keyboard.rs:67-80` `send_key_layer_block`; read all 3 layers `keyboard.rs:632-642`. **Wired writes never behaviorally verified; receiver readback verified but physical A→B remap still typed A (`research/macro-profile-support.md:40-44,63-67`; README.md:60 contradicts README.md:33/34).** | P1 · Plan K-B (verify), P0 · Plan K-A (honesty) |
| Key action catalogs (Basic, Shortcuts, Media, Mouse, Special) | M HUB provides basic/shortcut/multimedia/mouse/special key choices; generic bundle includes key types such as Macro (33), SwitchLight (49), SwitchWinMac (52), and many named keyboard keys (`research/web-driver/cizhou-main.js` `KEY_TYPE_CONFIG`, `keyboard.*` langKeys). | Implemented ⚠ | `keyboard_layout.rs:771` `BASIC_KEY_CHOICES`, `:1062` `SHORTCUT_CHOICES`, `:1113` `MEDIA_CHOICES`, `:1156` `MOUSE_CHOICES`, `:1179` `SPECIAL_CHOICES` (Fn Layer, Disable Key), decode in `decode_key_code`; UI catalogs `keys.rs:340-402`. Writes unverified on hardware. | P1 · Plan K-B |
| Bind a stored macro to a key (playback mode 1 / 2 / 4) | M HUB supports macro keys; receiver macro key record is `[0x03, mode, 0x01, macro_index]` with mode 1 = once, 2 = repeat until another key, 4 = repeat while held (`research/macro-profile-support.md:24-31,52-55` region; `src/protocol/receiver.rs:16-21`). | Partial ⚠ | UI `macros.rs:734-1013` (layer/slot/mode picker, "Save & Assign to Keyboard" at `macros.rs:814`); key-page macro bind `keys.rs:279-330`; service wired `keyboard.rs:322-386`, receiver `receiver.rs:321-479`. Receiver readback works but physical playback failed (`research/macro-profile-support.md:48-52`); wired path has **no readback** for the macro table and **no macro-table rollback** (`keyboard.rs:322-386` + `protocol/keyboard.rs:96-117`); README claims contradict (`README.md:34` vs `README.md:54-60`). | P0 · Plan M-A (safety/honesty), P1 · Plan M-C (hardware verify) |
| Restore layer defaults / factory layout | M HUB has restore/factory reset (`keyboard.restore` label in generic bundle, `research/web-driver/cizhou-main.js`; official category `assessment.md:17`). Default-layer factory layout for G75 Pro is known from wired read (`README.md:33,50`). | Partial ⚠ (updated) | `keys.rs`: Layer 0 restores the active model's generated `default_code` entries, Layer 1 restores generated `default_fn_code` entries, and Layer 2 is explicitly labeled "Clear Fn2 Layer" and clears it. Wired/receiver `restore_layer_defaults` uses active-model key sizes with readback and rollback on mismatch. Non-G75 defaults are schema-derived and restore writes are not physically tested. | P1 verify restore per model |
| Mac Cmd/Option layout preset + Win/Custom mode switch | M HUB has Win/Mac switch: `perf[27]` = 2 Mac, 0 Windows; Mac mode also disables Win-lock (`Models.swift:76-82`; `research/community-mchosebar/README.md:52`). Firmware reportedly ignores Layer 0 custom bindings/macros while `macSwitch != 0`. | Implemented ⚠ (updated) | `keyboard.rs` `apply_mac_custom_layout`/`restore_win_modifiers` and receiver `apply_mac_layout_blocks`: capture original performance + Layer 0, set model `macSwitch = 0` plus Win lock and slots 11/17 in one transaction, verify readback and rollback both blocks on any failure (rollback failures reported). UI `keys.rs`, performance toggle `performance.rs`. Not yet physically verified. | P1 verify · Plan K-D |
| Arbitrary key capture / modifier combos | Not verified that G75 Pro M HUB exposes arbitrary HID-code remaps/combos beyond its fixed catalogs; generic bundle has extended key lists, no G75 Pro model entry. | Missing | Fixed catalog lists only (`keyboard_layout.rs:771-1188`); no capture UI. | P2 · Plan K-E |
| Input / key tester UI | Not verified in local M HUB artifacts; useful parity/diagnostic feature. Community app has no tester. | Missing | Internal capture helpers exist only for receiver: `receiver.rs:150` `capture_receiver_key_usage`, `:207` `capture_receiver_key_batch`, `:625` `test_receiver_key_slot`; no UI page. | P2 · Plan K-F |
| Magnetic/Hall-effect key features (Rapid Trigger, DKS, SOCD, TGL, MT, RS, LT, actuation point, calibration) | Generic M HUB bundle contains `AdvanceTGL` (type 34), `AdvanceMT` (35), `AdvanceSOCD` (36), legend/types for DKS/TGL/MT/RS/SOCD/LT (144–149), `setDebounce`, `RTDoubleClick`/`lightCalibration` feature flags (`research/web-driver/cizhou-main.js`); these are magnetic/Hall-effect driver features. G75 Pro is absent from the web catalog (`web-model-inventory.json`) and is a mechanical keyboard. No G75 Pro evidence exists for these key types. | Not applicable to G75 Pro protocol | No code (`rg` finds no SOCD/TGL/DKS/rapid-trigger/calibration). Keep out unless official G75 Pro firmware/UI evidence appears. | N/A |

**Key mapping summary:** The app exposes the full known G75 Pro layout and all three layers plus useful catalogs. The core risk is not missing UI but **unverified physical application**: a raw receiver remap read back correctly yet did not change typing, and wired remap has never been behaviorally tested. Fn/Fn2 "restore factory defaults" currently zeroes those layers.

---

### 3. Macros

| Feature | M HUB behavior (evidence) | Our app status | Evidence in our code | Priority |
| --- | --- | --- | --- | --- |
| Local macro library: named key/delay sequences, default delay, create/delete | M HUB supports macros (official category `assessment.md:17`). Local evidence shows macros are key taps and delays; M HUB editor details for G75 Pro are not in local artifacts. | Implemented | `src/services/local_library.rs:5-22` `LocalLibrary`/`LocalMacro` (`name`, `default_delay_ms`, `steps`)/`MacroStep::{Key, Delay}`; persistence `local_library.rs:65-95`; page `src/ui/pages/macros.rs:161` `render`; 62-key choices `macros.rs:9-71`; delay presets `macros.rs:73-80`; add/remove/reorder steps and assignment UI `macros.rs:476-1013`. | — |
| Playback modes: once, repeat-until-other-key, repeat-while-held | Receiver record modes 1/2/4 (`research/macro-profile-support.md:24-31`; `protocol/receiver.rs:16-21`). Generic web bundle key type `Macro` = 33 (`cizhou-main.js`). | Implemented ⚠ | Modes `macros.rs:752-763,785-795`; protocol validation `protocol/receiver.rs:16-21`; service validation `keyboard.rs:322-326` / `receiver.rs:329-331`. Physical behavior unverified/failed (see next rows). | P1 · Plan M-C |
| Receiver macro upload (2.4 GHz) with readback | Receiver report `0x13`: macro write command `0x03`, read command `0x43`, 512-byte page-0 table (`research/macro-profile-support.md:24-32`; `protocol/receiver.rs:7-9,32-38`); three 113-slot key layers. | Partial ⚠ | `receiver.rs:321-479` `write_macros_and_assign` reads original macro table + perf + key layer, writes macro table (`receiver.rs:1309`), verifies full 512-byte readback (`receiver.rs:1254`), writes key record, flips `macSwitch` (`perf[27]`) to 0 and verifies (`receiver.rs:406-427`); rollback logic in `receiver.rs` (restore helpers `783-840`). Readback and restoration are hardware-verified; **physical playback is contradicted**: research reports A→B failure (`macro-profile-support.md:48-52`), README.md:34 claims end-to-end verified, README.md:54 says upload left table empty. Unresolved. | P0 · Plan M-A (doc/safety), P1 · Plan M-C |
| Wired USB-C macro upload/assignment | M HUB `setMacro` chunk framing is used by `send_macro_block` (command `0x05`, 512-byte chunks; `protocol/keyboard.rs`). The wired path requires a stable M HUB `0x82` getMacro read before writing; no G75 Pro hardware confirmation exists yet. | Partial ⚠ (failed-closed, updated) | `keyboard.rs::write_macros_and_assign` wired branch: requires existing-table read via `0x82` getMacro header (fails closed if unanswered), merges drafts by name, encodes table, sends `send_macro_block`, verifies readback through the same read, writes the key-layer record, forces `macSwitch = 0`, captures key layer/performance, and rolls back/verifies macro/key/performance blocks on failure. Physically unverified on G75 Pro. | P1 guarded hardware test (Plan M-A/C) |
| Macro editor depth (physical recording, arbitrary keys, mouse steps, loop counts, rename/export) | M HUB supports macros; exact G75 Pro editor capabilities are **unverified** in local artifacts. Receiver record exposes only playback mode + macro index; no loop-count field is evidenced. | Partial | Steps limited to `MacroStep::Key(String)` + `Delay(u16)` (`local_library.rs:18-22`); only 62 hard-coded keys (`macros.rs:9-71`) and six fixed wait presets (`macros.rs:73-80`); no physical key recorder, mouse events, per-step wait entry, rename/duplicate/export, or capacity meter. | P2 · Plan M-D |
| Qhw output-report `0x4D` macro/profile channel (macro list 2318, header/body 2316, write 2315) | Generic official web bundle exposes these commands for its Qhw channel (`research/macro-profile-support.md:10-13`). This G75 Pro wired HID descriptor advertises feature reports `0x05`/`0x06`, **no output report `0x4D`**, and `0x4D` probes fail (`macro-profile-support.md:14-17`; `keyboard.rs:839-861`). | Not applicable to G75 Pro protocol | Read-only probe `keyboard.rs:839-861` `probe_mhub_commands`; CLI flag `app.rs:16-19`; no usable channel on this device. | N/A |

**Macros summary (updated):** Local authoring works. On G75 Pro, receiver macro storage and physical playback/remap are verified over the 2.4 GHz dongle (and were verified over Bluetooth LE before disablement) once `macSwitch = 0`. Wired macro upload is fail-closed (requires `0x82` existing-table read, merge/readback verification, rollback of macro/key/performance blocks) but remains physically unverified on G75 Pro. Editor capabilities are basic compared with a full recorder, though exact M HUB G75 Pro editor depth remains unverified. Non-G75 Pro models are schema-derived and unverified.

---

### 4. Performance

| Feature | M HUB behavior (evidence) | Our app status | Evidence in our code | Priority |
| --- | --- | --- | --- | --- |
| Polling rate 250 / 500 / 1000 Hz | `perf[1]`: 1=250, 2=500, 3=1000 (`Models.swift:3-8` PollingRate; `research/community-mchosebar/README.md:52`; community app tested on G75 Pro dongle). | Implemented ⚠ | `performance.rs:15-28`; `keyboard.rs:74-82` `set_polling_rate`; receiver dispatch `keyboard.rs:528-536` → `receiver.rs:857`; snapshot `keyboard.rs:700-705`. Wired read tentatively decoded 1000 Hz (`research/assessment.md:11`); writes unverified on this hardware. | P1 · Plan P-A |
| Latency mode Speed / Standard (Special) | `perf[3]`: 0 = speed/low-latency on, 2 = standard/off in community G75 Pro app (`Models.swift:90-94`; `community-mchosebar/README.md:52`). Our decoder also knows value 3 = "Special" from the K99-style layout; Z75 service path accepts mode 1 via `supports_latency_one`. | Partial ⚠ (updated) | UI still offers only Speed(0) and Standard(2): `performance.rs`; service `set_latency_mode` uses active model `perf_latency`, accepts 0/1/2 on Z75 (writing 0/1/3 plus `perf_mode = [0,3,10]`), and otherwise accepts only 0 or 2, preserving an existing 3 value. Writes unverified on hardware; whether Z75 mode 1 works on hardware is unknown. | P1 verify 0/2 and Z75 mode 1 · Plan P-A/B |
| Windows key lock | `perf[15]`: 0/1 (`Models.swift:84-88`; `community-mchosebar/README.md:52`). | Implemented ⚠ | `performance.rs:58-76`; `keyboard.rs:92-97`; snapshot `keyboard.rs:755-759`. Write unverified. | P1 · Plan P-A |
| Mac / Windows (Custom) mode (`macSwitch`) | `perf[27]`: 2 = Mac, 0 = Windows; Mac turns off Win-lock (`Models.swift:76-82`); G75 Pro firmware reportedly ignores Layer 0 remaps/macros while `macSwitch != 0` (`receiver.rs:406`). | Implemented ⚠ | `performance.rs:78-99`; `keyboard.rs:98-106`; receiver path `keyboard.rs:528-536`; snapshot `keyboard.rs:761`. Write unverified. | P1 · Plan P-A |
| Sleep timeout Never / 1–20 minutes | `perf[24]` = minutes × 2, 0 = never (`Models.swift:96-99`; `community-mchosebar/README.md:52`). | Implemented ⚠ | `performance.rs:101-148`; `keyboard.rs:107-115`; snapshot `keyboard.rs:760`; display `performance.rs:134-148`. Write unverified. | P1 · Plan P-A |
| Debounce setting | Generic M HUB web bundle contains a `setDebounce` method (`research/web-driver/cizhou-main.js`); applicability to G75 Pro and its command/field are unverified. | Missing | No debounce code in `src/`. | P2 · Plan P-C |

**Performance summary:** All six G75 Pro community-evidenced performance settings are wired up (`perf` block offsets match community README/Models). Only writes other than steady brightness are unverified. "Special" latency and debounce are speculative.

---

### 5. Profiles / Onboard

| Feature | M HUB behavior (evidence) | Our app status | Evidence in our code | Priority |
| --- | --- | --- | --- | --- |
| Local profiles: save full snapshot, apply to keyboard, duplicate, delete | M HUB has onboard profiles (official category `assessment.md:17`); this app substitutes local snapshots containing performance 128 B, lighting colors 490 B, 3 key layers 452 B each, per-key RGB 378 B. | Implemented ⚠ | Page `src/ui/pages/profiles.rs:86` `render`; save `profiles.rs:87-117`; apply `profiles.rs:141-147`; duplicate `151-164`; delete `168-178`; model `local_library.rs:24-36`; wired apply `keyboard.rs:254-320`; receiver apply `receiver.rs:1067-1145`; storage `local_library.rs:65-95`. Each block write has readback + per-block rollback via `modify_verified_block`, but no end-to-end hardware test. | P1 · Plan PR-B |
| Atomic whole-profile apply / rollback | Safety expectation; M HUB internal behavior unknown. | Partial ⚠ | `keyboard.rs:254-320` and `receiver.rs:1067-1145` apply blocks sequentially; if block 4 fails, blocks 1–3 stay applied (each `modify_verified_block` restores only the failing block to its own original bytes). No pre-apply full snapshot for whole-profile restore. | P0 · Plan PR-A |
| Onboard device profiles (slots stored on keyboard, names, switch, config read/write) | M HUB supports onboard profiles (official category `assessment.md:17`). Generic web bundle Qhw commands: profile-name read `2309`, profile switch `2310`, profile-config read/write `517`/`779` (`research/macro-profile-support.md:10-13`); bundle has `parseProfileInfoBytes` looping 4 slots and `SWITCH_PROFILE` key action (`cizhou-main.js`). **No G75 Pro model entry; no usable channel on wired `258A:010C`; no receiver profile trace or command identified** (`macro-profile-support.md:129-132`). | Missing | Profiles page is local-only (`profiles.rs`; `README.md:54,56`); no onboard slot read/write, no device-backed profile index. | P2 · Plan PR-C |
| Onboard profile switch key / hotkey | M HUB key chooser includes `switchProfile` / `SWITCH_PROFILE` onboard-profile switch action (`cizhou-main.js`). | Missing | `SPECIAL_CHOICES` has only Fn Layer and Disable Key (`keyboard_layout.rs:1179-1188`). Depends on unknown onboard profile protocol. | P2 · Plan PR-D |
| Whole-device factory reset | M HUB has a restore/factory icon (`keyboard.restore` in `cizhou-main.js`); community receiver protocol lists write command `0x06` named `reset` (`research/community-mchosebar/Sources/Core/Protocol.swift:19-21`), payload/semantics unverified. | Missing | Only Default-layer restore exists (`performance.rs:243-283`; `keyboard.rs:422-452`); no whole-device reset command in `src/protocol/receiver.rs` or wired protocol. | P2 · Plan PR-E |
| Profile import/export / cloud sync | Generic M HUB bundle exposes cloud/game preset APIs (`getCloudCategoryGames` in `cizhou-main.js`); G75 Pro cloud support unverified. Local export/import is a low-risk enhancement. | Missing | Only local `library.json` persistence (`local_library.rs`); no export/import/cloud. | P2 · Plan PR-F |

**Profiles summary:** Local snapshots are implemented and useful, but they are not M HUB onboard profiles. No G75 Pro onboard profile command is known; attempting to reuse Qhw or guess receiver commands is hardware-risky. The clear code gap is non-atomic multi-block profile apply.

---

### 6. Device / Battery

| Feature | M HUB behavior (evidence) | Our app status | Evidence in our code | Priority |
| --- | --- | --- | --- | --- |
| Device discovery and connection status (USB-C + 2.4 GHz receiver) | G75 Pro supports wired USB-C and 2.4 GHz dongle; community app targets receiver `41E4:2001` (`community-mchosebar/README.md:40`); wired `258A:010C` (`assessment.md:9`). | Implemented | `src/device/transport.rs:3-30` (wired ID/usage `FF00`); `src/device/receiver.rs:9` `open_receiver` (receiver `41E4:2001`, usage `FF02`); enumeration `src/device/discovery.rs:16` `scan_devices`; UI status `src/ui/mod.rs:300-315`; List Devices CLI `src/app.rs` / README.md:9-13. | — |
| Battery percentage display (wireless) / USB-C power (wired) | M HUB shows battery level; community G75 Pro app parses battery level from `b[0]`, charging from `b[1]` (`Models.swift:132-143`) and advertises battery level (`community-mchosebar/README.md:5`). Wired probe returned `[00, 10]`, not a usable battery percentage (`assessment.md:11`). | Implemented ⚠ | Read `keyboard.rs:629` header `0x87`; snapshot `battery_raw`/`battery_status_raw` `keyboard.rs:746-747`; wireless percentage shown (clamped ≤100) in `overview.rs:152-166,567-580,707-720` and `ui/mod.rs:223,296`; wired shows "USB-C" power (`overview.rs:166-173`). Receiver battery level semantics from community app are tested on G75 Pro dongle per its README, but not re-verified by this app's test suite; hardware read exists. | P1 verify · Plan B-A |
| Charging / full status | Community G75 Pro app decodes `isCharging = b[1] >> 4 == 1` and `fullStatus = b[1] & 0x0F` (`Models.swift:132-142`); M HUB displays charging state. | Missing | `battery_status_raw` is captured in snapshot (`keyboard.rs:747`) but never read anywhere else in `src/` (only occurrence). UI shows only percentage. | P0 · Plan B-A |
| Low-battery warning / alerts | Community G75 Pro app has low-battery alerts with thresholds 20% and 10% and notifications (`research/community-mchosebar/Sources/Core/KeyboardController.swift:15-21`; README.md:5). Official M HUB alert behavior for G75 Pro unverified. | Partial | Visual only: overview marks "Low battery" when `pct <= 15` (`overview.rs:153-163,567-572,707-713`); no OS notification, no user-configurable thresholds, no alert deduplication. | P1 · Plan B-B |
| Device info / firmware version page | M HUB shows device/firmware info and offers updates (installer contains `workerUpgrade` files in `research/installer-files/asar-expanded/out/main/`); no verified G75 Pro read command is documented in this repo (`assessment.md:19,29`). | Missing | No firmware/version/device-info read in `src/`; overview shows only VID/PID/transport label and static note (`overview.rs:313,354-380`). | P2 · Plan B-C |
| Firmware update | M HUB ecosystem supports firmware upgrades; this repo explicitly declares firmware upgrades out of scope and no G75 Pro command path is known (`README.md:36`; `assessment.md:29`). | Missing | No update code; declared out of scope (`README.md:36`). | P2 · Plan B-D |

**Device / Battery summary:** Reading and wireless percentage display already work and wired power is handled sensibly. The clearest low-risk gap is that the charging/full status byte is already collected but never decoded or shown. Firmware info/update is protocol-unknown and out of scope.

---

### 7. Settings / Misc

| Feature | M HUB behavior (evidence) | Our app status | Evidence in our code | Priority |
| --- | --- | --- | --- | --- |
| Local library persistence (profiles + macros) | Local equivalent of M HUB stored settings; M HUB stores onboard/cloud profiles (`assessment.md:17`). | Implemented | `src/services/local_library.rs:39-95` (platform config dir, `library.json`, load/save); initialized at startup `src/ui/mod.rs:82-90`; save action `src/ui/components.rs:13-19`. | — |
| Write safety: full-block readback, rollback on mismatch, serialized writes, 1.2 s write throttle | Safety requirement inferred from community protocol warning that consecutive writes must be spaced (`README.md:52`). | Implemented | `keyboard.rs:554-596` `modify_verified_block`; `protocol/keyboard.rs:119-160` `send_config_payload` with `LAST_WRITE` 1200 ms throttle; receiver `receiver.rs:1219` `modify_receiver_verified`, `1320` `write_receiver_packets`, restore helpers `783-840`; mutexes `DEVICE_TRANSACTION` / `RECEIVER_TRANSACTION`. | — |
| Diagnostics: read-only probes and guarded self-tests | Internal tooling; not an M HUB feature per se. | Implemented | `app.rs:4-77` CLI flags `--probe-wired`, `--probe-mhub`, `--test-brightness`, `--test-rgb`, `--probe-receiver-macro`, `--probe-receiver-link`, `--probe-receiver-keymap`, capture flags, `--test-receiver-macro-playback`, `--test-receiver-key-slot`, `--list-devices`; implementations `keyboard.rs:771-861`, `863` `rgb_write_test`, `1000` `brightness_write_test`; `receiver.rs:54-320,555-840`. | — |
| Device/model identity guard | M HUB auto-identifies the exact model; wired `258A:010C` is shared by unrelated keyboards (`assessment.md:9-10`), and G75 Pro is not in the web catalog (`web-model-inventory.json`). | Implemented (best-effort) ⚠ | Multi-model registry `src/model.rs` + generated `src/model_data.rs`: wireless signature command `0x05` or wired product-string match resolves one of 18 models; unmatched/missing/generic falls back to G75 Pro with `detected = false`. Wired `258A:010C` remains a shared USB ID, so wired detection is best-effort; no pre-write backup prompt. | P1 verify per-model detection on hardware |
| Launch at login / menu-bar utility / low-battery notifications | Community G75 Pro menu-bar app supports launch at login (`KeyboardController.swift:14`) and low-battery alerts; official M HUB desktop app behavior not verified in local artifacts. | Missing | Single GPUI window (`src/ui/mod.rs`); no launch-at-login or tray/menu-bar code. Not core M HUB device parity. | P2 · Plan S-C |
| Multi-model support (other MCHOSE keyboards) | M HUB supports 30 models in the current web catalog (`web-model-inventory.json`), with model-specific renderers; G75 Pro is not listed. | Implemented (schema-derived; non-G75 Pro unverified) | 18-model registry in `src/model.rs` + generated `src/model_data.rs` from `assets/models.json` / `assets/wireless_signatures.json`; wired product-string and wireless `0x05` signature resolution; model-aware report IDs, block lengths, offsets, lighting tables, layouts, and key-layer payloads across wired/receiver services and UI; unverified notice for `!verified`. Only G75 Pro has live hardware evidence. | P1 live-verify each additional model before claiming support (`Plan S-D` revised) |

---

## Explicit "unverified / needs hardware test" register

| Claim / path | Current evidence | Hardware status | Verification required |
| --- | --- | --- | --- |
| Wired read of 7 blocks (battery, perf, lighting colors, 3 layers, RGB) | `research/assessment.md:9-13`; `keyboard.rs:625-644` | **Verified** stable reads on attached keyboard (model identity still inferred) | None for reads. |
| Wired steady brightness write + restore | `research/assessment.md:13`; `keyboard.rs:1000` `brightness_write_test` | **Verified** (2→3, readback, restored) | None; useful model for other guarded tests. |
| Wired per-LED RGB write (LED 1) + restore | `README.md:52`; `keyboard.rs:863` `rgb_write_test` | **Verified** for one LED | Fill-all and multi-LED batch writes (`Plan L-D`). |
| Wired effect mode, speed, multi/single-color, effect color | `keyboard.rs:116-207`; `lighting.rs:50-245` | **Unverified** | Guarded read-modify-readback-restore CLI test per transport (`Plan L-C`). |
| Wired per-key RGB fill-all and other indices | `keyboard.rs:387-420,454-526` | **Unverified** (only LED 1 tested) | Guarded fill-all test with restore (`Plan L-D`). |
| Wired key remap (any layer), factory layer restore, Mac preset | `keyboard.rs:208-252,422-452`; `research/assessment.md:29` | **Unverified**; no behavioral test | Guarded remap test with physical key press capture, restore (`Plan K-B`). |
| Wired latency, polling, Win-lock, Mac mode, sleep writes | `keyboard.rs:74-115`; `research/assessment.md:11,29` | **Unverified**; only read decoding | Guarded one-field test each, restore (`Plan P-A`). |
| Wired local profile apply (6 blocks) | `keyboard.rs:254-320`; `profiles.rs:141-147` | **Unverified** | Guarded apply/restore test on non-default values (`Plan PR-B`). |
| Receiver macro table + key-layer write/readback/restore | `research/macro-profile-support.md:39-52`; `receiver.rs:1042` and current helpers | **Verified on G75 Pro dongle**; restoration verified. | Re-verify after changes. |
| Receiver physical macro playback / remap effect | `research/macro-profile-support.md` guarded 2026-12-18 runs; `AGENTS.md` §8 | **Verified on G75 Pro** over 2.4 GHz dongle once `macSwitch = 0`; also verified over Bluetooth LE before Bluetooth was disabled | Non-G75 Pro models unverified; wired physical remap/macro still unverified. |
| Receiver settings writes (polling, latency, Win-lock, Mac mode, sleep, lighting effects/colors/RGB) | `keyboard.rs:74-207` dispatch to `receiver.rs:857+`; community app says tested on G75 Pro dongle (`community-mchosebar/README.md:1-8`) | **Unverified in this app** (community app claims support) | Guarded readback/restore test on receiver for one field per group (`Plan P-A`, `L-C`, `L-D`). |
| Receiver battery percentage / charging decode | `keyboard.rs:629,746-747`; `Models.swift:132-143`; wired probe `[00,10]` (`assessment.md:11`) | **Percentage displayed; charging not decoded/verified** | Read on receiver and compare to physical charge state; verify `b[1] >> 4` / `b[1] & 0x0F` semantics (`Plan B-A`). |
| Wired macro write path | `src/services/keyboard.rs` `write_macros_and_assign`; `protocol/keyboard.rs` `send_macro_block` | **Unverified physically; fail-closed** | Requires existing-table read via `0x82` getMacro header (refuses to write if unanswered), verifies readback through the same read, rolls back and verifies macro/key/performance blocks. Remaining work is physical verification (`Plan M-A`). |
| Existence of M HUB G75 Pro feature set | `web-model-inventory.json` (`g75_pro_listed: false`); `assessment.md:17-18`; generic bundle + community G75 app | **Model-specific feature list partly inferred** | Confirm against official G75 Pro M HUB UI/build (e.g., a G75 Pro renderer module or Windows capture) before implementing debounce/music rhythm/editor-depth parity (`Plan P-C`, `L-E`, `M-D`). |
| Onboard profiles, profile switch key, whole-device factory reset | `macro-profile-support.md:10-17,129-132`; `community-mchosebar/Sources/Core/Protocol.swift:19-21`; `cizhou-main.js` | **No G75 Pro command path** | Protocol discovery/capture only; do not send guessed writes (`Plan PR-C/D/E`). |
| Firmware version/update | `README.md:36`; `assessment.md:19,29`; installer `workerUpgrade` artifacts | **No command path; out of scope** | Research only (`Plan B-C/B-D`). |

---

## Implementation plans for Partial / Missing items

Each plan is written for a future code change; **this audit changed no source files**. All hardware-writing tests must follow the existing safety pattern: acquire the transport transaction mutex, read and keep original full blocks, write only the minimum needed, read back, restore original blocks on any failure, and verify restoration. Use the 1.2 s throttle in `protocol/keyboard.rs:119-160` and existing restore helpers rather than bypassing them.

### Lighting plans

#### Plan L-A (P0) — Gate multi-color/single-color to supported effects and validate service input
- **Gap:** `lighting.rs:184-215` renders single/multi-color buttons for every effect; `keyboard.rs:154-163` `set_lighting_multicolor` accepts any mode with a `light_slot`, including Rainbow (3) and modes 15–17/21, although community evidence says only modes 1,2,3,4,5,7,8,10,11,12,13 have color slots and Rainbow does not support multi-color (`Models.swift:39-41,161-165`). `lighting.rs:218` already computes `has_color_field` for modes 1,2,4,5,7,8,10,11,12,13 (note: mode 3 Rainbow is intentionally excluded there).
- **Changes:**
  1. In `src/services/keyboard.rs`, add a single helper `fn supports_color_mode(mode: u8) -> bool` matching `color_offset(mode).is_some() && mode != 3` (mirroring `Models.swift:40-41,161-165`), and use it in `set_lighting_multicolor` and `set_lighting_speed`/`set_effect_color` validation. Return a clear error for unsupported effects.
  2. In `src/ui/pages/lighting.rs`, only render the `Single Color` / `Multi-Color` row when `has_color_field` (or when the active mode supports color); hide or disable it for Off/Rainbow/Custom/Pinwheel/Waterfall/Bloom. Keep speed/brightness controls for effects where `light_slot` exists.
  3. Mirror the validation in `src/services/receiver.rs` if receiver settings use separate functions (through `modify_performance`).
- **Tests:** unit tests for helper (`supports_color_mode`); compile and run UI manually; no hardware write needed to validate gating.
- **Acceptance:** unsupported modes cannot write the multi nibble; supported modes unchanged.

#### Plan L-B (superseded) — Brightness range
- **Historical note:** this plan proposed `1..=9` from the community app. Current code accepts `0..=100` and shows `0–100%` presets, matching MchoseHub's `FeaturePanels.swift` (`0...100`, `%`) and `Profile.swift` (`<=100`). Only steady-mode 2→3 is live-verified on G75 Pro.
- **Current validation:** `set_lighting_brightness` rejects `>100`; `model.validate_performance_block` rejects brightness bytes `>100`; receiver uses the same service dispatch.
- **Tests:** unit cases 0, 1, 100, 101; no hardware risk.

#### Plan L-C (P1) — Guarded hardware verification for lighting writes (both transports)
- **Goal:** Remove ⚠ from effect selection, speed, multi-color, effect color, and brightness beyond steady mode.
- **Changes:** add CLI test functions in `src/services/keyboard.rs` modeled on `brightness_write_test` (`keyboard.rs:1000`) and `rgb_write_test` (`keyboard.rs:863`), plus an app flag in `src/app.rs` (near lines 4–12):
  1. `--test-lighting-effect`: read perf (128 B), remember mode/brightness/speed/multi; change only the active effect's mode to a safe documented effect (e.g., Breathing) and back; verify perf readback; restore original perf; verify.
  2. `--test-effect-color`: read lighting colors (490 B) + perf; modify bytes at a `color_offset` slot for one color-capable effect; read back 490 B; restore both blocks; verify.
  3. `--test-lighting-speed-multi`: modify packed byte for supported effect; read back; restore.
  4. Receiver equivalents using `modify_receiver_verified` / `read_key_layer` style transactions. Wake receiver first (`receiver.rs:1169`).
- **Output:** write a result file with exact byte offsets and before/after values like the existing tests; update README/FEATURE_PARITY status only when pass.
- **Risk control:** stop and restore on first mismatch; never write multiple fields at once.

#### Plan L-D (P1 verification + P2 editor depth) — Per-key RGB fill-all verification and richer editor
- **Verify (P1):** add a guarded `--test-rgb-fill` that saves RGB (378 B) + perf, fills all LEDs with one color, verifies 378-byte readback, restores RGB + perf, verifies exact restoration. Reuse `set_all_per_key_colors` but wrap with explicit backup/verify/restore (current `set_all_per_key_colors` at `keyboard.rs:387-420` uses `modify_verified_block` so it already restores on mismatch, but no hardware test exists).
- **Editor depth (P2, only after checking M HUB G75 Pro UI):** in `src/ui/pages/lighting.rs` add an eraser (paint black), a current-color picker with hex/RGB entry alongside swatches, multi-LED selection on the keyboard canvas (`render_physical_keyboard`/`KeyboardViewMode::PerKeyRgb` in `components.rs`), clear-all, and undo. Keep writes per-key via `set_per_key_color` or batched throttled writes; always read back and restore on failure. Do not claim M HUB editor parity until the target tools are confirmed from official G75 Pro UI evidence.

#### Plan L-E (P2) — Music-rhythm lighting (speculative)
- **Precondition:** capture official M HUB traffic/behavior with a G75 Pro (USB/HID capture or renderer inspection) to identify commands; current artifacts only show that the ecosystem advertises music rhythm (`community-mchose-linux/docs/KEYBOARD.md:8`), not a G75 Pro protocol.
- **Action:** do not write speculative bytes. Document findings in `research/` first; implement only if a verified read/write/stream protocol and rollback path exist. Likely requires host audio capture plus vendor streaming command; keep out of scope until proven.

#### Plan L-F (P2) — Multi-device lighting sync (out of scope)
- **Action:** keep documented as out of scope (`README.md:36`); official web note says these features are missing on web (`assessment.md:17`). No implementation planned for G75 Pro.

---

### Key mapping plans

#### Plan K-A (P0) — Reconcile unverified/contradictory documentation and surface warnings in UI
- **Problem:** `README.md:34` and `src/protocol/receiver.rs:1-5` assert end-to-end hardware verification of receiver macros/remaps, while `README.md:54-60`, `research/macro-profile-support.md:40-67`, and `research/assessment.md:29` document physical failure/unverified status. Wired key remap and most writes are also unverified (`README.md:60`).
- **Changes (docs/UI strings only):**
  1. In `README.md`, make the "Current status" bullets consistent: mark wired key remap/macro/profile/lighting-effect/performance writes as "implemented, readback-verified where noted, hardware behavior pending"; mark receiver remap/macro as "storage readback/restore verified; physical application failed in the recorded test (see research/macro-profile-support.md)" until re-tested.
  2. Update `src/protocol/receiver.rs:1-5` and `src/services/receiver.rs:406` comments to match the recorded evidence (or cite the new passing test once available).
  3. In `keys.rs` / `macros.rs`, add an amber notice when the active transport is wired/receiver and the operation is one of the unverified physical paths: "Stored and read back; physical effect not yet verified on this G75 Pro." Do not change the write behavior in this plan.
- **Acceptance:** no contradictory claims remain; UI never labels an unverified path "verified".

#### Plan K-B (P1) — Guarded physical verification of key remapping (wired and receiver)
- **Goal:** Determine whether a written remap actually changes typing on this G75 Pro, and resolve the A→B failure.
- **Procedure / changes:**
  1. Add a guarded CLI test (extend `app.rs` flags and `src/services/keyboard.rs` / `receiver.rs`) that:
     - reads and stores the full performance block and the tested layer (and macro table for receiver); verifies default record for a known physical key (e.g., observed raw slot for A from `research/macro-profile-support.md:70-77` for receiver; wired layer 0 mapping);
     - writes a single harmless remap (A→B or another observed physical key) in Default layer, making sure `macSwitch`/Mac mode is set to 0 first (`ensure_windows_custom_mode` in `receiver.rs:1131`; wired `keyboard.rs:98-106`);
     - verifies readback, then prompts the user to press the physical key and captures output (use `capture_receiver_key_usage`/`capture_receiver_key_batch` `receiver.rs:150,207` for receiver; wire equivalent HID keyboard capture for wired if available);
     - restores original layer + performance + macro blocks and verifies byte-for-byte.
  2. Run first on receiver, then wired. If receiver still fails despite `macSwitch=0` and readback, inspect whether the firmware uses a different active layer/slot mapping (e.g., read all three layers and compare defaults; test a key in each layer; check `perf[27]` value before/after). Record trace in `research/macro-profile-support.md`.
  3. Only after a passing test, update `README.md`, `FEATURE_PARITY.md`, and UI wording.
- **Acceptance:** physical key produces the remapped HID code, or the finding is recorded and the feature is clearly marked unsupported on that transport.

#### Plan K-C (P0 label / P1 behavior) — Fix Fn/Fn2 "Restore Layer" semantics
- **Gap:** `keys.rs:193-211` sends empty `entries` for layers 1/2 and `keyboard.rs:422-452` / `receiver.rs:1009-1045` zero the whole 113×4 block; UI message says "Layer restored to factory defaults." This may erase factory Fn/Fn2 media/function bindings.
- **Changes:**
  1. Immediately (P0, low risk): in `keys.rs:193-211`, rename the non-Default-layer action to "Clear Layer (all keys unassigned)" with an explicit confirmation notice; keep "Restore Factory Defaults" only for Layer 0 where `G75_PRO_KEYS` defaults are known. Do not clear layers 1/2 under the factory-restore label.
  2. P1: on first clean read of a fresh device, store the factory Fn/Fn2 layer images as baseline data (or bundle verified static tables once captured from hardware/renderer); only then offer "Restore Factory Defaults" for layers 1/2. Verify restore with guarded test (`Plan K-B` pattern).
- **Acceptance:** no action can wipe Fn/Fn2 while claiming factory restore without a verified default image.

#### Plan K-D (P1) — Make Mac layout preset transactional and verify it
- **Gap:** `keyboard.rs:235-244` `apply_mac_custom_layout` performs `set_mac_mode(false)` + two `set_key_mapping` calls with separate transactions; if the second remap fails, the first and Mac-mode change remain applied. Same for `restore_win_modifiers` (`246-252`) and receiver mirrors (`receiver.rs:1046-1065`).
- **Changes:**
  1. Take one `DEVICE_TRANSACTION`/`RECEIVER_TRANSACTION`, read original perf + layer 0 block, apply all three edits on in-memory copies, write each with readback (use existing verified-block helpers or perform reads/writes while holding the same mutex; note `set_key_mapping`/`set_mac_mode` currently acquire the mutex themselves, so refactor to internal lock-free helpers or add a transactional combined function).
  2. On any failure, restore layer 0 and perf to the captured original and verify; return a compound error if restore fails.
  3. Add a guarded hardware test that applies the preset, reads back perf[27]=0 and slots 11/17 = `[0,4,0,0]`/`[0,8,0,0]`, then restores original perf/layer and verifies.
- **Acceptance:** preset is all-or-nothing; hardware test passes.

#### Plan K-E (P2) — Arbitrary key capture / modifier combos (only if M HUB parity confirmed)
- **Precondition:** verify official G75 Pro M HUB UI exposes arbitrary key/combo editing beyond the fixed catalogs; generic bundle having more key names does not prove G75 Pro support.
- **Action:** if confirmed, add a "Press a key" capture mode in `keys.rs` that reads HID output reports from the keyboard input interface, maps usage+modifiers into the documented 4-byte key-layer record format (do not guess encoding; confirm from M HUB bundle and hardware readback first), then uses the same `set_key_mapping` path. Keep fixed catalogs as fallback.

#### Plan K-F (P2) — Input/key tester UI (optional enhancement)
- **Action:** add a small diagnostics panel (likely on Overview or Keys page) using existing capture functions for receiver (`receiver.rs:150,207`; note these currently write result files/logs and need refactoring into bounded polling functions) and an equivalent wired keyboard-input capture (device path for usage page 0x0001 keyboard; requires Input Monitoring permission). Display last HID usages, transport, and active layer/mode. Not required for M HUB parity; useful for verifying remaps/macros. No writes.

---

### Macro plans

#### Plan M-A (P0) — Make wired macro writes safe/honest; reconcile macro status
- **Gaps:**
  1. `keyboard.rs:322-386` wired branch calls `send_macro_block` (`protocol/keyboard.rs:96-117`), which has **no readback** and **no backup/restore** of the wired macro table; only the key-layer record and `macSwitch` use `modify_verified_block`. If `send_macro_block` writes partially or the later layer/perf write fails, the device macro table may be left changed.
  2. Docs contradict physical playback status (`Plan K-A` covers README/protocol comments).
- **Changes:**
  1. Add a UI notice in `macros.rs` assignment card when wired: "Macro upload over USB-C has no readback on this protocol; it is experimental." Only after a verified read command exists should wired upload be presented as verified.
  2. Guard wired upload: before writing, capture and save all recoverable blocks (performance + affected key layer) and, if any read command for macros exists later, the macro table. Restructure `write_macros_and_assign` to perform the macro bytes last (or keep them recoverable) and restore key layer + performance on any failure. If no macro backup path can exist, consider disabling wired upload behind an explicit experimental toggle or CLI flag rather than the default "Save & Assign" button.
  3. Ensure receiver rollback covers every failure branch (macro table, key layer, performance) — existing restore helpers `restore_receiver_macro_key_and_perf` / `restore_receiver_key_and_perf` (`receiver.rs:783,809`) should be used consistently; add a test hook sim/verification for failure branches if feasible.
  4. Update README.md:34/54-60 and `protocol/receiver.rs:1-5` per `Plan K-A`.
- **Acceptance:** no unverified claim in docs; wired macro failure cannot silently alter device state without attempting restore; user sees accurate status.

#### Plan M-B (P0) — Macro capacity/index validation and safe naming
- **Gap:** `write_macros_and_assign` maps selected macro name to a one-byte index (`keyboard.rs:338-342`, `receiver.rs:349-355`) and encodes a 512-byte table, but UI has no capacity indication; `encode_macro_table` errors are surfaced only at write time, and device-side existing macros may shift indices when local drafts are merged (`receiver.rs:336-347`). A mismatched index would bind the wrong macro.
- **Changes:**
  1. Compute and display current encoded table size / 512-byte limit and macro count before assign; block the assign button with a clear message if encoding would overflow (reuse `encode_macro_table` in a dry-run).
  2. In receiver path, use the same merged macro list used for encoding to resolve `selected_name` index (already done in `receiver.rs:336-355`; verify and keep consistent in wired path `keyboard.rs:337-343`, where drafts are used directly — decide whether existing device macros should be merged before choosing index; if wired cannot read them, warn).
  3. Add unit tests for capacity boundary, duplicate names, empty macro, and index > u8::MAX.
- **Acceptance:** assignment cannot silently bind a wrong/out-of-range macro; user sees capacity error before any write.

#### Plan M-C (P1) — Guarded hardware verification of macro playback and remap on receiver (and wired if possible)
- **Goal:** Resolve the central contradiction (`README.md:34` vs `research/macro-profile-support.md:48-67`).
- **Procedure:**
  1. Use/refresh `--test-receiver-macro-playback` (`receiver.rs:555`), which checks the macro table is empty, creates a single-key "B" macro, assigns it to the raw A slot, calls `ensure_windows_custom_mode` (verify this runs before playback; `macSwitch=0`), captures physical key output, and restores everything. Log exact readback bytes, `perf[27]`, captured usages, and restoration hashes to `research/`.
  2. Repeat with the alternative record/assignment experiment as needed, but always restore. If still failing, cap the app's claim to "macro storage readback verified; playback unsupported/unresolved on G75 Pro" and disable physical playback promises in UI.
  3. For wired: only after identifying a macro read/verification method (or a safe restore strategy), add a guarded test; until then keep wired macro upload experimental per `Plan M-A`.
  4. Record pass/fail with date/firmware in `research/macro-profile-support.md` and update README.
- **Acceptance:** either a passing physical playback capture (then remove ⚠ and update docs) or a documented failure with honest UI/status.

#### Plan M-D (P2) — Macro editor improvements (verify M HUB parity target first)
- **Gap:** only 62 fixed key names (`macros.rs:9-71`), fixed wait presets (`macros.rs:73-80`), no mouse, no recorder, no rename/duplicate/export, no capacity meter (capacity covered P0 M-B).
- **Changes (split P1/P2 after checking official G75 Pro UI):**
  1. Low-risk local editor (P1/P2): per-step wait entry (not just presets), rename/duplicate/delete, import/export JSON, drag/reorder polish, step count display; all purely local (`local_library.rs`).
  2. Physical key recorder (P2): add a modal capturing keyboard input usages into `MacroStep::Key`; map usages to the existing 62-key list or extend using verified HID usage table; do not write device format changes without readback/verification.
  3. Mouse events / loop counts (P2): only if M HUB G75 Pro UI and receiver/wired memory layout are evidenced to support them; current evidence only proves a byte mode (1/2/4) + macro index in receiver key records (`protocol/receiver.rs:16-21`), not loop counts or mouse steps.

---

### Performance plans

#### Plan P-A (P1) — Guarded hardware verification for performance block writes
- **Gap:** only steady brightness write is hardware-verified; polling, latency, Win-lock, Mac mode, and sleep writes are all unverified (`research/assessment.md:13,29`; `README.md:60`).
- **Changes:** add guarded CLI tests in `keyboard.rs` (`--test-performance-field=<name>`) and receiver equivalents:
  - read perf 128 B, validate `5A A5` tail (`validate_performance_block`, `keyboard.rs:39`), change one field to a safe alternate (e.g., polling 3→2→3, latency 0↔2, win lock 0↔1, sleep e.g. 0→2 min→0, mac mode 0↔2 carefully preserving/restoring win lock), read back exact block, restore original perf, read back and verify; require user to optionally confirm observable effect (polling rate via USB report rate/external tool not necessary for readback acceptance; note physical semantics separately).
  - Receiver tests must wake receiver (`wake_receiver`) and restore `perf[27]` especially (affects Layer 0 binding execution).
- **Acceptance:** each field round-trips and restores; record pass/fail per transport in `research/assessment.md` and update FEATURE_PARITY.

#### Plan P-B (P2) — Investigate latency "Special" mode (`perf[3] = 3`)
- **Current:** decoder names value 3 "Special" (`keyboard.rs:706-711`), service rejects it (`keyboard.rs:83-91`), community app only knows 0/2 (`Models.swift:90-94`).
- **Action:** read-only survey of `perf[3]` across available modes/firmware; investigate official G75 Pro M HUB renderer strings (if obtainable) for a third latency mode. Only extend UI/setter if firmware accepts and returns 3 with observable behavior; otherwise remove "Special" from decode or leave as diagnostic. No speculative writes.

#### Plan P-C (P2) — Debounce (speculative)
- **Current:** generic bundle has `setDebounce`; no G75 Pro field/command known; `perf` block has undocumented bytes.
- **Action:** investigate via official G75 Pro renderer/capture; do not write unknown `perf` offsets. If a verified field exists, add to performance page with readback/rollback and hardware test following `Plan P-A`. Otherwise keep out.

---

### Profile / onboard plans

#### Plan PR-A (P0) — Atomic whole-profile apply with full rollback
- **Gap:** `keyboard.rs:254-320` and `receiver.rs:1067-1145` write performance, lighting colors, 3 layers, and RGB sequentially. A mid-way failure leaves earlier blocks applied. Each individual `modify_verified_block` only restores its own block.
- **Changes:**
  1. In `apply_profile` (wired) and `apply_profile_blocks` (receiver), first read and validate the current six blocks (perf, lighting, 3 layers, rgb) — these are already available via `read_vendor_block` / `read_assembled` / `read_key_layer_table` inside a single transaction scope.
  2. Apply target blocks in a fixed order; on any error, restore every previously written block in reverse order to the captured originals, verify each restoration, and return an error that lists both the original failure and any restore failure.
  3. Refactor so the mutex is held across read-back-snapshot → writes → rollback (avoid deadlock: call internal lock-free block helpers or structure a single transaction function; `modify_verified_block` itself doesn't lock, callers do).
  4. Optional pre-apply confirmation in `profiles.rs` warning that profile apply overwrites performance/lighting/layers/RGB.
- **Tests:** unit-test rollback orchestration using a fake writer trait or abstracted block IO; hardware test per `Plan PR-B`.
- **Acceptance:** no partial profile remains after a failed apply; restored blocks verified.

#### Plan PR-B (P1) — Guarded hardware verification of local profile apply
- **Action:** add `--test-profile-roundtrip`: capture full current device blocks into a temporary `LocalProfile`, create a modified copy (e.g., brightness or one harmless key-layer bit), apply via `apply_profile`, verify readback of all six blocks, then re-apply the captured original and verify restoration; write result summary. Repeat for receiver (wake first). Do not use real user profiles.
- **Acceptance:** pass/fail recorded; only mark profile apply verified for the tested transport/fields.

#### Plan PR-C (P2) — Onboard device profiles (protocol discovery first; hardware-risky)
- **Current:** M HUB official category includes onboard profiles; generic bundle Qhw commands 2309/2310/517/779 exist but no G75 Pro identity and no `0x4D` output report on this wired keyboard (`macro-profile-support.md:10-17`); receiver profile commands unknown (`macro-profile-support.md:129-132`).
- **Action (research phase):**
  1. Capture USB/HID traffic or analyze a G75 Pro-specific M HUB renderer/main-process module if obtainable; current installer main is V8 bytecode (`.jsc`), renderer extracted only `tips.html`/`tips` assets in local extract.
  2. Identify read-only profile metadata/slot commands first, verify with full backup/restore on receiver and wired independently.
  3. Only then design a "Device Profiles" section separate from local profiles: read slot count/names, read active slot, switch slot with explicit confirmation, verify state.
- **Guardrails:** never send Qhw opcodes to report `0x06`/`0x13` without evidence; no profile writes until readback and rollback verified. Keep local profiles working meanwhile.
- **Acceptance:** verified command + readback + restore before enabling UI; otherwise feature stays documented as unsupported.

#### Plan PR-D (P2) — Onboard profile switch key action
- **Dependency:** `Plan PR-C` must establish profile switch key code and firmware support (`switchProfile`/`SWITCH_PROFILE` in generic bundle; `SPECIAL_CHOICES` in `keyboard_layout.rs:1179-1188`).
- **Action:** after PR-C, add a verified special key action to `SPECIAL_CHOICES` (and `decode_key_code`) whose record format is read back from the device/verified write; test cycle switch with restore. Not before.

#### Plan PR-E (P2) — Whole-device factory reset (destructive; hardware-risky)
- **Current:** only layer-0 restore exists (`keyboard.rs:422-452`); community receiver protocol names write command `0x06` as reset (`Protocol.swift:19-21`) but payload and effect are unverified; wired reset command unknown.
- **Action:** research only until verified; if implemented, require two-step confirmation, offer full local backup export first, verify reset result via reads, and never auto-run from a background sync. Not planned for near-term roadmap.

#### Plan PR-F (P2) — Local profile import/export; cloud sync out of scope
- **Action:** add optional Export/Import buttons in `profiles.rs` writing/reading a JSON file via existing serde `LocalLibrary`/`LocalProfile` structs (`local_library.rs:24-36`). Validate block lengths and `raw_performance` tail on import (reuse `validate_performance_block`). Low risk, no device protocol. Cloud/game presets (`getCloudCategoryGames` in bundle) require an online service and G75 Pro support evidence; defer.

---

### Device / Battery plans

#### Plan B-A (P0) — Decode and display charging/full status
- **Gap:** `battery_status_raw` is stored in `KeyboardSnapshot` (`keyboard.rs:747`) but never used; wireless UI only shows `battery_raw`. Community G75 Pro app decodes `isCharging = b[1] >> 4 == 1`, `fullStatus = b[1] & 0x0F` (`Models.swift:132-143`).
- **Changes:**
  1. Add a pure helper (e.g., in `keyboard.rs` near `build_snapshot`) `battery_status_charging(raw: u8) -> bool` and `battery_status_full(raw: u8) -> bool/level` following community evidence, unit-tested with sample byte values.
  2. In `overview.rs:152-174,567-580,707-720` (and `ui/mod.rs:223,296` compact chip if appropriate), for wireless snapshots show "Charging" / "Charged" / percentage details using `snapshot.battery_status_raw`; keep wired "USB-C" behavior unchanged (`overview.rs:166-173`). Do not show charging claims if the read is unavailable/zero.
  3. Because charging semantics need G75 Pro confirmation: add a note in the plan/evidence register and verify with `Plan B-A` hardware check: on receiver, read battery at two charge states/levels if user can provide, compare UI to expected; if byte semantics differ, adjust helper only.
- **Acceptance:** status byte influences UI sensibly; unit tests pass; hardware behavior flagged until observed.

#### Plan B-B (P1) — Low-battery notification and threshold preference
- **Current:** visual `Low battery` at ≤15% only (`overview.rs:153-163,707-713`); community G75 Pro app alerts at 20% and 10% with notifications (`KeyboardController.swift:15-21`; README.md:5). Official M HUB alert thresholds unverified.
- **Changes:** add battery threshold constants (default 15% to match current UI, or configurable 20/10 matching community app once M HUB parity confirmed), deduplicate per discharge session, and trigger a local notification (on macOS via UNUserNotificationCenter binding or GPUI/platform notification crate; guard per platform). Keep persisted preference in local library/settings; no device writes.
- **Acceptance:** notification fires once per threshold while discharging; no spam; manual test with simulated snapshot/unit test.

#### Plan B-C (P2) — Device info / firmware version read-only discovery
- **Precondition:** no G75 Pro command documented; wired probe returns battery/perf/lighting/layers/RGB only. Generic bundle may expose device info through Qhw 0x4D (unavailable) or other vendor reports.
- **Action:** research/read-only probes only (new CLI `--probe-device-info`, capture traffic from official M HUB if available). If a read-only command returns firmware/model string, display it on Overview and use it to strengthen device identity (`Plan S-A`/`S-B`). No update actions.

#### Plan B-D (P2) — Firmware update (out of scope / high risk)
- **Action:** do not implement without signed firmware format, transport protocol, power-loss/brick recovery, and official recovery path. Remain out of scope per `README.md:36`; document as unsupported.

---

### Settings / Misc plans

#### Plan S-A (P0) — Pre-write backup and explicit device-identity notice
- **Problem:** wired VID/PID `258A:010C` is shared by unrelated keyboards (`assessment.md:9-10`), G75 Pro is not in the web catalog (`web-model-inventory.json`), and some writes (e.g., profile/key-layer/restore) can alter many bytes. The app already reads and can store all blocks.
- **Changes:**
  1. Before the first write of a session (and before destructive actions: restore layer, profile apply, macro assignment), read all readable blocks (perf 128, lighting colors 490, 3 layers 452, RGB 378; receiver macro table + perf + layers where applicable) and save a timestamped JSON backup under the user config directory (e.g., `backups/` next to `library.json`) using serde structs; show the backup path in the UI/message.
  2. Add a clear confirmation/notice for the first write per connection: "Writes are sent to the MCHOSE device at 258A:010C / 41E4:2001. Model identity is inferred; a backup was saved to …".
  3. Ensure backup capture failure prevents writes (fail closed) unless user explicitly opts to a read-only mode.
- **Acceptance:** every write path can point to a recent backup; shared-ID risk communicated; no protocol change.

#### Plan S-B (P1) — Model-registry groundwork and guards
- **Action:** centralize transport descriptors (`device/transport.rs`, `device/receiver.rs`) and add a `DeviceModel` selection layer with conservative default "G75 Pro (assumed)" and transport allow-list; add read-only model/firmware detection hook when `Plan B-C` finds a command. Keep unsupported VID/PID from being written. Do not add other models' write protocols until researched (see S-D). Acceptance: transport IDs not scattered; writes blocked for unknown IDs.

#### Plan S-C (P2) — Launch at login / menu-bar utility / notifications (UX polish)
- **Action:** optional cross-platform launch-at-login toggle and, on macOS, menu-bar/tray status showing battery and active effect (community G75 Pro app is a menu-bar utility; `community-mchosebar/README.md:1-8`, `KeyboardController.swift:14`). Add only after core parity gaps; no device protocol work besides periodic read-only battery refresh. Not verified as M HUB desktop parity.

#### Plan S-D (P2) — Multi-model support (out of G75 Pro scope)
- **Action:** not part of G75 Pro parity; would require per-model protocol modules and tested model registry per `research/assessment.md` App scope. Defer.

---

## Prioritized roadmap

### P0 — Clear, low-risk gaps to fix first (no speculative protocol writes)
1. **Tell the truth about verification state** — reconcile README/protocol comments/UI claims (`Plan K-A`, `Plan M-A` docs) so receiver/wired remap and macro physical behavior are not advertised as verified while `research/macro-profile-support.md` records failure/unverified status.
2. **Whole-profile apply rollback** — pre-read all six blocks and restore everything on partial failure (`Plan PR-A`).
3. **Wired macro safety** — label wired macro upload experimental, add recoverable backup/rollback or disable default path; add macro capacity/index validation (`Plan M-A`, `Plan M-B`).
4. **Restore Layer label/safety** — stop zeroing Fn/Fn2 while claiming factory defaults; rename to Clear Layer and confirm (`Plan K-C` P0 portion).
5. **Lighting gating/validation** — hide/reject multi-color on unsupported effects (Rainbow/Off/Custom/15–17) and validate brightness against the current 0–100 range (`Plan L-A`).
6. **Battery charging/full status** — decode existing `battery_status_raw` and show it for wireless, with unit tests (`Plan B-A`).
7. **Pre-write backup + device-identity notice** — fail-closed backup of all readable blocks before writes, given shared VID/PID (`Plan S-A`).

### P1 — Guarded hardware verification and hardening / straightforward enhancements
1. **Hardware verification suite** (one guarded CLI test per area, each reading back and restoring full blocks): wired + receiver lighting effects/speed/color/fill-all (`Plan L-C`, `L-D`), performance fields (`Plan P-A`), key remap and Mac preset (`Plan K-B`, `K-D`), local profile apply (`Plan PR-B`), receiver macro playback (`Plan M-C`). Record exact evidence in `research/` and update ⚠ statuses.
2. **Resolve the macro/remap contradiction** — run `ensure_windows_custom_mode` playback/remap test (`Plan M-C`, `K-B`); if still failing, document and disable physical-playback promises; if passing, update docs/UI.
3. **Mac preset transactional wrapper** (`Plan K-D`).
4. **Fn/Fn2 default baseline capture** for legitimate factory restore (`Plan K-C` P1).
5. **Low-battery notifications** with configurable thresholds matching community app 20/10 pending official confirmation (`Plan B-B`).
6. **Macro editor basics** (local): capacity meter (already P0), per-step wait entry, rename/duplicate/import/export (`Plan M-D` P1 portion).
7. **Model registry / write guards** (`Plan S-B`).
8. **Per-key RGB fill-all verification** and minimal editor additions only after confirming M HUB G75 Pro Custom UX (`Plan L-D`).

### P2 — Speculative, protocol-unknown, hardware-risky, or out-of-scope
1. **Onboard profiles / profile switch key / whole-device factory reset** — require protocol discovery and verified readback/rollback; do not guess (`Plan PR-C`, `PR-D`, `PR-E`).
2. **Firmware version/info and firmware update** — read-only research first; update stays out of scope (`Plan B-C`, `B-D`).
3. **Debounce** — speculative field/command (`Plan P-C`); **latency Special** investigation (`Plan P-B`).
4. **Music-rhythm lighting** — unknown G75 Pro protocol (`Plan L-E`); **multi-device lighting sync** out of scope (`Plan L-F`).
5. **Rich macro recorder** (physical key capture, mouse events, loop counts) and **arbitrary key/combos** — only after confirming G75 Pro M HUB UI/protocol (`Plan M-D`, `K-E`).
6. **Richer per-key RGB editor** (multi-select, eraser, color picker, copy/paste) (`Plan L-D` P2).
7. **Input/key tester UI** (`Plan K-F`), **local profile import/export/cloud** (`Plan PR-F`), **launch-at-login/menu-bar utility** (`Plan S-C`), **multi-model support** (`Plan S-D`).
8. **Magnetic/Hall-effect features** (Rapid Trigger, DKS, SOCD, TGL, MT, RS, LT, calibration) and **Qhw 0x4D channel** remain **not applicable** to this G75 Pro protocol; do not implement without new hardware/model evidence.

---

## Quick gap summary (top items to communicate)

- **Biggest parity gap:** onboard device profiles (read/switch/write), onboard profile-switch key, and whole-device factory reset are **Missing** and have **no identified G75 Pro command path**; firmware update/info likewise.
- **Biggest correctness/honesty risk:** receiver macro playback and remap read back correctly but **failed physical tests** in `research/macro-profile-support.md`, contradicting `README.md:34`; wired remap/macro/profile/effect/performance writes are implemented but **not behaviorally verified** on this keyboard (only steady brightness and LED-1 RGB self-tests passed).
- **Clear low-risk code gaps:** unsupported-effect multi-color toggle / brightness range validation (`lighting.rs`, `keyboard.rs`); Fn/Fn2 "Restore Layer" zeroes layers while saying factory defaults (`keys.rs`, `keyboard.rs`, `receiver.rs`); battery charging/full byte captured (`battery_status_raw`) but not displayed (`overview.rs`); multi-block profile apply and Mac preset are not atomic; wired macro upload has no readback/rollback; no pre-write backup/identity guard for a shared USB ID.
- **Evidence boundary:** official web catalog lists `G75 V2`, not `G75 Pro` (`web-model-inventory.json`: `g75_pro_listed: false`); feature names for G75 Pro are inferred from the official support-category summary (`research/assessment.md:17`), the community G75 Pro app (`research/community-mchosebar`), and the generic web bundle. Treat every ⚠ row as "needs hardware confirmation," not as shipped parity.
