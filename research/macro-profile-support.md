# G75 Pro macro and profile protocol status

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

The community G75 Pro macOS project documents a separate receiver protocol:
VID:PID `41E4:2001`, usage page `FF02`, report ID `0x13`, 19-byte frames, and
14-byte response chunks. It names macro read command `0x43` and macro write
command `0x03`, but does not define the macro payload or implement profile
commands. The receiver now answers command `0x43` with 37 packets / 512 zero
bytes, and the documented frame checksum validates. A guarded experiment wrote
an unassigned two-event test macro using the K99 V2 macro-table encoding. The
receiver acknowledged both write frames, but the subsequent macro read did not
contain the test entry. The original all-zero table was written back and its
readback matched byte-for-byte. This confirms the packet transport and restore
path, but **does not confirm G75 Pro macro storage, payload layout, key
assignment, or execution**. Device uploads remain disabled; local drafts are
still available. The experimental command is
`--test-receiver-macro-roundtrip`; it refuses non-empty or incomplete backups.

## Support boundary

The official MCHOSE manual lists G75 / G75 Pro but does not specify onboard
profile commands. The generic M HUB guide lists macros and onboard profiles as
platform features, which does not establish that each feature is supported by
this G75 Pro model or connection mode. No G75 Pro profile command or receiver
trace has been found. Keep onboard profile switching disabled until a model-
specific command path and readback are established. Existing profiles are
computer-local settings snapshots, not device profile slots.

Sources: `research/web-driver/cizhou-main.js`,
`research/community-mchosebar/Sources/Core/Protocol.swift`,
`research/community-mchosebar/Sources/Core/HIDTransport.swift`, and the
K99 V2-only public protocol notes at
https://github.com/ddmt0000/MCHOSE-HUB/blob/main/docs/protocol.md. The K99
macro payload encoder is an unverified inference for G75 Pro.
