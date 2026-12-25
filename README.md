<div align="center">

<img src="assets/logo.png" width="96" alt="MCHOSE Control logo">

# MCHOSE Control

**A native, lightweight desktop configurator for MCHOSE keyboards — built in Rust with GPUI.**

Configure lighting, per-key RGB, key layers, macros, polling rate, sleep timeout, and local profiles over **USB-C wired** and the **2.4 GHz wireless receiver** — no Electron, no browser driver, no telemetry.

**Looking for an open-source MCHOSE HUB alternative?** MCHOSE Control is a free, native **MCHOSE HUB replacement** for supported MCHOSE keyboards on macOS, Linux, and Windows.

![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)
![Built with Rust](https://img.shields.io/badge/rust-edition%202024-orange.svg)
![UI: GPUI](https://img.shields.io/badge/ui-GPUI-1f6feb.svg)
![Platform: macOS | Linux | Windows](https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey.svg)

</div>

---

## Screenshots

![MCHOSE Control Device overview](assets/screenshots/overview.png)

| Key Mapping | Lighting |
| :---: | :---: |
| ![Key Mapping](assets/screenshots/keys.png) | ![Lighting](assets/screenshots/lighting.png) |

| Macros | Performance |
| :---: | :---: |
| ![Macros](assets/screenshots/macros.png) | ![Performance](assets/screenshots/performance.png) |

<details>
<summary>More screenshots — Profiles</summary>

![Profiles](assets/screenshots/profiles.png)

</details>

---

## Features

- **Device overview** — live connection state, battery percentage and charging status, active lighting/polling/mode summary, and automatic device rescanning.
- **Key mapping** — interactive physical layout across **Default**, **Fn**, and **Fn2** layers with categories for basic keys, shortcuts, media/system, mouse actions, macros, and special keys, plus a quick **Mac Cmd / Option** layout preset and layer restore/clear controls.
- **Lighting & per-key RGB** — 16 built-in effects, brightness (`1–9` levels on G75 Pro; `0–100%` presets on schema-derived models), speed, single/multi-color mode, color swatches, and a 126-LED per-key RGB editor.
- **Macros** — local macro library and sequence editor with key taps and waits, plus upload and trigger-key assignment over the 2.4 GHz receiver (512-byte table).
- **Performance & power** — polling rate (where supported by the model), latency mode, Windows key lock, Mac/Windows operating mode (`macSwitch`), and wireless sleep timeout (`Never` through `30 min`).
- **Local profiles** — save, duplicate, delete, and apply full keyboard snapshots stored locally on your computer (`MCHOSE Control/library.json`).
- **Safety-first writes** — device transactions serialize access, read back changes for verification, and roll back to captured originals on failure.

---

## Supported Hardware & Status

### Transports

| Transport | USB / BLE ID | Status | Notes |
| --- | --- | --- | --- |
| **USB-C wired** | `258A:010C` (`FF00`) | Supported | Shared USB ID; model resolved from product string when present (falls back to G75 Pro otherwise). Wired macro/remap playback has not yet been live-verified. |
| **2.4 GHz wireless** | `41E4:2001` (`FF02:0002`) | Supported | Model resolved from the wireless `0x05` signature read once awake. Live-verified on G75 Pro (reads, lighting, per-key RGB, Layer 0 remap, macros). |
| **Bluetooth LE** | `3554:FA07` (`FF02:0002`) | Disabled | Temporarily disabled because BLE vendor read replies drop most packets, making syncs unreliable and lagging typing. Devices remain detected with a notice. |

### Registered Models

The registry covers **18 MCHOSE keyboards** sharing the BY/wired feature-report (`0x06` / `0x09`) protocol family:

| Status | Models |
| --- | --- |
| **Live-verified** | **G75 Pro** |
| **Schema-derived (unverified)** | G75 V2, G87, G87 V2, G98, G98 Pro, G98 V2, GX87, GX87 V2, K87, K99, K99 V2, KX75, UT98, X75, X75 V2, Z75, Z75S |

> **Verification boundary:** Only the **G75 Pro** has been tested on physical hardware in this repository. The other 17 entries are generated from reference schema data (`assets/models.json` and `assets/wireless_signatures.json`) and are clearly labeled as unverified in the UI. Hardware-test reports and PRs are welcome! See [`research/multi-model-support.md`](research/multi-model-support.md) for details.

> **Out of scope:** Firmware updates, onboard device profile switching, and multi-device lighting sync.

> **Note on Layer 0 remaps & macros:** G75 Pro firmware ignores Layer 0 custom bindings and macros while in Mac mode (`macSwitch != 0`). Applying a Layer 0 remap, macro assignment, or the Mac Cmd/Option preset automatically switches to Windows / Custom mode (`macSwitch = 0`) and verifies it, restoring the original key layer if the mode switch fails.

---

## Installation & Building from Source

MCHOSE Control uses [GPUI](https://gpui.rs) for native rendering and [hidapi](https://github.com/ruabmbua/hidapi-rs) for HID communication across macOS (`macos-shared-device`), Linux (`linux-static-hidraw`), and Windows (`windows-native`). Config storage, temp diagnostic paths, window shortcuts, and logo lookup are all platform-aware.

> **Platform verification:** macOS is built and tested locally on physical G75 Pro hardware. Windows ARM64 is validated in a Windows 11 ARM64 VM with a passed-through physical G75 Pro 2.4 GHz dongle (installer/portable CLI discovery, receiver battery/performance reads, GUI sync); Linux and physical x86_64 Windows runtime remain unverified here. CI builds macOS, Linux, and both Windows targets; only G75 Pro hardware is live-verified.

### Quick install

**macOS (Apple Silicon):** download [`mchose-control-macos-arm64.dmg`](https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/releases/latest/download/mchose-control-macos-arm64.dmg), open it, and drag **MCHOSE Control** into Applications. The app is signed but not notarized; if Gatekeeper blocks the first launch, use **System Settings → Privacy & Security → Open Anyway** (or right-click → Open on older macOS versions).

**Windows (x86_64):** download [`mchose-control-windows-x86_64-setup.exe`](https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/releases/latest/download/mchose-control-windows-x86_64-setup.exe) and run it. The installer creates Start Menu and optional desktop shortcuts and registers an uninstaller in **Settings → Apps**. A portable zip is also available on the [Releases](https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/releases) page.

**Windows (ARM64):** on Snapdragon / Windows on ARM devices, download [`mchose-control-windows-arm64-setup.exe`](https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/releases/latest/download/mchose-control-windows-arm64-setup.exe), or use the portable `mchose-control-windows-arm64.zip` from the [Releases](https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/releases) page.

> **Windows SmartScreen / Defender notice:** Release installers are Authenticode-signed when the repository's `WINDOWS_PFX_CERTIFICATE` and `WINDOWS_PFX_PASSWORD` secrets are configured; the certificate is not committed to this repository. Unsigned or newly published installers may trigger Microsoft Edge's "isn't commonly downloaded" warning or the blue "Windows protected your PC" SmartScreen dialog. Only bypass these prompts if you downloaded from this repository's official Releases page (you can inspect the source or build locally); click **More info → Run anyway** if you trust the download. A trusted code-signing certificate (EV for immediate SmartScreen reputation) is required to remove the warning entirely for all users. The Windows binaries statically link the MSVC runtime, so they do not require a separate Visual C++ Redistributable install, and launching the GUI app does not open a terminal window.

**Linux desktop:**

```sh
curl -fsSL https://raw.githubusercontent.com/MD-KAMRAAN-AJMAL/Mchose-Control/main/install.sh | sh
```

The Linux installer downloads the latest release for your architecture (x86_64 or aarch64), installs it to `~/.local/bin`, adds **MCHOSE Control** to your desktop app menu with its icon, and installs the udev rules so the keyboard works without root (it may prompt for your `sudo` password). Replug your keyboard or receiver after installation, then launch **MCHOSE Control** from your app menu or run `mchose-control`.

Useful options:

```sh
# Install a specific release
curl -fsSL https://raw.githubusercontent.com/MD-KAMRAAN-AJMAL/Mchose-Control/main/install.sh | sh -s -- --version v1.0.0

# Install system-wide under /usr/local
curl -fsSL https://raw.githubusercontent.com/MD-KAMRAAN-AJMAL/Mchose-Control/main/install.sh | sh -s -- --system

# Skip udev rules / uninstall
curl -fsSL https://raw.githubusercontent.com/MD-KAMRAAN-AJMAL/Mchose-Control/main/install.sh | sh -s -- --no-udev
curl -fsSL https://raw.githubusercontent.com/MD-KAMRAAN-AJMAL/Mchose-Control/main/install.sh | sh -s -- --uninstall
```

The installer source is [`install.sh`](install.sh).

### Package managers

macOS (Homebrew):

```sh
brew tap MD-KAMRAAN-AJMAL/tap
brew install --cask mchose-control
```

Windows (Scoop):

```powershell
scoop bucket add mchose-control https://github.com/MD-KAMRAAN-AJMAL/scoop-mchose-control
scoop install mchose-control
```

Arch Linux (build the package locally; requires `base-devel`):

```sh
git clone https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control.git
cd Mchose-Control/packaging/aur
makepkg -si
```

An AUR package (`mchose-control-bin`, for `yay -S mchose-control-bin` / `paru -S mchose-control-bin`) will be published once AUR account registration reopens.

### Prerequisites

- [Rust](https://rustup.rs/) (edition 2024 toolchain)

### macOS

Requires Xcode command line tools (with Metal support).

```sh
cargo run --release
```

To build and sign the standalone `.app` bundle at `dist/MCHOSE Control.app`:

```sh
./scripts/bundle-macos.sh
```

To also build the drag-to-Applications disk image at `dist/MCHOSE Control.dmg`:

```sh
./packaging/macos/create-dmg.sh
```

Grant **Input Monitoring** permission when prompted:
**System Settings → Privacy & Security → Input Monitoring → MCHOSE Control**, then quit and reopen the app. The bundle script signs with your local `Apple Development` identity when available so macOS keeps permissions across rebuilds (otherwise it signs ad hoc).

### Linux (manual install / build from source)

If you used the one-line installer above, you're done. To install manually or build from source, install the Wayland/X11, font, and udev development packages for your distribution:

Ubuntu / Debian:

```sh
sudo apt-get update
sudo apt-get install -y \
  pkg-config libfontconfig1-dev libfreetype6-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libx11-xcb-dev libxcb-randr0-dev libxcb-xfixes0-dev \
  libxcb-shape0-dev libxcb-xkb-dev libxcb-render0-dev \
  libxcb-render-util0-dev libxcb-icccm4-dev libxcb-image0-dev \
  libxcb-keysyms1-dev libxcb-util-dev libx11-dev libudev-dev
```

Arch Linux / Manjaro:

```sh
sudo pacman -S --needed base-devel pkgconf fontconfig freetype2 \
  libxkbcommon libxcb libx11 wayland systemd xcb-util xcb-util-image \
  xcb-util-keysyms xcb-util-renderutil xcb-util-wm
```

Fedora:

```sh
sudo dnf install gcc gcc-c++ make pkgconf-pkg-config fontconfig-devel \
  freetype-devel libxkbcommon-devel libX11-devel libxcb-devel \
  wayland-devel systemd-devel xcb-util-devel xcb-util-image-devel \
  xcb-util-keysyms-devel xcb-util-renderutil-devel xcb-util-wm-devel
```

openSUSE Tumbleweed / Leap:

```sh
sudo zypper install -t pattern devel_basis
sudo zypper install pkg-config fontconfig-devel freetype2-devel \
  libxkbcommon-devel libX11-devel libxcb-devel wayland-devel systemd-devel \
  xcb-util-devel xcb-util-image-devel xcb-util-keysyms-devel \
  xcb-util-renderutil-devel xcb-util-wm-devel
```

Install the udev rules for non-root `/dev/hidraw*` access and replug your keyboard or receiver:

```sh
sudo install -Dm644 packaging/linux/99-mchose-control.rules \
  /etc/udev/rules.d/99-mchose-control.rules
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Log out and back in if the device still reports a permission error, then unplug
and reconnect the keyboard or receiver. The rule grants access to the active
desktop user; running MCHOSE Control with `sudo` is not required. On systems
without `udev` or `TAG+="uaccess"` support, use the distribution's equivalent
device permission mechanism.

Build and run:

```sh
cargo build --release --locked
./target/release/mchose-control
```

Prebuilt Linux archives are published for x86_64 and aarch64 (64-bit ARM).
Extract the archive, install its `99-mchose-control.rules` file as shown above,
and run `mchose-control` from the extracted directory.

### Windows

Install the MSVC build tools and Windows SDK, then:

```sh
cargo build --release --locked --target x86_64-pc-windows-msvc
# or for Windows on ARM64:
cargo build --release --locked --target aarch64-pc-windows-msvc
.\target\x86_64-pc-windows-msvc\release\mchose-control.exe
```

[`.cargo/config.toml`](.cargo/config.toml) enables `+crt-static` for both Windows targets, so release binaries are self-contained and do not depend on `VCRUNTIME140.dll`. Release builds use the Windows GUI subsystem (no console window); CLI diagnostics launched from a terminal attach back to the parent console so `mchose-control.exe --list-devices` still prints output.

Vendor HID collections (`FF00`/`FF02`) are accessible normally, and the 2.4 GHz receiver uses `HidDevice::write` so Windows-native hidapi does not size output reports from the receiver's zero `FeatureReportByteLength`. Windows restricts direct access to standard boot-keyboard collections (`0001:0006`), so optional CLI key-capture diagnostics cannot read physical keypresses on Windows.

The Windows installers are built with Inno Setup 6.3+ (ARM64 installers require 6.3+). After staging the release files in `release/mchose-control-windows-x86_64` or `release/mchose-control-windows-arm64` as in CI, run:

```powershell
.\packaging\windows\build-installer.ps1
.\packaging\windows\build-installer.ps1 -Arch arm64
```

CI signs the staged executable and installer with `signtool.exe` via [`packaging/windows/sign.ps1`](packaging/windows/sign.ps1) when `WINDOWS_PFX_CERTIFICATE` (base64 `.pfx`) and `WINDOWS_PFX_PASSWORD` secrets are configured; without those secrets signing is skipped.

---

## CLI & Diagnostics

Headless flags print results to stdout and write reports into your OS temporary directory (`std::env::temp_dir()`).

| Flag | Mode | Description |
| --- | --- | --- |
| `--list-devices` | Read-only | Enumerate external HID devices and transport/permission status |
| `--probe-wired` | Read-only | Probe wired battery, performance, lighting, 3 key layers, and RGB |
| `--probe-receiver-link` | Read-only | Read wireless battery, performance, and active model resolution |
| `--probe-receiver-signature` | Read-only | Read wireless model signature (command `0x05`) |
| `--probe-receiver-state` | Read-only | Read full wireless snapshot summary |
| `--probe-receiver-keymap` | Read-only | Read wireless key layers 0, 1, and 2 |
| `--probe-receiver-macro` | Read-only | Read wireless 512-byte macro table |
| `--test-brightness` | Guarded write | Temporary wired brightness change + readback + restore |
| `--test-rgb` | Guarded write | Temporary wired single-LED RGB change + readback + restore |
| `--test-receiver-light-visible` | Guarded write | Temporary wireless effect change + readback + restore |
| `--test-receiver-rgb-visible` | Guarded write | Temporary wireless solid-green RGB test + readback + restore |
| `--test-receiver-key-slot` | Guarded write | Temporary Layer 0 A→B remap test + capture + restore |
| `--test-receiver-macro-playback` | Guarded write | Temporary probe macro upload/assign test + capture + restore |

Example:

```sh
cargo run -- --list-devices
```

On macOS, launch a probe through the signed bundle so it inherits Input Monitoring permission:

```sh
open -n -a "dist/MCHOSE Control.app" --args --probe-wired
```

---

## Data Storage & Privacy

MCHOSE Control makes **no network requests** and collects **no telemetry**. Local macros and profile snapshots are stored atomically (with a `.bak` backup) at:

- **macOS:** `~/Library/Application Support/MCHOSE Control/library.json`
- **Linux:** `$XDG_CONFIG_HOME/MCHOSE Control/library.json` (or `~/.config/MCHOSE Control/library.json`)
- **Windows:** `%APPDATA%\MCHOSE Control\library.json`

---

## Project Layout

```text
src/
├── main.rs            # Entry point
├── app.rs             # CLI diagnostic dispatch and startup
├── model.rs           # Multi-model registry API and resolution
├── model_data.rs      # Generated 18-model schema (do not hand-edit)
├── device/            # HID discovery, wired & 2.4 GHz transports, BLE gate
├── protocol/          # Wired (0x06/0x09), wireless (0x13), and macro codecs
├── services/          # Transactional read/write/rollback and local library
└── ui/                # GPUI shell, theme, shared components, keyboard layout, pages
assets/                # App icon, logo, screenshots, and reference model schemas
packaging/linux/       # udev rules for non-root HID access
packaging/macos/       # DMG builder
packaging/windows/     # Inno Setup x86_64/ARM64 installer and signing helpers
packaging/aur/         # Arch Linux package
scripts/               # macOS bundle script, model generator, logo generator
research/              # Protocol notes and multi-model evidence docs
```

---

## Development & Contributing

```sh
cargo fmt --check
cargo clippy --all-targets
cargo test --locked
```

### Regenerating model data

Never hand-edit `src/model_data.rs`. After updating `assets/models.json` or `assets/wireless_signatures.json`, regenerate it with:

```sh
python3 scripts/generate_models.py
```

Keep `G75_PRO_KEYS` intact in `src/ui/keyboard_layout.rs` (the generator reads its tuned labels and modifier flags).

### Ways to contribute

- **Test unverified models:** run the read-only probes (`--list-devices`, `--probe-receiver-signature`, `--probe-receiver-link`, `--probe-wired`) on any of the 17 schema-derived keyboards and report the output.
- **Test Linux / Windows:** confirm runtime HID discovery, reads, and writes on physical hardware.
- **Per-key RGB mapping:** help map physical key positions to the 126-LED index table.
- **Protocol documentation:** share findings from live captures (without committing large binary dumps).

Please read [`AGENTS.md`](AGENTS.md) and [`DESIGN_GUIDE.md`](DESIGN_GUIDE.md) before modifying protocol code, hardware tests, or UI components.

---

## FAQ

**Is MCHOSE Control the same as MCHOSE HUB?**
No. MCHOSE Control is an independent, open-source **MCHOSE HUB alternative** (also known as M HUB). It is not affiliated with, endorsed by, or sponsored by MCHOSE.

**Can I use MCHOSE Control instead of MCHOSE HUB?**
For the supported features — lighting effects, per-key RGB, key remapping, macros, and performance settings — yes. Firmware updates, onboard profile switching, and multi-device lighting sync are out of scope.

**Which MCHOSE keyboards does it support?**
The G75 Pro is live-verified; 17 more models (G75 V2, G87, G87 V2, G98, G98 Pro, G98 V2, GX87, GX87 V2, K87, K99, K99 V2, KX75, UT98, X75, X75 V2, Z75, Z75S) are schema-derived and labeled unverified in the app. See [Supported Hardware & Status](#supported-hardware--status).

**Does it work on macOS, Linux, and Windows?**
Yes — MCHOSE Control is a native desktop app for all three platforms, with prebuilt installers for macOS (DMG), Windows (EXE, x86_64 and ARM64), and Linux (install script, x86_64 and aarch64).

---

## Disclaimer

MCHOSE Control is an unofficial, independent open-source project and is **not affiliated with, endorsed by, or sponsored by MCHOSE**. Hardware writes are guarded with readback and rollback wherever supported, but you use this software at your own risk.

## License

Licensed under the [MIT License](LICENSE).
