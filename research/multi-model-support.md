# Multi-model registry support notes

> Status: 2026-12-19. **Only G75 Pro is live-verified in this repository.** The
> other 17 models are schema-derived and carry `verified: false`; the UI labels
> them unverified. Do not claim physical support for any non-G75 Pro model
> without guarded hardware tests.

## What the registry covers

The app now describes **18 MCHOSE keyboards** that share the BY/wired
feature-report protocol family (2.4 GHz dongle `0x13` frames and wired feature
reports `0x06` or `0x09`). Runtime code resolves `crate::model::active()` for
layouts, report IDs, block lengths, performance offsets, lighting tables and
key-layer wire payloads. The default/fallback active model is G75 Pro.

Sources:

- `assets/models.json` — vendored schema data for the 18 models (key lists,
  performance/lighting field layouts, key-layer tails). File metadata records
  its source as the official MCHOSE web bundle JS (`purify.es-CjFXZAJq.js` at
  `https://www.mchose.com.cn/assets/`); the data structure matches MchoseHub's
  reference schema.
- `assets/wireless_signatures.json` — 18 six-byte wireless model signature
  prefixes mapped to registry ids.
- `scripts/generate_models.py` — reads both JSON files plus the `G75_PRO_KEYS`
  block in `src/ui/keyboard_layout.rs`, and writes `src/model_data.rs`.
- `src/model.rs` — hand-written registry API, matching/resolution helpers,
  payload builder, performance validation, and tests.

**Never hand-edit `src/model_data.rs`.** After changing schema data or the
generator, run from the repository root:

```sh
python3 scripts/generate_models.py
```

Keep `G75_PRO_KEYS` in `src/ui/keyboard_layout.rs` intact; the generator parses
its labels and modifier flags for G75 Pro. Runtime rendering uses the active
model's generated layout, not that legacy snapshot.

## Models and per-model differences

| Model | Verified | Wired report | Custom light mode | `macSwitchOn` | Key records | Key table / space15 / wire (bytes) | Color block | Polling selector |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| G75 Pro | yes | `0x06` | 21 | 2 | 96 | 384 / 126 / 512 | 490 | yes |
| G75 V2 | no | `0x06` | 21 | 2 | 96 | 384 / 126 / 512 | 490 | yes |
| G87 | no | `0x06` | 21 | 2 | 102 | 408 / 102 / 512 | 490 | yes |
| G87 V2 | no | `0x09` | 19 | 1 | 126 | 504 / 4 / 510 | 483 | no |
| G98 | no | `0x06` | 21 | 2 | 113 | 452 / 58 / 512 | 490 | yes |
| G98 Pro | no | `0x09` | 19 | 1 | 113 | 452 / 58 / 512 | 483 | no |
| G98 V2 | no | `0x09` | 19 | 1 | 113 | 452 / 58 / 512 | 483 | no |
| GX87 | no | `0x06` | 21 | 2 | 103 | 412 / 98 / 512 | 490 | yes |
| GX87 V2 | no | `0x06` | 21 | 2 | 103 | 412 / 98 / 512 | 490 | yes |
| K87 | no | `0x06` | 21 | 1 | 102 | 408 / 94 / 504 | 490 | yes |
| K99 | no | `0x06` | 21 | 1 | 113 | 452 / 58 / 512 | 490 | yes |
| K99 V2 | no | `0x06` | 21 | 1 | 113 | 452 / 58 / 512 | 490 | yes |
| KX75 | no | `0x06` | 21 | 2 | 96 | 384 / 126 / 512 | 490 | yes |
| UT98 | no | `0x09` | 19 | 1 | 113 | 452 / 58 / 512 | 483 | no |
| X75 | no | `0x06` | 21 | 2 | 96 | 384 / 126 / 512 | 490 | yes |
| X75 V2 | no | `0x06` | 21 | 1 | 96 | 384 / 126 / 512 | 490 | yes |
| Z75 | no | `0x09` | 19 | 1 | 96 | 384 / 126 / 512 | 483 | no |
| Z75S | no | `0x09` | 19 | 1 | 96 | 384 / 126 / 512 | 483 | no |

Additional schema-derived differences:

- **Group B** (`G87_V2`, `G98_Pro`, `G98_V2`, `UT98`, `Z75`, `Z75S`) uses wired
  feature report `0x09`, 483-byte lighting color block, custom lighting mode
  `19` (instead of `21`), and performance offsets `lightType=32`, `lightMode=33`,
  `winLock=11`, `sleep=9`, `macSwitch=4` (instead of `9/10/15/24/27`). Group-B
  models have no polling-rate field (`perf_polling = None`); effect/color slots
  and supported effect modes come from their schema (for example mode 14 is Sine
  and mode 13 is not color-capable, opposite to G75 Pro).
- **`macSwitchOn`** varies: 2 for G87, G87 V2, G98, G75 Pro, G75 V2, GX87,
  GX87 V2, KX75, X75; 1 for the remaining entries. On G75 Pro, live tests
  showed Layer 0 remaps/macros execute only while `macSwitch = 0`
  (Windows/Custom mode); the services force that write where applicable.
- **Z75-family low latency**: only `Z75` has `supports_latency_one = true`
  (the service writes latency 0/1/3 and `perf_mode = [0, 3, 10]`); `Z75S` has
  `perf_mode` offset metadata but does not enable mode 1. The Performance page
  currently renders only Speed/Standard buttons (`0`/`2`) for every model.
- **Layouts**: each model's generated layout has 6 rows and its own physical
  key labels/modifier flags; G75 Pro's labels come from the parsed
  `G75_PRO_KEYS` block. Slot counts are 96–126 key records vs 126 RGB LEDs; the
  key↔LED mapping remains unverified (M-1).
- **Wireless signatures** resolve each model during the receiver wake path via
  read command `0x05` (6-byte prefix). Example: G75 Pro is
  `030000000115` → first reply bytes `03 00 00 00 01 15`.

## Detection and resolution

- Default active model is G75 Pro (`model::active()` before detection).
- **Wireless**: when the receiver wakes (battery read succeeds),
  `resolve_wireless_model()` reads command `0x05` and calls
  `model::apply_wireless_signature()`. A missing/short reply leaves the active
  model unchanged; an unrecognized signature falls back to G75 Pro with
  `detected = false`. `--probe-receiver-link` and `--probe-receiver-signature`
  report the resolved model and whether it is hardware-verified or
  schema-derived. Operations issued before the first successful wake/signature
  read use the G75 Pro fallback profile.
- **Wired**: `open_wired_device()` applies `model::apply_product_string()` from
  the HID product string when it contains a registered model id/token (for
  example `MCHOSE K99 V2` → `K99_V2`). The G75 Pro's generic wired product
  string (`Gaming Keyboard`) and any unmatched string fall back to G75 Pro with
  `detected = false`. Wired detection is therefore best-effort.
- `model::active_is_detected()` is true only for a live signature/product-string
  match, not for fallback; discovery shows the model name for a detected
  receiver/open state, otherwise a generic label. The UI shows an unverified
  notice when `!model::active().verified`.

## Verification boundary and remaining work

Confirmed live (G75 Pro only):

- Wired: seven-block read probe (battery, performance, lighting colors, key
  layers, RGB), steady-mode brightness write/readback/restore, single-LED RGB
  write/readback/restore.
- 2.4 GHz dongle: model signature read, link/state/keymap/macro reads,
  reversible macro/key/performance writes, physical Layer 0 remap (A→B with
  `macSwitch = 0`), physical macro playback (probe macro typing `b`), lighting
  and per-key RGB visible writes — all with restoration/readback verified.
- Historical (2026-12-18, before Bluetooth mode was disabled): the same
  signature, reads, visible lighting/RGB writes, physical Layer 0 remap and
  macro playback passed over Bluetooth LE. **Bluetooth configuration/sync is
  now disabled at the device-open gate** (`BLUETOOTH_DISABLED_MESSAGE`) because
  BLE replies drop most packets and retry flooding lagged typing.

Not verified / gaps:

1. **All 17 non-G75 Pro models**: no physical testing of wired or wireless
   detection or any write path. Their registrations, layouts, offsets, lengths
   and signatures are schema-derived. Test one model at a time before claiming
   support.
2. **Wired key remap and macro behavior on G75 Pro**: not physically verified
   end to end. Wired `write_macros_and_assign` is fail-closed: it requires the
   `0x82` getMacro read to obtain a restorable baseline, merges existing macros,
   verifies readback through the same read, and rolls back/verifies
   macro/key/performance blocks on failure. If `0x82` is unanswered it refuses
   to overwrite the macro table (C-1 fail-closed, still physically unverified).
3. **Model detection ambiguity**: a non-G75 model with a generic wired product
   string is treated as G75 Pro (`detected = false`); wireless resolution
   requires a successful `0x05` read while awake.
4. **Per-key RGB key↔LED index mapping** (M-1) is unverified; the UI writes the
   126-LED table directly.
5. Onboard profiles, profile switch key, whole-device factory reset and
   firmware info/update have no verified command path (Profiles page is
   local-only). Bluetooth remains disabled.

### Suggested live verification sequence (per model)

1. Confirm model resolution independently: wired product string or wireless
   command `0x05` signature; check `active_is_detected()` / probe output and
   that the UI displays the model name and available/unverified state.
2. Run read-only snapshot/read probes on all blocks and compare lengths/offsets
   against the generated model spec (report ID `0x06`/`0x09`, lighting
   `490`/`483`, performance trailer `5a a5` at `126..128`, key table length).
3. Run guarded reversible tests one field/block at a time (brightness, lighting
   effect/color, one LED RGB, one key remap with `macSwitch = 0`, macro
   upload/playback) with original capture, readback verification and restore
   verification. Record results and promote `verified` only with live evidence.

## Related documents

- `AGENTS.md` — full development handbook, protocol tables, safety invariants.
- `research/macro-profile-support.md` — G75 Pro experiment chronology.
- `FEATURE_PARITY.md` — historical G75 Pro parity audit with 2026-12-19 preface.
- `README.md` — user-facing status and support boundary.
