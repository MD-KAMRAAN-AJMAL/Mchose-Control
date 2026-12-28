<div align="center">

<img src="assets/logo.png" width="96" alt="MCHOSE Control logo">

# MCHOSE Control

**A native, lightweight desktop configurator for MCHOSE keyboards — built in Rust with GPUI.**

Configure lighting, per-key RGB, key layers, macros, polling rate, sleep timeout, and local profiles over **USB-C wired** and the **2.4 GHz wireless receiver** — no Electron, no browser driver, no telemetry.

A free, open-source **MCHOSE HUB / M HUB alternative** for macOS, Linux, and Windows.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Built with Rust](https://img.shields.io/badge/rust-edition%202024-orange.svg)
![UI: GPUI](https://img.shields.io/badge/ui-GPUI-1f6feb.svg)
![Platform: macOS | Linux | Windows](https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey.svg)

[Features](#features) · [Install](#installation) · [Supported devices](#supported-hardware) · [Build from source](#building-from-source) · [CLI](#cli--diagnostics) · [Contributing](#contributing)

</div>

---

![MCHOSE Control Device overview](assets/screenshots/overview.png)

<details>
<summary><b>More screenshots</b> — Key Mapping, Lighting, Macros, Performance, Profiles</summary>

| Key Mapping | Lighting |
| :---: | :---: |
| ![Key Mapping](assets/screenshots/keys.png) | ![Lighting](assets/screenshots/lighting.png) |

| Macros | Performance |
| :---: | :---: |
| ![Macros](assets/screenshots/macros.png) | ![Performance](assets/screenshots/performance.png) |

| Profiles |
| :---: |
| ![Profiles](assets/screenshots/profiles.png) |

</details>

---

## Features

| | |
| --- | --- |
| **Device overview** | Live connection state, battery percentage and charging status, active lighting/polling/mode summary, automatic rescanning. |
| **Key mapping** | Interactive physical layout across **Default**, **Fn**, and **Fn2** layers, with categories for basic keys, shortcuts, media/system keys, mouse actions, macros, and special keys. Includes a **Mac Cmd / Option** preset and layer restore/clear controls. |
| **Lighting & per-key RGB** | 16 built-in effects, brightness, speed, single/multi-color mode, color swatches, and a 126-LED per-key RGB editor. |
| **Music Sync (wired G75 Pro)** | Audio-reactive per-key lighting from system output audio at ~25 fps over the real-time `0x08` channel, with Equalizer (16 keyboard columns as vertical frequency bars with a red-to-white gradient), Pulse, and Wave styles, sensitivity, and brightness controls. The original lighting mode is backed up, restored, and verified on Stop, window close, or app quit. |
| **Macros** | Local macro library and sequence editor with key taps and waits, plus upload and trigger-key assignment over the 2.4 GHz receiver. |
| **Performance & power** | Polling rate, latency mode, Windows key lock, Mac/Windows mode (`macSwitch`), and wireless sleep timeout (`Never` through `30 min`). |
| **Local profiles** | Save, duplicate, delete, and apply full keyboard snapshots stored locally on your computer. |
| **Safety-first writes** | Device transactions are serialized, verified by readback, and rolled back to captured originals on failure. |

---

## Supported Hardware

### Transports

| Transport | USB / BLE ID | Status | Notes |
| --- | --- | --- | --- |
| **USB-C wired** | `258A:010C` (`FF00`) | Supported | Model resolved from the product string when present. Wired macro/remap playback is not yet live-verified. |
| **2.4 GHz wireless** | `41E4:2001` (`FF02:0002`) | Supported | Model resolved from the wireless `0x05` signature once awake. Live-verified on G75 Pro. |
| **Bluetooth LE** | `3554:FA07` (`FF02:0002`) | Disabled | Reads drop most packets and lag typing. Devices are still detected, with a notice in the app. |

### Models

The registry covers **18 MCHOSE keyboards** sharing the BY/wired feature-report (`0x06` / `0x09`) protocol family.

| Status | Models |
| --- | --- |
| **Live-verified** | **G75 Pro** |
| **Schema-derived (unverified)** | G75 V2, G87, G87 V2, G98, G98 Pro, G98 V2, GX87, GX87 V2, K87, K99, K99 V2, KX75, UT98, X75, X75 V2, Z75, Z75S |

> Only the **G75 Pro** has been tested on physical hardware. The other 17 models are generated from reference schema data and labeled unverified in the app. Hardware-test reports and PRs are welcome — see [`research/multi-model-support.md`](research/multi-model-support.md).

> **Layer 0 remaps & macros:** G75 Pro firmware ignores Layer 0 custom bindings and macros in Mac mode (`macSwitch != 0`). Applying a Layer 0 remap, macro assignment, or the Mac Cmd/Option preset automatically switches to Windows / Custom mode (`macSwitch = 0`), verifies the write, and restores the original layer on failure.

> **Music Sync is wired G75 Pro only:** it streams over the G75 Pro’s live-verified `0x08` real-time overlay at ~25 fps. Do not use the `0x06` per-key RGB config path for streaming — on wired G75 Pro every `0x06` RGB write blanks the LEDs for ~0.2–0.3 s. Non-G75 models are refused until their own `0x08` behavior is physically verified.

> **Out of scope:** Firmware updates, onboard profile switching, and multi-device lighting sync.

---

## Installation

Prebuilt downloads are on the [Releases](https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/releases) page.

### macOS (Apple Silicon)

Download [`mchose-control-macos-arm64.dmg`](https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/releases/latest/download/mchose-control-macos-arm64.dmg), open it, and drag **MCHOSE Control** into Applications.

Or with Homebrew:

```sh
brew tap MD-KAMRAAN-AJMAL/tap
brew install --cask mchose-control
```

The app is signed but not notarized. If Gatekeeper blocks the first launch, use **System Settings → Privacy & Security → Open Anyway**.

### Windows

| Architecture | Download |
| --- | --- |
| x86_64 | [`mchose-control-windows-x86_64-setup.exe`](https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/releases/latest/download/mchose-control-windows-x86_64-setup.exe) |
| ARM64 | [`mchose-control-windows-arm64-setup.exe`](https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/releases/latest/download/mchose-control-windows-arm64-setup.exe) |

Portable zips are available on the [Releases](https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control/releases) page. With Scoop:

```powershell
scoop bucket add mchose-control https://github.com/MD-KAMRAAN-AJMAL/scoop-mchose-control
scoop install mchose-control
```

<details>
<summary><b>SmartScreen / Defender notice</b></summary>

Installers are Authenticode-signed only when the repository's signing secrets are configured. Unsigned or newly published installers may trigger Edge's "isn't commonly downloaded" warning or the SmartScreen "Windows protected your PC" dialog. Only bypass these prompts for downloads from this repository's official Releases page; click **More info → Run anyway**. Removing the warning for all users requires a trusted code-signing certificate.

Windows binaries statically link the MSVC runtime (no Visual C++ Redistributable needed) and launch without a console window.

</details>

### Linux

```sh
curl -fsSL https://raw.githubusercontent.com/MD-KAMRAAN-AJMAL/Mchose-Control/main/install.sh | sh
```

The script downloads the latest release for your architecture (x86_64 or aarch64), installs it to `~/.local/bin`, adds it to your app menu with the icon, and installs the udev rules so the keyboard works without root (it may prompt for `sudo`). Replug your keyboard or receiver after installing, then launch **MCHOSE Control** from your app menu or run `mchose-control`.

<details>
<summary><b>Installer options & Arch Linux package</b></summary>

```sh
# Install a specific release
curl -fsSL https://raw.githubusercontent.com/MD-KAMRAAN-AJMAL/Mchose-Control/main/install.sh | sh -s -- --version v1.0.0

# Install system-wide under /usr/local
curl -fsSL https://raw.githubusercontent.com/MD-KAMRAAN-AJMAL/Mchose-Control/main/install.sh | sh -s -- --system

# Skip udev rules / uninstall
curl -fsSL https://raw.githubusercontent.com/MD-KAMRAAN-AJMAL/Mchose-Control/main/install.sh | sh -s -- --no-udev
curl -fsSL https://raw.githubusercontent.com/MD-KAMRAAN-AJMAL/Mchose-Control/main/install.sh | sh -s -- --uninstall
```

Arch Linux (requires `base-devel`):

```sh
git clone https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control.git
cd Mchose-Control/packaging/aur
makepkg -si
```

An AUR package (`mchose-control-bin`) will be published once AUR registration reopens.

</details>

---

## Building from Source

Requires [Rust](https://rustup.rs/) (edition 2024 toolchain). MCHOSE Control uses [GPUI](https://gpui.rs) for native rendering and [hidapi](https://github.com/ruabmbua/hidapi-rs) for HID communication.

**Platform status:** macOS is tested locally on physical G75 Pro hardware. Windows ARM64 was validated in a Windows 11 ARM64 VM with a passed-through G75 Pro dongle. Linux and physical x86_64 Windows runtime are unverified here, though CI builds all targets.

### macOS

Requires Xcode command line tools (with Metal support).

```sh
git clone https://github.com/MD-KAMRAAN-AJMAL/Mchose-Control.git
cd Mchose-Control
cargo run --release
```

Build and sign the standalone app bundle at `dist/MCHOSE Control.app`:

```sh
./scripts/bundle-macos.sh
```

Build a drag-to-Applications disk image at `dist/MCHOSE Control.dmg`:

```sh
./packaging/macos/create-dmg.sh
```

Grant **Input Monitoring** permission when prompted (**System Settings → Privacy & Security → Input Monitoring → MCHOSE Control**), then quit and reopen the app. The bundle script signs with your local `Apple Development` identity when available so permissions survive rebuilds.

**Music Sync** on macOS also requires **System Audio Recording** permission (**System Settings → Privacy & Security → Screen & System Audio Recording → MCHOSE Control**). The app shows the macOS prompt when you first start Music Sync; capture uses system output loopback, so no virtual audio cable is needed. Music Sync is wired G75 Pro only.

### Linux

```sh
cargo build --release --locked
./target/release/mchose-control
```

<details>
<summary><b>Build dependencies</b></summary>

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

</details>

Install udev rules for non-root `/dev/hidraw*` access, then replug your keyboard or receiver:

```sh
sudo install -Dm644 packaging/linux/99-mchose-control.rules \
  /etc/udev/rules.d/99-mchose-control.rules
sudo udevadm control --reload-rules && sudo udevadm trigger
```

If the device still reports a permission error, log out and back in. Do not run the app with `sudo`.

### Windows

Install the MSVC build tools and Windows SDK, then:

```sh
cargo build --release --locked --target x86_64-pc-windows-msvc
cargo build --release --locked --target aarch64-pc-windows-msvc
```

[`.cargo/config.toml`](.cargo/config.toml) statically links the MSVC runtime. Release builds use the GUI subsystem (no console window), while CLI flags attach to a parent console so diagnostics still print.

<details>
<summary><b>Build the Inno Setup installer</b></summary>

Built with Inno Setup 6.3+ (ARM64 requires 6.3+). Stage files in `release/mchose-control-windows-x86_64` or `release/mchose-control-windows-arm64` as in CI, then run:

```powershell
.\packaging\windows\build-installer.ps1
.\packaging\windows\build-installer.ps1 -Arch arm64
```

CI signs the executable and installer via [`packaging/windows/sign.ps1`](packaging/windows/sign.ps1) when `WINDOWS_PFX_CERTIFICATE` and `WINDOWS_PFX_PASSWORD` are configured.

</details>

---

## CLI & Diagnostics

Headless flags print to stdout and write reports into your OS temporary directory (`std::env::temp_dir()`).

<details>
<summary><b>All diagnostic flags</b></summary>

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
| `--probe-wired-perf` | Read-only | Dump the raw wired performance block and candidate lighting offsets |
| `--test-wired-music-channel` | Guarded write | Back up performance, enable `0x08` music overlay, stream visibility frames, restore + verify |
| `--test-wired-music-sync [seconds]` | Guarded write | Capture system audio, stream Music Sync over `0x08` for N seconds, restore + verify |
| `--test-receiver-light-visible` | Guarded write | Temporary wireless effect change + readback + restore |
| `--test-receiver-rgb-visible` | Guarded write | Temporary wireless solid-green RGB test + readback + restore |
| `--test-receiver-key-slot` | Guarded write | Temporary Layer 0 A→B remap test + capture + restore |
| `--test-receiver-macro-playback` | Guarded write | Temporary probe macro upload/assign test + capture + restore |

</details>

```sh
cargo run -- --list-devices
```

On macOS, launch probes through the signed bundle so they inherit Input Monitoring permission:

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

## Contributing

```sh
cargo fmt --check
cargo clippy --all-targets
cargo test --locked
```

If you change `assets/models.json` or `assets/wireless_signatures.json`, regenerate the model data — never hand-edit `src/model_data.rs`:

```sh
python3 scripts/generate_models.py
```

Keep `G75_PRO_KEYS` intact in `src/ui/keyboard_layout.rs` (the generator reads its labels and modifier flags).

**Ways to contribute:**

- **Test unverified models** — run the read-only probes on any of the 17 schema-derived keyboards and share the output.
- **Test Linux / Windows** — confirm runtime HID discovery, reads, and writes on physical hardware.
- **Per-key RGB mapping** — help map physical keys to the 126-LED index table.
- **Protocol documentation** — share findings from live captures.

Please read [`AGENTS.md`](AGENTS.md) and [`DESIGN_GUIDE.md`](DESIGN_GUIDE.md) before changing protocol code, hardware tests, or UI components.

<details>
<summary><b>Project layout</b></summary>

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

</details>

---

## FAQ

**Is MCHOSE Control the same as MCHOSE HUB?**
No. It is an independent, open-source **MCHOSE HUB / M HUB alternative** and is not affiliated with, endorsed by, or sponsored by MCHOSE.

**Can I use it instead of MCHOSE HUB?**
For supported features — lighting, per-key RGB, remapping, macros, and performance settings — yes. Firmware updates, onboard profile switching, and multi-device lighting sync are out of scope.

**Which keyboards are supported?**
The G75 Pro is live-verified; 17 more models are schema-derived and labeled unverified in the app. See [Supported Hardware](#supported-hardware).

**Does it work on macOS, Linux, and Windows?**
Yes — native builds and prebuilt packages exist for all three platforms.

---

## Disclaimer & License

MCHOSE Control is an unofficial, independent open-source project and is **not affiliated with, endorsed by, or sponsored by MCHOSE**. Hardware writes are guarded with readback and rollback wherever supported, but you use this software at your own risk.

Licensed under the [MIT License](LICENSE).
