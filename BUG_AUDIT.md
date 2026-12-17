# MCHOSE Control — Source Audit

**Scope:** full read-only review of `src/**/*.rs`, `Cargo.toml`, `scripts/bundle-macos.sh`, `README.md`, and the relevant files in `research/` (community protocol references and protocol notes). No source files were modified and no hardware-mutating CLI flags were run.

**Snapshot:** working tree as of 2026-12-17 (HEAD `a117d6a` plus uncommitted local changes to `src/services/{keyboard,receiver}.rs`, `src/ui/**`, `DESIGN_GUIDE.md`). Line numbers refer to this snapshot.

**Tooling:** `cargo test --quiet` passes (4 tests: macro request, key-write chunks, low-nibble reply parser, performance/light-color packets). `cargo clippy --quiet` reports only style/dead-code warnings (`device_label`/`battery_status_raw` never read, unused `Inspect` variant, collapsible `if`s, etc.); those are not listed as bugs below.

## Summary

| Severity | Count | Meaning |
|---|---:|---|
| Critical | 1 | Data corruption / destructive hardware write without recovery |
| High | 3 | Functional bug that breaks a documented behavior or corrupts UI/device state |
| Medium | 11 | Edge case, partial-failure state, unsafe assumption, or wrong-but-recoverable behavior |
| Low | 6 | Cleanup, UX truthfulness, docs, minor state bugs |

---

## Top 10 to fix first

1. **C-1** — Wired macro upload overwrites the entire device macro table with local drafts only and never verifies or rolls it back. This can permanently delete macros.
2. **H-1** — Wired Layer-0 remaps save and verify, but do not switch `macSwitch` to 0; in Mac mode the remap is physically inert while the UI promises the switch.
3. **H-2** — Mac/Windows layout presets are multi-step and non-atomic; a failure halfway leaves a mixed modifier layout.
4. **H-3** — `run_control_action` does not check `reading_state`; a sync and an action can race and overwrite each other's snapshots.
5. **M-11** — Wired writes are dispatched to any `258A:010C` FF00 device even though the USB ID is shared and no model check is performed.
6. **M-1** — Per-key RGB treats key-layer slot numbers (0–95) as LED indices (0–125) with no key↔LED map; painting/readout can target the wrong LED.
7. **M-3** — Receiver reply parsing discards the layer/page high nibble and accepts replies from the wrong layer/page.
8. **M-7** — Per-key RGB failures on receiver (and wired Fill All) leave the keyboard in Custom mode (21) because the enabling performance write is never rolled back.
9. **M-6** — Profile apply writes six blocks without whole-profile rollback; a mid-profile failure leaves earlier blocks applied.
10. **M-4** — "Restore Layer" on Fn/Fn2 writes an all-zero 113-record layer because no Fn/Fn2 defaults exist, while claiming factory defaults were restored.

---

# Findings by severity

## Critical

### C-1. Wired macro upload is destructive and unverified

- **Severity:** Critical
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/keyboard.rs:322-385` (key lines `341-356`)
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/protocol/keyboard.rs:96-117`
  - UI claims: `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/keys.rs:323-326`, `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/macros.rs:838-848`
- **What happens:** On the wired transport, `write_macros_and_assign` converts only the local library `drafts` into sequences (`341-344`), encodes them starting at table offset 0 (`351`), and sends them with `send_macro_block` (`356`, command `0x05`, zero-padded to 512 bytes). It never reads the device's existing macro table, never merges existing device macros, never reads the macro table back, and performs no rollback if the subsequent key-layer write or `macSwitch` write fails. `send_macro_block` succeeds as soon as `send_feature_report` returns (`protocol/keyboard.rs:131-145` in `send_config_payload`); there is no ACK or readback.
- **Why wrong (evidence):**
  - The receiver implementation does the safe version: it reads `read_complete_macro_table` (`src/services/receiver.rs:335`), decodes and merges drafts by name (`339-346`), writes and reads the full table back (`360-379`), and rolls back every touched block — macro table, key layer, performance — and verifies each restoration (`411-466`).
  - The wired path has none of that. Any macro present on the keyboard but absent from the local `library.json` is erased. If the macro upload succeeds and the key-layer `modify_verified_block` (`358-369`) or the `macSwitch` write (`370-383`) fails, the error message says the action failed, but the new macro table remains and the old key assignment/performance state may be partially changed.
  - The UI messages say the macro is "assigned to key and verified" and "saved, bound to target key, and verified by readback", which is not true for the macro table on wired.
- **Minimal fix:** Before writing, read the device macro table, decode it with `decode_macro_table`, merge the local drafts by name exactly like the receiver path (or refuse if the table cannot be read), then write and read back the complete 512-byte table and compare. Put the macro write, key-layer write, and `macSwitch` update into one rollback unit that saves the originals and verifies their restoration before returning any error.

---

## High

### H-1. Wired Layer-0 remaps do not switch `macSwitch` to 0

- **Severity:** High
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/keyboard.rs:208-230`
  - Receiver comparison: `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:920-934` (`930-933`)
  - UI notice: `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/keys.rs:646-657`
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/README.md:32-34`
- **What happens:** Wired `set_key_mapping(layer, index, code)` writes and verifies the layer block only. It does not touch performance byte 27 (`macSwitch`). The receiver path calls `ensure_windows_custom_mode(&device)` after a Layer-0 write. The Keys page notice states: "Applying any Layer 0 remap automatically switches macSwitch to 0 (Windows/Custom Mode) so your binding executes physically."
- **Why wrong (evidence):** The receiver code itself documents the hardware behavior: "G75 Pro firmware ignores Layer 0 custom bindings/macros while macSwitch != 0" (`src/services/receiver.rs:406`). The same rule is stated in `README.md:34`. On wired, when the keyboard is in Mac mode, a Layer-0 remap is written and read back successfully (so the UI reports success) yet does not take effect physically. The promise in the notice is also false.
- **Minimal fix:** After a verified Layer-0 key write, update the performance block with `block[27] = 0` through `modify_verified_block` (as wired macros do at `keyboard.rs:370-383`). Prefer doing this before or inside the same rollback transaction as the key write, and on the receiver path include the mode write in the same transaction so a failed mode switch does not leave a half-applied remap. If the mode write fails, restore the original key layer.

### H-2. Mac/Windows layout presets are non-atomic multi-step sequences

- **Severity:** High
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/keyboard.rs:235-252`
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:1046-1065`
- **What happens:**
  - `apply_mac_custom_layout` first switches to Windows/Custom mode (`set_mac_mode(false)` / `ensure_windows_custom_mode`), then performs two independent verified key writes: slot 11 → Option (`[0,4,0,0]`), slot 17 → Command (`[0,8,0,0]`).
  - `restore_win_modifiers` performs two independent verified key writes (slot 11 → Win, slot 17 → Alt) and does not switch or check the OS mode.
  - Each helper has its own readback/rollback, but there is no rollback across steps.
- **Why wrong (evidence):** If the second key write fails (timeout, readback mismatch, restore error), the first write has already succeeded and remains applied, and the mode has already been changed. The user ends up with a mixed layout (e.g., Option on slot 11, original modifier on slot 17) and an error. `restore_win_modifiers` in Mac mode writes Layer 0 while `macSwitch` is still non-zero, so the restored bindings are stored but inert for the same reason as H-1.
- **Minimal fix:** Create one transaction per preset: capture the performance block and Layer-0 table once, mutate all three fields in memory, write both blocks, verify both, and on any error restore and verify both originals. Ensure the layout presets leave the keyboard in Windows/Custom mode (`macSwitch = 0`) or explicitly state the requirement.

### H-3. UI action and sync race on shared state

- **Severity:** High
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/components.rs:25-65`
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/mod.rs:67-97` (`trigger_sync_state` guards both flags at line 68)
  - Sync/refresh buttons: `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/mod.rs:493-522`
- **What happens:** `run_control_action` rejects a new action only when `action_busy` is set (`components.rs:32-36`); it does not check `reading_state`. `trigger_sync_state` refuses to start when either `reading_state` or `action_busy` is set, but the UI button is still clickable and the action path ignores `reading_state`.
- **Why wrong (evidence):** Sequence: a sync starts (`reading_state = true`) and is reading blocks on the background executor; the user clicks an action (allowed because `action_busy` is false). Both device operations run concurrently. Because `trigger_sync_state` started first, its older snapshot can complete last and overwrite `device_state`/`brightness` with pre-action values after the action's own refresh stored the new values. Conversely, an action can overwrite a newer sync snapshot. The actual device calls are serialized by the service mutexes, but the UI updates are not versioned, so the displayed state can silently revert, and the user can issue an operation while a sync is in progress. Both completions unconditionally set `state_message` to "Synced with live keyboard state." (`components.rs:52`, `ui/mod.rs:85`).
- **Minimal fix:** In `run_control_action`, guard on `this.reading_state || this.action_busy` and return the "Wait for the current keyboard operation to finish." message (or disable the buttons while busy). Give each sync/action a monotonically increasing request id and ignore completions whose id is older than the latest completed state; or move both paths into one serialized queue.

---

## Medium

### M-1. Per-key RGB conflates key-layer slot numbers with LED indices

- **Severity:** Medium (protocol mapping unverified; likely wrong LED in UI and on device)
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/components.rs:250-254` (`led_colors.get(key.slot)`, `selected_led == key.slot`)
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/lighting.rs:849-858` (`let slot = key.slot; set_per_key_color(slot, brush)`), `1049-1053` (`selected_slot`)
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:956-970`, `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/keyboard.rs:464-475`
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/keyboard_layout.rs:20-766` (82 physical keys with raw key-layer slots 0–95)
  - Evidence for the two index spaces: `/Users/ajju/Desktop/Projects/mchose-g75-control/research/community-mchose-linux/docs/KEYBOARD.md:171-178` (126 LEDs in a flat arrangement; 3×126 RGB bytes), `/Users/ajju/Desktop/Projects/mchose-g75-control/research/macro-profile-support.md:35-75` (raw key-layer slot order: A=9, B=34, …, arrows up to 95)
- **What happens:** The RGB table is 126 LEDs (`DIY_LEN = 126`). The app treats the key-layer slot number (`key.slot`, max 95) as the LED index everywhere: it reads `led_colors[key.slot]` for the key's LED bar, and when the user paints a key it sends `key.slot` to `set_per_key_color(index, rgb)`, which writes byte `index` in each 126-byte channel. LEDs 96–125 are never reachable from the UI. The status chip calls this "slot XX".
- **Why wrong (evidence):** There is no code, test, or research note showing that the 126-LED table is indexed by the key-layer slot/record order. The key-layer table has 96 layout positions/113 records, the LED table has 126 "灯珠" in a flat layout (`KEYBOARD.md:173-178`), and the only hardware test touched LED index 1, not a mapped physical key (`README.md:50`). With two different key spaces, clicking the physical A key paints LED index 9, which has no evidenced relation to the LED under A; the LED bars shown next to keys can likewise display another key's LED. Also `selected_led` is initialized to 9 and the "LED" fallback label at `lighting.rs:868-870` suggests LED indices outside the physical key list were anticipated, but no picker exists for them.
- **Minimal fix:** Establish and add a verified `key.slot` → LED-index mapping (per transport if they differ) and use it consistently for readout and writes, or expose a raw LED 0–125 picker and label the values as raw LED indices instead of key slots. Until verified, do not describe this UI as painting the clicked key's LED.

### M-2. Panic in `read_key_layers` on 452–503-byte payloads

- **Severity:** Medium (panic; CLI-only path)
- **Location:** `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:291-314` (guard at `291`, slice at `314`)
- **What happens:** `read_key_layers` only rejects `bytes.len() < KEY_DATA_LEN` (`KEY_DATA_LEN = 452`, `receiver.rs:10`) and then unconditionally slices `&bytes[KEY_DATA_LEN..504]`. A payload of 452–503 bytes triggers an out-of-bounds panic.
- **Why wrong (evidence):** The length check and the slice end (`504`) do not agree. The function is used by the hidden CLI flag `--probe-receiver-keymap` (`src/app.rs:34-38`), so a malformed, truncated, or changed receiver reply can crash the process instead of printing the diagnostic it is meant to print. The UI path (`read_key_layer_table`, `receiver.rs:1285-1307`) does require exactly 504 bytes, so the UI is not affected directly.
- **Minimal fix:** Replace the guard with `if bytes.len() < 504 { ... continue; }` (or slice with `bytes.get(KEY_DATA_LEN..504)` and print the actual tail length). Use the same constant for both checks.

### M-3. Receiver replies do not validate layer/page high nibble

- **Severity:** Medium
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/protocol/receiver.rs:102-147` (comment at `113-114`; `length = data[3] & 0x0f` at `115`; `ReceiverPacket` at `149-157` has no layer/page field)
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:1423-1449` (acceptance by command only), `1285-1307` (`read_key_layer_table`), `1254-1283` (`read_complete_macro_table`)
- **What happens:** Reply byte 3 has a high nibble that the code's own comment says carries the key layer / macro page. `parse_packet_any` masks it off (`data[3] & 0x0f`) and stores no field for it. `read_receiver_payload_with_request` accepts any reply whose command byte is in `accepted_replies` and whose count is consistent; it never checks that the high nibble matches the requested layer (`layer << 4` in `protocol/receiver.rs:55`) or macro page 0.
- **Why wrong (evidence):** A delayed reply from an earlier layer or page request that arrives during a new request has the same command (`0x41` for every layer, `0x43` for every macro page) and can be counted into the current `packets` map. If it is a complete stale reply, the function returns the other layer's data as the requested layer; if just some packets are stale, the reassembled table mixes data from two layers/pages, then verification or rollback acts on the wrong baseline. The `count` consistency check only catches a valid reply with a different packet count.
- **Minimal fix:** Store the high nibble in `ReceiverPacket` (e.g., `layer_or_page: u8`), pass the expected nibble into `read_receiver_payload_with_request` from each caller (`layer << 4` for key layers, `0` for macro page 0), and ignore replies whose nibble does not match. Add a unit test for a mismatched-layer reply.

### M-4. "Restore Layer" on Fn/Fn2 wipes all 113 key records

- **Severity:** Medium
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/keys.rs:194-215` (entries only built for `target_layer == 0` at `196-203`; otherwise empty `Vec`)
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/keyboard.rs:422-452` (`block.fill(0)` at `435-436`)
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:1009-1044` (`let mut updated = vec![0u8; KEY_DATA_LEN]` at `1022`)
- **What happens:** On Layer 0, Restore Layer fills the table with `G75_PRO_KEYS` default codes. On Fn and Fn2, `entries` is empty, and both service paths write an all-zero 113-record table. The UI progress/success text says "Restoring layer defaults…" / "Layer restored to factory defaults and verified." (`keys.rs:205-209`). `keys.rs:352-356` and `400-405` also define the per-key "Reset to Factory Default" code for non-zero layers as `[0,0,0,0]`.
- **Why wrong (evidence):** There is no Fn/Fn2 default table anywhere in the app; only Layer-0 defaults exist in `G75_PRO_KEYS` (`keyboard_layout.rs:20-766`). The operation therefore erases every current remap on Fn/Fn2 rather than restoring captured/default data, and there is no confirmation, snapshot, or undo for layers 1/2. If zero means "unset/inherit" that may be the intended reset, but that semantics is not established in the repo (`research/macro-profile-support.md` only observes the default Layer-0 table); if it is not, this destroys all Fn/Fn2 mappings.
- **Minimal fix:** Do not offer a "Restore Layer" factory action for layers 1/2 until a real default table or per-layer snapshot exists; relabel them "Clear Layer" with a confirmation that makes clear the entire layer will be zeroed, or capture the restored table as a rollback-able backup before clearing.

### M-5. Receiver writes are read back with no settle delay

- **Severity:** Medium
- **Location:** `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:1219-1252` (`modify_receiver_verified`), with `write_receiver_packets` at `1320-1365`; compare `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/keyboard.rs:554-592` (350 ms sleeps after write and restore)
- **What happens:** `modify_receiver_verified` writes packets, then immediately calls `read_assembled`/`read_receiver_payload` for the readback; after restoring the original it reads back immediately again. There is no sleep or retry loop. `write_receiver_packets` waits only for an ACK packet per chunk.
- **Why wrong (evidence):** The wired path deliberately sleeps 350 ms after a write and after a restore (`keyboard.rs:572-574, 580-582`), and `research/community-mchose-linux/docs/KEYBOARD.md` §8.5 says to wait about 350 ms before reading back because the firmware commit takes time. Receiver ACK means the packet was accepted, not that the table has been committed. A readback issued too early can return old bytes, causing a false "readback failed" error; the restore path has the same race, so a rollback may also fail verification or, worse, be reported as unverified while it eventually takes effect.
- **Minimal fix:** Sleep ~200–350 ms (or a value verified for the receiver) after `write_receiver_packets` before readback, and after the restore write before verifying. Alternatively poll readback with a short timeout/retry rather than a single immediate read.

### M-6. Profile apply is not atomic across blocks

- **Severity:** Medium
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/keyboard.rs:254-320` (performance → lighting → three layers → RGB, each via `modify_verified_block`)
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:1067-1129` (performance → lighting colors → three layers → RGB; per-layer rollback only at `1104-1117`)
  - UI success claim: `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/profiles.rs:139-149`
- **What happens:** Applying a saved profile writes six hardware blocks one after another. Each block has its own readback/rollback, but there is no profile-level snapshot/rollback. If, for example, layer 1 fails after performance, lighting, and layer 0 succeeded, those three blocks remain changed; the error returned mentions only the failing layer (and even says that block was restored). The UI success text promises "Profile applied and verified across all blocks." The receiver layer rollback at `1107-1116` also discards the restore write result (`let _ = write_key_layer(...)`) before returning "restored original".
- **Why wrong (evidence):** The rollback granularity is one block per `modify_verified_block` call (`keyboard.rs:554-592`). Nothing captures the other blocks' originals before the next block starts. On a partial failure the keyboard is in a blend of the old and new profile, which is exactly the state multi-block verification is supposed to avoid; the UI has no way to know which subset was applied because the returned error string only describes the failing block. There is also a race window where a failure in the final RGB write leaves the previous five blocks applied.
- **Minimal fix:** At the start, read and keep all six original blocks (performance, lighting colors, three key layers, per-key RGB). Apply and verify each; on any failure, restore in reverse order every block that was touched (including the failing block if partially written), verify the restores, and include any restore failures in the error. Only return success after all six verify.

### M-7. Per-key RGB failure leaves Custom mode (21) enabled

- **Severity:** Medium
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:936-972` (`set_per_key_color`), `974-1007` (`set_all_per_key_colors`)
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/keyboard.rs:387-420` (`set_all_per_key_colors`), `454-525` (`set_per_key_color`, manual restore at `499-522`)
  - UI notice: `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/lighting.rs:990-1005`
- **What happens:** All per-key RGB operations first modify the performance block to set `block[9] = 1` and `block[10] = 21` (Custom mode). On receiver (`set_per_key_color` and `set_all_per_key_colors`) and on wired Fill All (`set_all_per_key_colors`), the original performance block is not kept after that first `modify_receiver_verified`/`modify_verified_block` returns; if the following RGB readback/restore fails, the function returns an error but the keyboard remains in custom lighting mode 21 with the previous RGB data. The wired single-key `set_per_key_color` does capture `original_perf` and restores it on failure, but its failure message at `keyboard.rs:516-523` always says "Per-key RGB readback failed" even when the RGB write itself failed, and the restore only happens when `updated_perf != original_perf` (correct, since if already custom mode nothing changed).
- **Why wrong (evidence):** `modify_receiver_verified` restores only the block it wrote; after it returns `Ok`, its knowledge of the original is gone. When the second call (RGB) fails, nothing restores performance. The user sees an error and reasonably expects the previous lighting effect to remain active; instead the lighting effect has changed to Custom (21), which with old/unpainted RGB data can leave most LEDs dark or show stale colors on the next sync.
- **Minimal fix:** Before enabling Custom mode, save the original performance block; if any subsequent RGB write/readback/rollback fails, restore and verify the performance block (and report any restore failure). Update the wired single-key error text to distinguish a write failure from a readback failure.

### M-8. Receiver rollback failures are silently discarded

- **Severity:** Medium
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:1036-1043` (`restore_layer_defaults`)
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:1153-1165` (`ensure_windows_custom_mode`)
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:1106-1117` (`apply_profile_blocks` per-layer rollback)
- **What happens:** In the failure branches, the rollback write is issued with `let _ = write_key_layer(...)` and its result and readback are ignored. The function then returns an error whose text asserts the previous layer was restored: "previous layer restored" (`1041-1043`), "Profile key layer {layer} readback differed; restored original." (`1116-1117`). `ensure_windows_custom_mode` likewise discards `write_key_layer` failure during its rollback (`1163`).
- **Why wrong (evidence):** A rollback write can fail for the same reasons the forward write failed (USB unplug, timeout, rejected block). Without reading back and checking the restore, the app reports the layer as restored when it may be left partially or fully modified. This contradicts the safety invariant used elsewhere in the same file (`write_macros_and_assign` checks each rollback and reports "restore needs attention", `receiver.rs:440-476`).
- **Minimal fix:** Verify every rollback by calling `read_key_layer_table` and comparing the data; include the rollback error/readback mismatch in the returned message (e.g., "restore could not be confirmed: ..."). Apply the same verified rollback helper used by `write_macros_and_assign`.

### M-9. Macro wait steps are dropped or overwritten during conversion

- **Severity:** Medium
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:481-515` (Key at `488-503`, Delay at `504-508`)
  - UI wait insertion: `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/macros.rs:587-612` (and step rendering `174`, `492`)
- **What happens:** `local_macro_to_sequence` emits two events per `MacroStep::Key`: a press event with `delay_ms = draft.default_delay_ms` and a release event with `delay_ms = 0` (`491-502`). A `MacroStep::Delay(ms)` overwrites `events.last_mut().delay_ms` (`504-508`). Consequences:
  - A Delay before the first Key is silently discarded (`events` is empty).
  - Two consecutive Delay steps keep only the second (each overwrites the same last event).
  - A Delay after a Key replaces that key's press delay (the default tap delay or previous wait) instead of adding to it; the release event always has 0 delay.
  - The UI allows a wait chip anywhere, including as the first step, and shows it as "Wait {ms}ms", leading users to believe the programmed order is preserved.
- **Why wrong (evidence):** The step model is a linear list (`LocalMacro.steps`), but the conversion only supports a delay attached to the immediately preceding event and cannot represent a leading delay or additive waits. The programmed macro timing therefore differs from what the step editor displays. Example: steps `[Delay(500), Key("A")]` encodes a press with `default_delay_ms` and a release with 0; the 500 ms is lost. Steps `[Key("A"), Delay(100), Delay(250)]` encodes only 250 ms on the press.
- **Minimal fix:** Define explicit delay semantics and encode them faithfully. At minimum, attach a leading Delay to the first Key's press event, reject or merge consecutive delays, and decide whether a wait after a Key adds to the existing delay or is emitted after the key-up event; validate the step list before saving so unsupported placements produce an error instead of silent loss.

### M-10. Post-action state refresh failure is treated as success with stale UI

- **Severity:** Medium
- **Location:** `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/components.rs:39-57`
- **What happens:** After `action()?` succeeds, the task runs `let refreshed = read_control_state().ok();` (`41`). If the refresh fails, the outer match receives `Ok(None)` (`55-57`), sets `action_busy = false`, and only sets `control_message = success`. It does not update `device_state`/`brightness`, does not set `state_message`, and does not mention the refresh failure.
- **Why wrong (evidence):** `read_control_state` can fail (device unplugged during operation, timeout, readback of another block fails). The action itself may have succeeded, but the displayed snapshot is now stale: selected lighting mode, brightness, latency, and key labels remain the pre-action values while the message says "saved and verified". Because `Ok(None)` and `Ok(Some(snapshot))` differ only in whether `device_state` was updated, the user has no indication that the UI no longer reflects the device. The message even avoids updating `state_message` to "Synced" in that branch, but the global status/footer only reflects `control_message`.
- **Minimal fix:** Keep the refresh result as `Result<KeyboardSnapshot, String>` and, on `Ok(Err(error))`, set `control_message` to "Action succeeded, but refreshing device state failed: {error}. Click Sync Keyboard." (or trigger an automatic retry) instead of reporting a clean success. Optionally mark `device_state` as stale.

### M-11. Wired path accepts any keyboard with the shared `258A:010C` ID

- **Severity:** Medium (wrong-target hardware write risk)
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/device/transport.rs:3-16` (`has_wired_device`/`open_wired_device` match only VID/PID and usage page `0xFF00`)
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/device/discovery.rs:51-76` (permission check uses the same ID pair; UI label says "shared USB ID; model protocol checked separately")
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/research/assessment.md` (states `258A:010C` is shared by unrelated keyboards and the G75 Pro identity is not established)
- **What happens:** Every wired read/write selects the first HID collection with `vendor_id == 0x258A && product_id == 0x010C && usage_page == 0xFF00`. There is no product-string check, feature-report signature check, or model probe before issuing configuration writes (`send_performance_block`, key layers, RGB, macros, profiles). If both a G75 Pro and another `258A:010C` keyboard are connected, the first match is used; if only a different compatible-ID device is connected, the app will still treat it as the target and write full configuration blocks using the K99/G75 layout.
- **Why wrong (evidence):** The repository's own assessment warns that `258A:010C` does not identify the retail model and the current official catalog does not list G75 Pro. The discovery code already knows this ("shared USB ID; model protocol checked separately"), but the transport layer does not perform that separate check. The receiver VID/PID (`41E4:2001`) is also treated as G75 Pro without a model query, although at least the app refuses multiple receiver interfaces (`device/receiver.rs:24-29`).
- **Minimal fix:** Before enabling writes (or before selecting the device), read the performance block and verify the expected signature/structure (`[126..128] == [0x5A, 0xA5]` is already checked by `validate_performance_block` but only after the block is read, and not before opening each target), plus any other model-specific evidence available. Require the wired device label/product string to match or require explicit user confirmation when only the shared ID is available; if multiple wired candidates exist, refuse rather than taking the first (`open_wired_device` currently uses `.find`, not a uniqueness check like `open_receiver`).

---

## Low

### L-1. Error status inferred from substrings is brittle and misses real errors

- **Severity:** Low
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/mod.rs:317-320`
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/overview.rs:139-141, 379-381`
- **What happens:** The global status dot treats `control_message` as an error if it contains `"failed"`, `"Err"`, `"Timeout"`, or `"not "`. The overview `sync_failed` flag uses a different set (`"Timeout"`, `"failed"`, `"denied"`).
- **Why wrong (evidence):** Concrete failure strings such as `"No 258A:010C vendor HID collection (FF00) found"` (`transport.rs:16`) or `"No MCHOSE 2.4 GHz receiver found ..."` (`device/receiver.rs:20-22`) contain none of the overview's three substrings, so the Overview page renders a found/connected-style state (`overview.rs:740-760`) rather than "not synced/read failed". Other error texts can also avoid all listed tokens. Conversely, any benign message containing `"not "` (e.g., an informational sentence) would flip the global dot to error. Both heuristics diverge and are not tied to actual operation results.
- **Minimal fix:** Store an explicit status (e.g., `StatusKind::{Idle, Busy, Ok, Error}`) alongside `control_message`/`state_message` and derive colors/labels from it; never inspect human-readable text for control flow.

### L-2. Hardcoded "Readback verified" claims are not always true

- **Severity:** Low
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/mod.rs:106-109` (initial `control_message`: "Ready · every hardware write is verified with full-block readback.")
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/mod.rs:570-579` (footer always renders "Readback verified")
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/keys.rs:323-326`, `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/macros.rs:838-848`
- **What happens:** The footer permanently claims "Readback verified" regardless of whether the last operation succeeded, is pending, has never run, or was only partially verified. The startup message promises every hardware write is verified, while the wired macro upload (C-1) does not read back the macro table and multi-block operations (M-6) can be partially applied.
- **Why wrong (evidence):** The footer is a static `.child("Readback verified")` with no condition (`ui/mod.rs:578`). Success strings from actions are passed statically to `run_control_action` (e.g., "Macro assigned to key and verified."), so they appear even when the underlying implementation did not verify that block. This misleads users about the safety guarantee.
- **Minimal fix:** Drive the footer from the last operation/verification result (e.g., "Verified", "Not verified", "Idle", "Action failed"), and only pass success messages that correspond to a verification actually performed by the service.

### L-3. README / module docs contradict current behavior and research evidence

- **Severity:** Low (documentation correctness/safety expectations)
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/README.md:34` vs `README.md:54-56`
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/protocol/macro_table.rs:1-7`
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/README.md:33` vs `README.md:48` and `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/mod.rs:48`
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/README.md:50` vs `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/components.rs:41`
- **What happens:**
  - `README.md:34` says "Receiver macros: verified end-to-end on physical G75 Pro hardware", while `README.md:54-56` and `research/macro-profile-support.md` say write support is not confirmed, an upload was acknowledged without changing the table, and a temporary A→B remap still produced A physically.
  - `macro_table.rs:4-7` says "G75 Pro receiver write persistence is still being verified against the physical device", directly contradicting `README.md:34`.
  - `README.md:33` says key mapping "exposes all 96 G75 Pro key slots", but the Keys and Macros pages only offer the 82 entries in `G75_PRO_KEYS` (`keyboard_layout.rs:20-766`), and the page description itself says "82 physical keys" (`ui/mod.rs:48`). The remaining slots are only reachable via raw profile data, not the UI.
  - `README.md:50` says the UI reports completion after only the changed block's readback rather than rereading all blocks; current `run_control_action` calls `read_control_state()` after every action, which rereads all seven blocks (`components.rs:41`, `keyboard.rs:646-660`).
- **Why wrong (evidence):** These are mutually inconsistent descriptions of the same repository and conflict with the research file that documents the failed physical playback experiment. A reader relying on README:34 could believe receiver macro writes are safe and effective when the project's own research note says playback failed.
- **Minimal fix:** Rewrite the README status bullets to match `research/macro-profile-support.md` (implemented vs behaviorally verified), align `macro_table.rs` docs, state the actual UI coverage (82 physical keys of 96 layout slots), and update the UI/readback description to match the current all-block refresh behavior.

### L-4. Receiver merged macro index vs UI active-index comparison

- **Severity:** Low
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:335-351`
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/keys.rs:307-313`
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/components.rs:276-281`
- **What happens:** The receiver path reads existing device macros, decodes them, merges the local drafts, then selects `macro_index` as the position of `selected_name` in the merged list (`receiver.rs:335-351`). That merged index is what is written into the key record. The Keys page "Bind Macro" active check compares `usize::from(code[3])` with the local library index (`keys.rs:312`), and the keyboard sub-label displays `M{code[3]}` (`components.rs:280`).
- **Why wrong (evidence):** If the keyboard already contains macros that are not in the local library (or in a different order), the merged index differs from the local library index. The key's binding can be correct on hardware while the UI highlights the wrong library macro button and shows an `M#` that does not correspond to the local macro list. This is a state/UX bug rather than a write bug, and only occurs when existing device macros and local library indices diverge.
- **Minimal fix:** Record the device macro table/index mapping after read/merge (or display macro names from the device table). Compare the active binding against the resolved device index for the selected macro, or look up the bound index in the last read macro table and show the macro name.

### L-5. Non-`2` `macSwitch` values are displayed as Windows in the UI

- **Severity:** Low (protocol semantics partly unverified; see also Unverified protocol assumptions)
- **Location:**
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/performance.rs:6, 79-86, 161-164, 227-230, 261`
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/mod.rs:305-311`
  - `/Users/ajju/Desktop/Projects/mchose-g75-control/src/ui/pages/profiles.rs:136`
  - Contrast: `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/receiver.rs:406` ("while macSwitch != 0"), `keyboard.rs:371-378` (resets any-stored-mode via write), and `/Users/ajju/Desktop/Projects/mchose-g75-control/research/community-mchose-linux/src/keyboard/protocol.rs` (`MAC_SWITCH_ON: u8 = 1`)
- **What happens:** The UI considers Mac mode active only when `mac_mode == 2`. Any other stored value, including `1`, renders as "Windows / Custom"/"Win mode" and leaves the Mac mode chip unselected. The receiver macro code treats any `perf[27] != 0` as non-Windows mode and forces it to `0` before binding macros. Community sources disagree on the Mac value (mchosebar uses `2`; the Linux K99 implementation uses `MAC_SWITCH_ON = 1`).
- **Why wrong (evidence):** The app's own write path uses `2` for Mac (`keyboard.rs:98-105`) and `0` for Windows, but it never verifies that the G75 Pro has no other nonzero "Mac/custom" state. In snapshot/overview code the test is equality with `2`, while the macro activation logic uses `!= 0`. If the device stores `1` or another nonzero value, the UI reports the wrong OS mode while macro/layer logic treats it as Mac. This is a consistency bug at minimum; the exact value must be verified for G75 Pro.
- **Minimal fix:** Centralize `macSwitch` interpretation in one helper (and verify G75 Pro semantics). Treat `0` as Windows, `2` as Mac, and any other nonzero value as "Custom/Unknown (value N)" in the UI rather than silently labeling it Windows; update the macro comment/logic to match the verified mapping.

### L-6. Local library save is not atomic

- **Severity:** Low
- **Location:** `/Users/ajju/Desktop/Projects/mchose-g75-control/src/services/local_library.rs:79-92` (especially `fs::write(&path, bytes)` at `90`)
- **What happens:** `LocalLibrary::save` emits JSON into memory and writes directly to `library.json`, truncating the existing file in place. A crash, power loss, or full disk during the write can leave a truncated/invalid JSON file.
- **Why wrong (evidence):** On the next launch `LocalLibrary::load` (`65-77`) returns a parse error rather than data; `Dashboard::new` handles that by substituting `LocalLibrary::default()` (empty macros/profiles) and logging a message (`ui/mod.rs:91-99`), so the user's macros and profiles appear lost. The code comment at `88-89` only concerns Windows rename behavior; no temp-file/rename pattern is used.
- **Minimal fix:** Serialize to a temporary file in the same directory, flush/`sync_all`, then rename it over `library.json` (with a Windows-compatible replace fallback as needed). Optionally keep a `.bak` of the previous file and fall back to it if parsing fails.

---

# Unverified protocol assumptions

These are protocol details not established by tests, `research/` notes, or the guarded hardware checks in this repository. Several findings above depend on them. Treat them as hypotheses to confirm before relying on the corresponding writes.

1. **Wired USB-C framing.** The wired path assumes the K99 V2-style feature-report protocol: report ID `0x06`, 520-byte reports, 519-byte payloads (`src/protocol/keyboard.rs`), 1.2 s minimum spacing between writes (`send_config_payload`), and 350 ms settle before readback. `research/assessment.md` and `README.md:46-50` confirm stable reads and the guarded steady-mode brightness write on the attached `258A:010C` device, but not key remap, RGB, lighting-table, macro, or profile writes. The research note explicitly says a temporary raw A→B slot remap read back but did not change physical output.
2. **Wired macro write command/header (`0x05`).** `send_macro_block` (`src/protocol/keyboard.rs:96-117`) uses a 7-byte header `[0x05, 0x00, 0x00, total_chunks, chunk_idx, len_le_lo, len_le_hi]` followed by 512-byte chunks, padded to 519. Nothing in `research/` documents this wired `0x05` format, and no test covers it. It is inferred from M HUB `setMacro` naming only.
3. **Performance block offsets and semantics.** Assumed: byte 1 polling rate (1/2/3 → 250/500/1000 Hz), byte 3 latency (0 speed / 2 standard; `build_snapshot` also labels 3 as "Special" but the setter rejects it), byte 9 custom-light flag, byte 10 lighting mode, byte 15 Windows-key lock, byte 24 sleep raw (`minutes × 2`, max 20 min), byte 27 `macSwitch`, plus per-effect slots 58..90 for brightness/speed/multi-color. Brightness range is ambiguous: the G75 Pro community project (`research/community-mchosebar/Sources/Core/Models.swift:47`) uses `1...9`, while the Linux K99 implementation clamps to `0..100` (`research/community-mchose-linux/src/keyboard/protocol.rs:315-319`). The app validates `<= 100` but its UI only sends/expects 1–9 (`src/ui/pages/lighting.rs:654-682`). Speed range is likewise ambiguous: app/Linux allow `0..4` (5 UI buttons), mchosebar uses `1...4`. Mac mode value is `2` in the app and mchosebar but `MAC_SWITCH_ON = 1` in the Linux source.
4. **Lighting color table offsets and write framing.** Single-color effect colors use offsets `21` (mode 1), `42` (2), `63` (3), `84` (4), `105` (5), `147` (7), `168` (8), `210` (10), `231` (11), `252` (12), `273` (13) in the 490-byte table. This matches `research/community-mchose-linux/docs/KEYBOARD.md` §5 and mchosebar's `stride = 21` layout, but the app's specific wired write header (`0x0A …`, `send_lighting_block`) and receiver `0x09` writes are not independently tested here.
5. **Per-key RGB layout and LED ordering.** The 378-byte block is treated as 3×126 channels (R/G/B planes) and the LED index is assumed equal to the key-layer slot (`0..95`). `KEYBOARD.md:171-178` documents only the three-channel 126-LED layout, not a mapping to key slots, and `research/macro-profile-support.md` only documents raw key-layer slots. The ordering/mapping is unverified (see M-1).
6. **Receiver transport/framing.** Report ID `0x13`, 19-byte frames, 14-byte chunks, add-sum checksum, commands `0x41`/`0x42`/`0x43`/`0x44`/`0x49`/`0x4a` for reads and `0x01`/`0x02`/`0x03`/`0x04`/`0x09` for writes, high-nibble layer/page metadata in reply byte 3, and per-packet ACK count/sequence are taken from the community mchosebar/Linux projects and the repo's own experiments. Only reads were behaviorally observed here; the app ignores reply high-nibble validation (M-3) and receiver write persistence/playback remains unconfirmed in `research/macro-profile-support.md`.
7. **Receiver macro table codec.** The directory of `(u16 address, u16 length)` entries at the start of the 512-byte page, `1-byte name length + UTF-8 name` body, and 4-byte event records (`pressed` flag in bit 7, event type bits 4–6, 19-bit delay split across 3 bytes, usage byte) are inferred from M HUB / UT98 references (`src/protocol/macro_table.rs:1-7`, `research/macro-profile-support.md`). The module doc itself says persistence is still being verified. The event type encoding (`type 1` for non-extended/`0` for extended per `is_extended_usage`, `type 2` mouse) has no hardware evidence for the G75 Pro.
8. **Receiver key-record assignment and macro activation.** `[0x03, ui_mode, 0x01, macro_index]` (modes 1/2/4) and the rule that setting `perf[27] = 0` makes Layer 0 and macros execute are from community implementations. The repo's latest documented reversible A→B test and macro playback test failed physically, so actual playback and live layer semantics on the G75 Pro remain unproven (`research/macro-profile-support.md`, including the note that the receiver returned `0x02` at byte 20 just beyond the declared macro body).
9. **Key-layer table shape and defaults.** 113 four-byte records (`KEY_RECORDS = 113`, 452 bytes) over three layers, with 82 physical keys mapped to raw slots 0–95, plus 58 reserved bytes and trailing `0x5A 0xA5` in the 512-byte write payload, are taken from the K99/Linux protocol and the app's observed receiver default layer. The byte order of default key codes and the Fn/Fn2 "factory default" values (zeroed by Restore Layer) are not established.
10. **Device identity and transport selection.** `258A:010C` with usage page `FF00` is explicitly documented as a shared ID that does not identify the retail model, and `41E4:2001`/`FF02` is assumed to be the G75 Pro receiver. `has_wired_device` always prefers wired when present (`keyboard.rs` dispatch throughout), with no model-specific handshake or user choice; whether an arbitrary matching device will accept these full-block writes is unverified (see M-11).
11. **Lighting modes and custom mode.** The supported mode list `0, 1–5, 7–8, 10–13, 15–17, 21` and the Custom (per-key) activation pair `block[9] = 1`, `block[10] = 21` come from community sources; mode names in `build_snapshot` and the UI are labels only and have not been checked against hardware behavior on the G75 Pro.
12. **Readback/restore timing on the receiver.** The 350 ms settle time is documented for the K99 wired protocol; the receiver's per-chunk ACK is treated as sufficient for an immediate readback (see M-5). No receiver timing measurement exists in the repo.

---

# Checked and already handled (not listed as findings)

- **Receiver macro merge/readback/rollback:** `src/services/receiver.rs:321-479` reads the existing macro table, merges by name, writes and verifies the table, key layer, and performance block, and rolls back each touched block with verification on failure. (The wired path is C-1; the layer-nibble and settle-time gaps are M-3/M-5.)
- **Wired single-block write verification:** `modify_verified_block` (`src/services/keyboard.rs:554-592`) reads the original, validates, writes only if mutated, sleeps 350 ms, verifies the full block readback, restores on mismatch with a 350 ms settle, and verifies restoration; error strings distinguish confirmed vs unconfirmed restoration.
- **Guarded wired tests:** `brightness_write_test` (`keyboard.rs:1000-1060`) checks the expected preconditions (steady mode 1, brightness 2) before writing and restores/verifies; `rgb_write_test` (`keyboard.rs:~865-990`) similarly restores RGB and performance blocks. These are CLI/test-only paths and were not run during the audit.
- **Device opening:** `open_receiver` refuses zero or multiple matching receiver interfaces (`src/device/receiver.rs:19-29`), and `open_receiver_keyboard_inputs` reports partial open failures (`47-88`). The wired `open_wired_device`, by contrast, takes the first match (M-11).
- **Receiver packet validation:** `parse_packet_any` validates packet length, count/sequence bounds, payload length low nibble, and additive checksum; `write_receiver_packets` requires an ACK with matching sequence and packet count per chunk (`src/protocol/receiver.rs:102-158`, `src/services/receiver.rs:1320-1365`). The 4 existing unit tests cover the macro read request, key-write chunk framing, payload-length low nibble, and performance/light-color packet framing.
- **Incomplete receiver reads:** `read_complete_macro_table` requires a nonzero total with every packet present and at least 512 bytes (`receiver.rs:1254-1283`); `read_key_layer_table` requires exactly 504 bytes (`1285-1307`); duplicate sequence payload changes during one read are rejected (`1439-1445`).
- **Profile length validation:** `KeyboardService::apply_profile` validates the performance signature, 490-byte lighting block, three layers of at least 452 bytes, and 378-byte RGB before dispatching to either transport (`keyboard.rs:254-263`), so the receiver's `layer_data[..KEY_DATA_LEN]` slice cannot panic on a short validated profile.
- **Bounds checks in commands/UI:** macro modes are restricted to `1 | 2 | 4` (`keyboard.rs:338`, `receiver.rs:330-332`); LED index is guarded `< 126` (`keyboard.rs:459-461`, `receiver.rs:941-943`); library selection uses `get`/`get_mut` and clamps `selected_macro` after removal (`macros.rs:203-208, 423, 589, 826`). `G75_PRO_KEYS` contains 82 unique physical keys by inspection.
- **Receiver keyboard capture hygiene:** `keyboard_report_usages` only parses standard 8-byte keyboard reports and filters non-usage bytes (`receiver.rs:31-50`), avoiding the vendor 20-byte report confusion; tests/build warnings are non-functional.
- **Local library load errors:** `LocalLibrary::load` only defaults on `NotFound`; parse/IO errors are surfaced to the user via `library_message` (`local_library.rs:65-77`, `ui/mod.rs:91-99`).
- **Wired throttle:** `send_config_payload` enforces at least 1.2 s between wired writes via a static timestamp guard (`src/protocol/keyboard.rs:119-145`), matching the community warning about consecutive-write rejection.
