# G75 Pro macro and profile protocol status

> **Update 2026-12-18:** The earlier wireless remap/macro failure conclusions below are
> superseded. Guarded reversible tests confirmed that Layer 0 remaps and macro playback
> execute physically over both the 2.4 GHz dongle and Bluetooth LE once performance byte
> `perf[27]` (`macSwitch`) is set to `0` (Windows/Custom mode); captured devices had been
> in Mac mode (`2`). See the final section for the verified results and logs.
>
> **Update 2026-12-29:** The `macSwitch = 0` requirement is scoped to Layer 0 (Default
> Layer) assignments. Fn/Fn2 key/macro assignments now skip the performance write (the
> receiver still does one perf warm-up read), so they preserve Mac mode, matching the
> existing wired behavior. Lighting, brightness, speed and multicolor changes already
> preserved `macSwitch`; unit tests now lock that in for G75 Pro and group-B G87 V2.
> Fn/Fn2 Mac-mode independence is inferred from the Layer 0 gate and existing wired
> behavior; it was not live-tested on hardware. Wired reads/readbacks now poll rather
> than sleep fixed intervals (probe ~0.45 s, guarded RGB test ~3.69 s on 2026-12-29);
> dongle timing changes were live-tested on the physical G75 Pro 2.4 GHz dongle
> (2026-12-29): state read ~1.0 s, link ~0.10 s, macro ~0.25 s, keymap ~1.30 s;
> `--test-receiver-parity-ops` passed with all blocks restored/readback verified. Dongle
> reads clear the input inbox before each request, fail fast on a silent first reply
> (1 s), and key-layer snapshots are truncated to `key_table_len` (the 504-byte wire
> reply previously broke wireless saved-profile validation). GPUI was updated to 0.3.0
> on Rust 1.101.0.

## Wired USB-C

The attached keyboard identifies as `258A:010C`, `BY Tech / Gaming Keyboard`.
That USB ID does not identify the retail model by itself. The selected vendor
HID collection answers the K99-style `0x06` feature-report reads already used by
the app.

The official web bundle's separate Qhw channel uses output report `0x4D` for
macro and profile commands. Its generic command set includes macro-list read
`2318`, macro header/body read `2316`, macro write `2315`, profile-name read
`2309`, profile switch `2310`, and profile-config read/write `517`/`779`. The
bundle registers G75 V2 as `3837:2021`; it has no G75 Pro identity or
`258A:010C` entry. On this Mac, the selected keyboard descriptor advertises
feature report IDs `0x05` and `0x06`, no output report `0x4D`, and the `0x4D`
output-report probes fail in `IOHIDDeviceSetReport`. These commands therefore
do not establish a usable wired G75 Pro protocol.

## 2.4 GHz receiver

The community G75 Pro macOS project documents receiver VID:PID `41E4:2001`,
usage page `FF02`, report ID `0x13`, 19-byte frames, and 14-byte response
chunks. It names macro read command `0x43` and write command `0x03`, but does
not define the macro payload or implement profile commands. The receiver
returns a 512-byte macro table and three 113-slot key-layer tables. The app's
current macro-table decoder/encoder was inferred from public MCHOSE-compatible
protocols, then exercised against this receiver.

The receiver key assignment format implemented by the MCHOSE-HUB Linux
project is `[0x03, mode, 0x01, macro_index]`; its mode values are `1` (once),
`2` (repeat until another key), and `4` (repeat while held). The official
web bundle's `0x21` macro key type belongs to its separate wired key format
and must not be applied to receiver records. The app centralizes receiver
assignment encoding in `protocol/receiver.rs` and uses the observed physical
raw slot for the trigger key. The community implementation targets K99 V2,
so execution on this G75 Pro still needs confirmation.

Previous reversible checks verified macro-table and key-layer readback, then
restored original tables byte-for-byte. A temporary write changed raw slot 9
from HID A to HID B; the receiver read back the new record, but the user still
saw A when pressing the physical A key. The key map below now identifies the
actual raw slot for each observed physical key. The receiver returned `0x02`
at byte 20, just beyond the declared macro body. Verification now compares the
declared directory/body prefix while the complete original table remains
backed up and restored. In the latest reversible test, assigning macro index
0 read back as `[03, 01, 01, 04]`; the last byte matches the first macro body's
table offset. The temporary macro and key layer passed readback, but input
capture after the physical A trigger saw HID usage `0x04` and no B usage
`0x05`. The user confirmed that physical A typed A, not B, making this a
confirmed playback failure on this G75 Pro. Both original tables were
restored and verified. Storage and assignment readback work, but physical
playback does not.

Two follow-up key-layer framing experiments based on the K99 V2 reference
were rejected by the G75 receiver's readback (the A-slot macro record remained
`[03, 01, 01, 00]`); each restored and verified the original tables. The
G75-specific key-layer framing was reverted. The macro test now performs
read-only battery and performance queries before its macro-table backup to
wake the receiver channel, but no working playback protocol has been
identified.

A follow-up A→B remap used the trailing-zero `YY` framing described by the
OpenMHub wireless key writer. The raw assignment still read back, the user
still observed A from the physical A key, and the original layer restored
byte-for-byte. This narrows the unresolved issue to G75 Pro-specific live
key-map semantics or raw-slot ordering; the K99/UT98-derived label order is
not a validated G75 Pro map.

All 26 alphabetic key usages plus Space are now observed. The default receiver
table stores A through Z, in order, at raw slots 9, 34, 22, 21, 20, 27, 33,
39, 50, 45, 51, 57, 46, 40, 56, 62, 8, 26, 15, 32, 44, 28, 14, 16, 38, and
10; Space is at slot 35. These slots are labeled in the app. This does not
resolve whether writing a macro assignment to those slots takes effect on the
G75 Pro.

The number row was also observed in sequence: `1` through `0` map to raw slots
7, 13, 19, 25, 31, 37, 43, 49, 55, and 61; `-` and `=` map to slots 67 and
73.

Punctuation and Delete were observed at slots 68 (`[`), 74 (`]`), 80 (`\\`),
63 (`;`), 69 (`'`), 1 (grave accent), 52 (`,`), 58 (`.`), 64 (`/`), and 90
(Delete). Escape, Tab, Caps Lock, and Backspace were not captured in that run.
Those four usages were captured separately and map to slots 0 (Escape), 2
(Tab), 3 (Caps Lock), and 79 (Backspace).

In Mac system mode, Fn+F1 through Fn+F12 reported standard HID usages `0x3A`
through `0x45`; the default receiver table stores them at slots 6, 12, 18,
24, 30, 36, 42, 48, 54, 60, 66, and 72. Direct F-row presses are multimedia
functions in Mac mode, so those cannot be captured through the standard
keyboard usage collection without holding Fn.

Navigation captures mapped Insert, Home, Page Up, Page Down, End, Left, Down,
Up, and Right to raw slots 78, 91, 92, 93, 94, 83, 89, 88, and 95.

Modifier reports mapped Left Ctrl (`0xE0`), Left Shift (`0xE1`), Left Alt
(`0xE2`), Left GUI (`0xE3`), Right Shift (`0xE5`), and Right Ctrl (`0xE4`) to
raw slots 5, 4, 17, 11, 82, and 59, respectively. On this G75 Pro in Mac mode,
the user identified the corresponding physical positions as Left Ctrl, Left
Shift, Left Option, Left Win/Command, Right Shift, and Right Ctrl.

Fn+U, Fn+I, and Fn+0 emitted Print Screen (`0x46`), Scroll Lock (`0x47`), and
Pause (`0x48`). These appear to be firmware Fn shortcuts: those usages have no
matching standalone entry in the default raw key table.
This does not resolve whether writing a macro assignment to those slots takes
effect on the G75 Pro.

The 2.4 GHz receiver must be awake before vendor-channel requests; asleep
requests time out. The current app asks users to wake the keyboard with a key
press. Do not use the wired G75 Pro macro commands on the receiver or infer
profile support from generic protocol sources. The Linux key ordering belongs
to the K99 V2 layout and is not verified for G75 Pro.

## Linux project comparison

[`ddmt0000/MCHOSE-HUB`](https://github.com/ddmt0000/MCHOSE-HUB) documents a
Rust implementation for K99 V2, wired and Compx 2.4 GHz receiver. Its macro
codec helps compare event-table conventions, but its README explicitly limits
model support and does not establish G75 Pro compatibility.

[`brayanspagnol/OpenMHub`](https://github.com/brayanspagnol/OpenMHub) documents
UT98/G98 V2 support. Its Sinowealth driver contains a G75 Pro-style identity
value but its supported-model list excludes G75 Pro. Its macro read/write and
assignment commands are useful protocol clues only; they are not proof that
the G75 Pro uses the same payload or that playback works here.

## Profiles

No G75 Pro onboard profile command or receiver trace has been identified. The
app's profiles are computer-local settings snapshots, not device profile
slots. Keep onboard profile switching disabled until a model-specific command
path and readback are established.

## Resolution (verified 2026-12-18)

The key was `macSwitch` (`perf[27]`): the G75 Pro firmware ignores Layer 0 custom
bindings and macros while `macSwitch` is non-zero. Devices in previous experiments were
in Mac mode (`macSwitch = 2`). Forcing `perf[27] = 0` (Windows/Custom mode) and verifying
the write makes both remaps and macro playback execute physically.

Guard-dependent reversible tests passed on both wireless transports:

- **2.4 GHz dongle (`MCHOSE_TRANSPORT=receiver`):**
  - `--test-receiver-key-slot` (updated to force and verify `macSwitch 2 → 0`, settle
    writes, and check a fresh receiver handle) temporarily remapped raw slot 9 from A to
    B. HID capture recorded usage `0x05` (B), user confirmed typing `b`, Stage 2
    power-cycle check was skipped because the remap applied immediately, and the original
    key layer + performance block (including `macSwitch`) were restored and verified.
    Log: `/tmp/dongle-slot-test.txt`.
  - `--test-receiver-macro-playback` uploaded `MBProbe` (single B key), assigned it to
    physical A with verified `macSwitch = 0`, and the user confirmed physical A typed `b`
    in a fresh text field. Original macro/key/perf tables restored and verified. Log:
    `/tmp/dongle-macro-playback.txt` (capture handle saw 0 reports because the keyboard
    slept before the press; user-visible output was `b` and the earlier Bluetooth run
    captured `0x05`).
- **Bluetooth LE (`MCHOSE_TRANSPORT=bluetooth`):**
  - `--test-receiver-key-slot` produced the same verified physical A→B remap; HID capture
    recorded standard 9-byte report `[01, 00, 00, 05, 00, 00, 00, 00, 00]` (B usage
    `0x05`), user confirmed `b`, and original blocks were restored/verified. Log:
    `/tmp/bt-slot-test3.txt`.
  - `--test-receiver-macro-playback` assigned `MBProbe` to physical A with verified
    `macSwitch = 0`; user confirmed physical A typed `b` in a fresh text field. An
    earlier run captured 4 non-empty reports with HID usages `[05]`. Original tables
    restored/verified. Logs: `/tmp/bt-macro-playback.txt`,
    `/tmp/bt-macro-playback3.txt`.

Additional Bluetooth hardware checks: read-only state/keymap/macro/signature reads
passed; visible lighting effect test (`--test-receiver-light-visible`, effect `21 → 3`
for ~10 s, restored/verified) and per-key RGB test (`--test-receiver-rgb-visible`, all
126 LEDs green for ~10 s, restored/verified) both passed with user visual confirmation.

Bluetooth LE keyboard input framing differs from the dongle: BLE reports standard
keyboard reports as **9 bytes** with report ID `0x01` first (`[01, modifier, 0,
key1..key6]`); the dongle delivers bare **8-byte** reports (`[modifier, 0,
key1..key6]`). Both can emit 20-byte vendor report `0x13` frames on the keyboard input
collection; decode helpers ignore non-standard shapes.

Known caveat: both Bluetooth and (occasionally) wireless keyboards sleep quickly. The
first key pressed after sleep wakes the keyboard and types/plays normally, but an
already-open hidapi input handle may not receive that first report. Wake with Space,
wait 1–2 s, then press the test key for clean HID capture.

Not verified: wired key remap and wired macro behavior (wired macro upload fails closed
when `0x82` cannot read the existing table and remains physically unverified); remaining Bluetooth UI operations
(effect color, single LED, profile apply, Mac layout preset/restore) share the verified
wireless engine but were not individually hardware-tested; per-key RGB key↔LED mapping
remains unverified (M-1).

Sources: `research/web-driver/cizhou-main.js`,
`research/community-mchosebar/Sources/Core/Protocol.swift`,
`research/community-mchosebar/Sources/Core/HIDTransport.swift`,
[`ddmt0000/MCHOSE-HUB`](https://github.com/ddmt0000/MCHOSE-HUB),
[`OpenMHub Sinowealth driver`](https://github.com/brayanspagnol/OpenMHub/blob/main/app/renderer/drivers/sinowealth.js),
and its [README](https://github.com/brayanspagnol/OpenMHub). The K99 V2 macro
payload encoder remains an inference for G75 Pro.
