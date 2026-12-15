# MCHOSE G75 Pro protocol assessment

Checked 2026-12-15. This assessment separates direct observations from model inference.

## Observed on the Mac

- The USB HID scan reports `BY Tech | Gaming Keyboard | VID:PID 258A:010C`.
- HIDAPI returns seven distinct usage entries for this USB device; the visible usage pairs include keyboard, consumer control, and vendor usage `FF00:0001`.
- The identifier is shared by unrelated keyboards. It identifies a hardware family, not a unique retail model.
- The browser WebHID picker did not grant a device in the preview session. A local HIDAPI open of the vendor collection failed with macOS `not permitted`; no feature report was transmitted.

## Official MCHOSE material

- The MCHOSE support page categorizes the G75 under “G75 Series” and lists M HUB functions such as key remapping, lighting, macros, polling rate, and onboard profiles. It also says the Windows desktop client is Windows 10+ and the web version runs on macOS/Windows browsers. Its note says some lighting sync features are missing on web.
- The current web driver `keyboardConfig.json` snapshot explicitly lists `G75 V2`, but not `G75 Pro`. See [`web-model-inventory.json`](web-model-inventory.json).
- The provided installer was a 161 MB Windows PE/NSIS installer containing an Electron app. The main process is shipped partly as `.jsc` V8 bytecode; visible preload code exposes USB/keyboard IPC APIs, but does not reveal the actual command protocol. The installer was inspected and extracted without executing it.

## Third-party material

- [mchosebar](https://github.com/kuz-1/mchosebar) is a GPL-3.0 macOS project whose README reports a G75 Pro test over the 2.4 GHz receiver. It targets receiver `41E4:2001` on report `0x13`; it does not establish the wired protocol. Its source is not copied into the app.
- [mchose-linux](https://github.com/aipno/mchose-linux) documents a wired K99 V2 protocol for `258A:010C`, vendor usage `FF00:0001`, and a 519-byte feature report. Its read/write implementation was validated on K99 V2 hardware, not the G75 Pro. The app includes an optional read-only probe for its battery and performance queries; macOS denied the HID open before any query could be sent.
- A third-party model page associates the G75 Pro with wired ID `258A:010C` and receiver ID `3554:FA09`, but the USB ID is shared and that page is not an authoritative MCHOSE source. Treat this as a likely match, not a confirmation.

## Conclusion

This is likely the G75 Pro keyboard, but its model identity is not confirmed from the descriptor. The official current web catalog does not list G75 Pro by name. A community wired protocol exists for K99 V2 at the same USB ID, but the app could not open the vendor collection because macOS denied access, and that implementation is not validated for G75 Pro. The app therefore discovers and displays the device, while all control modules remain read-only placeholders.

## App scope

The project is a cross-platform GPUI/HIDAPI scaffold, not yet an all-feature replacement for M HUB. It needs per-device protocol plugins and a tested model registry to support more MCHOSE keyboards safely. GPUI/HIDAPI source is configured for macOS, Windows, and Linux. Only the macOS target has been compiled here.

## Evidence files

- `installer-artifact-evidence.json`, `installer-extract-evidence.json`: installer identity and extraction evidence.
- Full REA JSON reports remain in the local `research/` directory and are excluded from Git because they total hundreds of megabytes; the findings are summarized in this document.
- `web-driver/keyboardConfig-decoded.json`, `web-model-inventory.json`: current web catalog snapshot.
- `community-mchosebar/` and `community-mchose-linux/`: local copies of third-party research sources; excluded from Git.
