# MCHOSE G75 Pro protocol assessment

Checked 2026-12-15. This assessment separates direct observations from model inference.

## Observed on the Mac

- The USB HID scan reports `BY Tech | Gaming Keyboard | VID:PID 258A:010C`.
- HIDAPI returns seven distinct usage entries for this USB device; the visible usage pairs include keyboard, consumer control, and vendor usage `FF00:0001`.
- The identifier is shared by unrelated keyboards. It identifies a hardware family, not a unique retail model.
- The browser WebHID picker did not grant a device in the preview session. After Input Monitoring was refreshed for the current app signature, the bundled HIDAPI probe opened the vendor collection and read stable replies to the documented battery (`0x87`) and performance (`0x84`) queries.
- Seven documented reads returned stable, matching-length replies: battery (2 bytes), performance (128), lighting color table (490), Default/Fn/Fn2 key layers (452 each), and per-key RGB (378). The request headers were echoed, and the performance block ended in the expected `5A A5` marker.
- The Default key layer begins `00 00 00 29`, consistent with the documented four-byte key encoding and Escape usage `0x29`. The battery query returned `[00, 10]`; on a wired keyboard this does not establish a usable battery percentage. Under the community K99 V2 layout, performance fields tentatively decode as 1000 Hz, standard latency, lighting group 0, and mode 1. These replies strongly support the same wired read protocol, but do not independently establish the retail model or validate writes.
- An explicitly approved brightness test read the full performance and lighting blocks, changed the steady-mode brightness byte from 2 to 3, verified the full 128-byte performance readback, restored the original performance block, and verified exact restoration. The test passed again after the modular app refactor and stable code signing. This confirms the tested performance-block write path on the connected keyboard.

## Official MCHOSE material

- The MCHOSE support page categorizes the G75 under “G75 Series” and lists M HUB functions such as key remapping, lighting, macros, polling rate, and onboard profiles. It also says the Windows desktop client is Windows 10+ and the web version runs on macOS/Windows browsers. Its note says some lighting sync features are missing on web.
- The current web driver `keyboardConfig.json` snapshot explicitly lists `G75 V2`, but not `G75 Pro`. See [`web-model-inventory.json`](web-model-inventory.json).
- The provided installer was a 161 MB Windows PE/NSIS installer containing an Electron app. The main process is shipped partly as `.jsc` V8 bytecode; visible preload code exposes USB/keyboard IPC APIs, but does not reveal the actual command protocol. The installer was inspected and extracted without executing it.

## Third-party material

- [mchosebar](https://github.com/kuz-1/mchosebar) is a GPL-3.0 macOS project whose README reports a G75 Pro test over the 2.4 GHz receiver. It targets receiver `41E4:2001` on report `0x13`; it does not establish the wired protocol. Its source is not copied into the app.
- [mchose-linux](https://github.com/aipno/mchose-linux) documents a wired K99 V2 protocol for `258A:010C`, vendor usage `FF00:0001`, and a 519-byte feature report. Its read/write implementation was validated on K99 V2 hardware, not the G75 Pro. The app's bundled probe has now read stable battery and performance replies from the attached keyboard; matching framing confirms that at least these K99-style reads work on this device. This does not prove the retail model identity or validate any setting writes.
- A third-party model page associates the G75 Pro with wired ID `258A:010C` and receiver ID `3554:FA09`, but the USB ID is shared and that page is not an authoritative MCHOSE source. Treat this as a likely match, not a confirmation.

## Conclusion

The attached keyboard's descriptor does not identify the retail model, though the user identifies it as a G75 Pro. The current official web catalog does not list G75 Pro by name. The attached device answers stable battery, performance, lighting-color, three key-layer, and per-key RGB reads using K99-style wired report framing. A temporary steady-mode brightness change was verified and the original full performance block was restored and verified. Receiver macro data and raw key-layer assignment bytes also round-trip, but temporary raw slot 9 remapping did not alter physical A; macro execution and physical key ordering remain unverified. Exact model identity and some field semantics remain partly inferred; wired key remapping and onboard profiles have not been behaviorally verified.

## App scope

The project is a cross-platform GPUI/HIDAPI prototype, not yet an all-feature replacement for M HUB. It needs per-device protocol plugins and a tested model registry to support more MCHOSE keyboards safely. GPUI/HIDAPI source is configured for macOS, Windows, and Linux. Only the macOS target has been compiled here.

## Evidence files

- `installer-artifact-evidence.json`, `installer-extract-evidence.json`: installer identity and extraction evidence.
- Full REA JSON reports remain in the local `research/` directory and are excluded from Git because they total hundreds of megabytes; the findings are summarized in this document.
- `web-driver/keyboardConfig-decoded.json`, `web-model-inventory.json`: current web catalog snapshot.
- `community-mchosebar/` and `community-mchose-linux/`: local copies of third-party research sources; excluded from Git.
