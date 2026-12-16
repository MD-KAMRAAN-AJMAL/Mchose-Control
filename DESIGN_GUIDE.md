# MCHOSE Control (G75 Pro) — UI/UX Design Guide & Architecture Spec

This document defines the visual language, component architecture, page specifications, hardware-state rules, and GPUI coding conventions for **MCHOSE Control**. It is written so human contributors and AI coding agents can design, extend, and maintain every screen consistently while staying 100% faithful to the verified MCHOSE G75 Pro HID protocol and MCHOSE M HUB's dark hardware studio aesthetic.

---

## 1. Design Philosophy: "M HUB Obsidian Studio"

**MCHOSE Control** takes direct visual inspiration from **MCHOSE M HUB's dark-mode hardware workbench** and refines it for native macOS/desktop GPUI ergonomics:

1. **Keyboard-First Workbench:** Whenever configuring **Keys**, **Per-Key RGB Lighting**, or **Macros**, the **physical 82-key G75 Pro 75% exploded layout** sits center-stage as a direct manipulation surface—not buried behind raw `00..95` slot lists.
2. **Obsidian Depth Hierarchy:** Pure black / deep carbon app chrome (`#090a0d`–`#141414`), elevated graphite cards (`#1a1a1d`), matte keycap tray (`#2b2d31`), and subtle `1px` hairlines (`#2b2d31`) make RGB colors and active focus states pop without visual noise.
3. **Cobalt Precision + Hardware Semantic Accents:** Electric MCHOSE Cobalt (`#0053e2` / `#2979ff`) marks interactive selection, primary actions, and active navigation, while Emerald (`#32aa70`), Amber (`#e26735`), and Coral (`#ea5e56`) are reserved strictly for connection health, warnings, and destructive/rollback alerts.
4. **Immediate Truth (Readback-Verified UI):** Every hardware mutation runs asynchronously on GPUI's background executor, verifies full-block readback, rolls back on mismatch, and **automatically refreshes the active `KeyboardSnapshot`** so the UI always mirrors real firmware state.

---

## 2. Design Tokens (`src/ui/theme.rs`)

All UI code must reference constants from [`src/ui/theme.rs`](src/ui/theme.rs) rather than hardcoding ad-hoc hex values.

### 2.1 Color Palette

| Token | Hex | M HUB Equivalent | Usage |
|---|---|---|---|
| `BG` | `0x0a0b0e` | `--device-bg` / `--mc-color-w28` | Root application canvas |
| `SIDEBAR_BG` | `0x111215` | `--mc-color-w36` (`#141414`) | Left navigation rail & top telemetry bar |
| `PANEL` | `0x181a1e` | `--device-card-bg` / `--mc-color-w12` | Primary cards, side drawers, property sheets |
| `PANEL_2` | `0x212328` | `--mc-color-w11` (`#212225`) | Nested controls, resting pills, secondary surfaces |
| `PANEL_HOVER` | `0x2a2d33` | `--gray-bg-active` (`#28292c`) | Hover fill for interactive pills and buttons |
| `KB_CHASSIS` | `0x24262b` | `--keyboard-bg` (`#303134`) | Recessed keyboard tray bezel |
| `KEYCAP_BG` | `0x1b1d21` | `--keyboard-item-bg` (`#212225`) | Standard alpha/numeric keycap fill |
| `KEYCAP_MOD_BG` | `0x282b31` | `--keyboard-special-item-bg` (`#303134`) | Modifier / utility / Fn keycap fill |
| `BORDER` | `0x2a2d34` | `--border` (`#2b2b2b`) | Card and container `1px` structural borders |
| `BORDER_STRONG` | `0x3f434c` | `--secondary-border` (`#4a4b50`) | Elevated button borders & keycap edges |
| `TEXT` | `0xf5f7fa` | `--text-color-main` (`#ffffff`) | Primary headings, labels, active values |
| `MUTED` | `0x8e95a2` | `--text-color-desc` | Subtitles, metadata, slot indices |
| `ACCENT` | `0x0053e2` | `--mc-color-w37` (`#0053e2`) | Primary CTA fill, active tab indicator |
| `ACCENT_BRIGHT` | `0x3b82f6` | `--mc-color-b3` | Primary focus rings, selected key halo, text highlight |
| `ACCENT_SURFACE` | `0x122240` | `--mc-color-w38` | Tinted fill for selected pills / active nav |
| `GREEN` | `0x32aa70` | `--green-success` | Connected state, verified readbacks, healthy battery |
| `GREEN_SURFACE` | `0x132b20` | — | Tinted emerald badge/status surface |
| `AMBER` | `0xe26735` | `--orange-warning` | Firmware mode notices, Mac/Win warnings, sleeping link |
| `AMBER_SURFACE` | `0x301d15` | `--orange-opacity-20` | Tinted warning banner surface |
| `RED` | `0xea5e56` | `--red-warning` | Destructive buttons, rollback/readback error alerts |
| `RED_SURFACE` | `0x331919` | — | Destructive button fill & error surface |

### 2.2 Typography, Spacing & Radius Scale

- **Spacing Grid:** `4px` base unit (`gap_1` = `4px`, `gap_2` = `8px`, `gap_3` = `12px`, `gap_4` = `16px`, `gap_5` = `20px`).
- **Padding:** Cards `p_5` (`20px`) or `p_4` (`16px`); compact chips `px_3 py_2`; primary CTAs `px_4 py_2.5`.
- **Corner Radii:**
  - `4px–6px` (`rounded_md`): Individual keycaps, LED swatches, compact chips.
  - `8px` (`rounded_lg`): Buttons, segmented pills, nav items (`--el-border-radius-base`).
  - `12px` (`rounded_xl`): Feature cards, side inspectors, keyboard tray.
- **Type Hierarchy:**
  - **Page Title:** `text_2xl`, `FontWeight::BOLD`, `TEXT`.
  - **Section Eyebrow:** `text_xs`, `FontWeight::SEMIBOLD`, uppercase tracking, `MUTED` or `ACCENT_BRIGHT`.
  - **Card Title:** `text_sm`, `FontWeight::SEMIBOLD`, `TEXT`.
  - **Body / Helper:** `text_xs` / `text_sm`, `MUTED`.

---

## 3. Global Application Shell (`src/ui/mod.rs`)

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ [M] MCHOSE HUB   │ Top Telemetry Bar: [● 2.4 GHz] [🔋 100%] [Win Mode] [Sync] │
├──────────────────┼───────────────────────────────────────────────────────────┤
│ Sidebar (224px)  │ Main Scrollable Workspace (max width clean responsive)    │
│                  │                                                           │
│  ◫ Overview      │  Active Page Content                                      │
│  ⌘ Key Mapping   │  - Overview / Quick Telemetry / Capabilities              │
│  ✦ Lighting      │  - Key Mapping (Physical Keyboard + Action Picker)        │
│  ⌁ Macros        │  - Lighting Studio (Presets + Per-Key Keyboard Painter)   │
│  ◷ Performance   │  - Macros (Library + Sequence Builder + Keyboard Target)  │
│  ▤ Profiles      │  - Performance (Polling / Latency / OS Mode / Sleep)      │
│                  │  - Profiles (Save / Rename / Apply / Duplicate / Delete)  │
│  ──────────────  │                                                           │
│  Link Status     │───────────────────────────────────────────────────────────│
│  v0.2 · G75 Pro  │ Persistent Operation Status Bar (Progress / Result / Err) │
└──────────────────┴───────────────────────────────────────────────────────────┘
```

### Shell Rules
1. **Always-Visible Hardware Telemetry Strip:** The top bar (`h = 64px`) shows:
   - Connection Transport chip (`2.4 GHz Wireless` or `USB-C Wired` in Green, or `Disconnected` in Muted).
   - Battery % (`battery_raw%`) + charging status icon when wireless or charging.
   - Active OS Layout chip (`Windows / Custom` vs `Mac Mode`).
   - Active Lighting badge (e.g. `Steady · Lvl 5`).
   - Action buttons: **Rescan USB**, **Sync from Keyboard** (`Read`).
2. **Auto-Sync on Startup & After Writes:**
   - When a supported device is detected at startup, trigger an automatic initial `read_control_state()` so Overview, Lighting, Key Mapping, and Performance render live data immediately (with graceful retry prompt if the 2.4 GHz keyboard is asleep).
   - Every successful hardware write (`set_*`, `apply_mac_custom_layout`, `apply_profile`, `write_macros_and_assign`, `restore_factory_defaults`) refreshes `device_state` automatically so displayed bindings, LEDs, and settings stay accurate.
3. **Persistent Bottom / Header Status Toast:** Never hide write feedback on a different page. Any mutation surfaces its spinner (`Writing to keyboard…`), verified success (`Saved & readback verified`), or safe rollback message visibly in the workspace chrome.

---

## 4. Shared Core Component: Interactive G75 Pro Keyboard (`src/ui/keyboard_layout.rs` & `src/ui/components.rs`)

Instead of raw slot lists (`00..95`) or unlabelled `0..125` boxes, **Key Mapping**, **Lighting (Custom RGB)**, **Macros**, and **Overview** share one geometry-accurate **MCHOSE G75 Pro 75% Exploded Keyboard Canvas**, sourced directly from M HUB's `G75ProKeyBoard` (`KEYBOARD_DESIGN_SIZE = 736×292`, 6 rows, 82 physical keys) and mapped 1:1 to `keyList$6` slot indices (`0..95`) and `rgb[slot]` (`0..126`).

### Row Structure & Exact Geometry (`margin_top`, `margin_left`, `width`)
- **Row 0 (Function + Esc/Ins/Del, `mt=0`):** `Esc` (0, w42) · `+16` · `F1` (6)..`F4` (24) · `+12` · `F5` (30)..`F8` (48) · `+12` · `F9` (54)..`F12` (72) · `+16` · `Insert` (78), `Delete` (90)
- **Row 1 (Numbers + Home, `mt=14`):** `` ` `` (1)..`=` (73), `Backspace` (79, w82), `Home` (91)
- **Row 2 (QWERTY + PgUp, `mt=4`):** `Tab` (2, w60), `Q` (8)..`]` (74), `\` (80, w63), `PgUp` (92)
- **Row 3 (Home Row + PgDn, `mt=4`):** `Caps` (3, w72), `A` (9)..`'` (69), `Enter` (81, w98), `PgDn` (93)
- **Row 4 (Shift + Up/End, `mt=4`):** `Shift` (4, w92), `Z` (10)..`/` (64), `RShift` (82, w78), `↑` (88), `End` (94)
- **Row 5 (Bottom Modifiers + Arrows, `mt=4`):** `Ctrl` (5, w50), `Win` (11, w50), `Alt` (17, w50), `Space` (35, w286), `Fn` (53, w54), `RCtrl` (59, w54) · `+28` · `←` (83), `↓` (89), `→` (95)

### Rendering Modes
1. **`Inspect / KeyMap` Mode:**
   - Top label: physical keycap legend (`Esc`, `A`, `Enter`).
   - Bottom sub-label (when remapped on active layer): decoded binding (`B`, `Cmd+C`, `Play`, `M#0`, `Disabled`) highlighted in Cobalt (`ACCENT_BRIGHT`) or Amber (`Macro`).
   - Selected slot shows a crisp `2px` Cobalt border + tinted `ACCENT_SURFACE` background.
2. **`PerKeyRgb` Mode (Lighting Studio):**
   - Each keycap displays a glowing bottom LED bar / tinted border using the live RGB value from `snapshot.led_colors[slot]`.
   - Clicking a key selects AND optionally paints it in one click when Brush mode is enabled (or selects + picks swatch cleanly).
3. **`MacroTarget` Mode (Macros Page):**
   - Keys currently bound to `[0x03, mode, 0x01, idx]` display a distinct Cobalt/Emerald `M0` / macro pill badge.
   - Clicking any physical key on the keyboard directly targets that physical key (`selected_key`) for macro assignment without leaving the Macros page!

---

## 5. Page-by-Page UI/UX Specifications

### 5.1 Overview (`src/ui/pages/overview.rs`)
- **Goal:** Instant confidence in device connection, telemetry, and hardware readiness.
- **Layout:**
  - **Hero Hardware Banner:** Device title (`MCHOSE G75 Pro`), transport chip (`2.4 GHz` / `USB-C Wired`), VID:PID badge, live non-interactive **Visual Keyboard Preview** (reflecting active LEDs or dark keycaps), and primary **"Sync Hardware"** CTA.
  - **4 Telemetry KPI Cards:** Battery (`%` + charge status), Active Lighting (`Effect · Level X/9 · Speed · Single/Multi`), Polling & Latency (`1000 Hz · Speed`), Mode & Sleep (`Windows/Custom` or `Mac Mode` + `Sleep timeout`).
  - **Quick Actions & Readiness Grid:** One-click shortcuts to *Switch Mac Opt/Cmd (Win Mode)*, *Jump to Macros*, *Open Lighting Studio*, plus protocol verification badges.

### 5.2 Key Mapping (`src/ui/pages/keys.rs`)
- **Goal:** Match M HUB's intuitive key remapping across `Default`, `Fn`, and `Fn2` layers.
- **Layout:** Two-section vertical/split workbench:
  - **Top Canvas:** Layer Switcher (`Default`, `Fn`, `Fn2`), macOS Quick Preset bar (`Mac Cmd/Opt layout (Win mode)` & `Restore Win/Alt`), **Restore Layer Key / Reset Selected Key**, and the **82-Key Interactive G75 Pro Keyboard**.
  - **Bottom Action Deck (Tabbed Category Picker):**
    - `Basic Keys`: Full alphanumerics, modifiers, F1–F12, navigation, punctuation.
    - `Shortcuts`: `Cmd/Win+C` (Copy), `Cmd/Win+V` (Paste), `Cmd/Win+X` (Cut), `Cmd/Win+Z` (Undo), `Cmd/Win+A`, `Cmd/Win+Space`, `Cmd+Tab`, `Cmd+W`.
    - `Media & System`: Play/Pause, Next, Previous, Stop, Mute, Vol+, Vol−, Brightness+/−, Calculator.
    - `Mouse`: Left Click, Right Click, Middle Click, Mouse Back, Mouse Forward.
    - `Macro / Special`: Quick-bind any saved local macro directly from the Keys tab, `Fn Layer`, `Disable Key` (`[0, 0, 0, 0]` / `[1, 0, 0, 0]`), or `Reset Key to Default`.
- **Behavioral Rule:** Writing to Layer 0 automatically ensures `macSwitch = 0` so custom bindings execute physically on keypress. Show an inline notice if the user is currently in `Mac Mode (0x02)`.

### 5.3 Lighting Studio (`src/ui/pages/lighting.rs`)
- **Goal:** Effortless control of all 16 M HUB preset effects AND per-key RGB painting on the real 75% keyboard.
- **Layout:**
  - **Top Parameter Bar:** Active Effect summary pill + **Brightness (`1..=9`)** segmented bar + **Speed (`1..=5`)** segmented bar + **Color Mode (`Single Color` / `Multi-Color`)**.
  - **Preset Effects Grid:** Clean cards/chips for all 16 documented modes (`Off`, `Steady`, `Breathing`, `Rainbow`, `Reactive`, `Rain`, `Ripple`, `Stars`, `Stream`, `Wave`, `Shadow`, `Sine`, `Pinwheel`, `Waterfall`, `Bloom`, `Custom`), highlighting the currently active effect!
  - **Effect Color Strip:** Shown cleanly when a single-color-capable effect is active (`Red`, `Orange`, `Yellow`, `Green`, `Cyan`, `Blue`, `Purple`, `Pink`, `White` + custom R/G/B steppers).
  - **Per-Key RGB Studio (`Mode 21`):** Interactive **82-Key Physical Keyboard Canvas** where clicking any key selects or paints it with the chosen Brush Color (`Red`, `Orange`, `Yellow`, `Green`, `Cyan`, `Blue`, `Purple`, `Pink`, `White`, `Off`), plus **"Paint Selected Key"** and **"Fill All Keys"** / **"Clear All LEDs"** convenience controls.

### 5.4 Macros (`src/ui/pages/macros.rs`)
- **Goal:** Fix all previous UX friction so creating, editing, binding, and testing a macro takes under 15 seconds.
- **Layout (Split Workbench):**
  - **Left Column — Macro Library & Editor:**
    - Header with **`+ New Macro`** primary Cobalt CTA.
    - Clickable **Macro List Cards** (clicking anywhere on the card selects it—no unstyled text links!), showing macro name, step count badge, sequence preview, **Duplicate**, and **Delete** icon/buttons.
    - **Macro Inspector & Step Editor** (always clearly visible for the active macro):
      - **Rename Preset / Inline Name Selector** (rename button/quick name presets or editable text field) + **Default Step Delay** (`15 ms`, `25 ms`, `50 ms`, `100 ms`).
      - **Visual Timeline List:** Ordered chips/rows (`01 Press B`, `02 Wait 50ms`) with `↑`, `↓`, `×` buttons.
      - **Categorized Step Palette:** Compact tabs/groups (`Letters A–Z`, `Numbers 0–9`, `Modifiers & Nav` incl. `Command`, `F1–F12`, `Delays 25ms–1s`, `Clear`).
  - **Right Column — Visual Assignment & Test Target:**
    - **Interactive 75% Physical Keyboard** (showing any existing `M#` macro bindings directly on the keycaps!). Clicking e.g. **A** or **F1** selects that physical key immediately.
    - **Target Summary Card:** Shows `Target: Key A (slot 09) · Layer Default` + **Playback Mode** (`Run once`, `Repeat until another key`, `Repeat while held`).
    - Primary Cobalt CTA: **`Save & Assign Macro to Key`** (writes macro table + key-layer record + ensures `macSwitch = 0` on Layer 0 + reads back + refreshes snapshot, works on **both** 2.4 GHz wireless and USB-C wired).

### 5.5 Performance & Device Settings (`src/ui/pages/performance.rs`)
- **Goal:** Clean grouped hardware toggles matching M HUB's Device/Performance view.
- **Controls:**
  - **Polling Rate:** `250 Hz`, `500 Hz`, `1000 Hz` (active option highlighted from `snapshot`).
  - **Latency Mode:** `Speed (Low Latency)` vs `Standard`.
  - **OS / Layer Mode:** `Windows / Custom Mode (Remaps & Macros Active)` vs `Mac Mode (Built-in macOS FN/Modifiers, Ignores Layer 0)`.
  - **Windows Key Lock:** `Unlocked` vs `Locked` (auto-disabled/noted when `Mac Mode` is active, matching M HUB).
  - **Wireless Sleep Timeout:** `Never`, `1 min`, `2 min`, `5 min`, `10 min`, `15 min`, `20 min` (`perf[24] = minutes * 2`).
  - **Maintenance / Factory Reset:** Guarded **"Restore Factory Defaults"** (requires a two-step arm & confirm click) resetting performance, lighting, and layers safely with readback verification.

### 5.6 Profiles (`src/ui/pages/profiles.rs`)
- **Goal:** Manage local snapshots cleanly and push complete configurations back to the keyboard.
- **Controls:**
  - **`+ Save Current Keyboard State`** primary button.
  - Each Profile Card shows Profile Name, Mode, Brightness Level, Polling Rate, Latency, and OS Mode (`Windows/Custom` vs `Mac`), with actions:
    - **`Apply to Keyboard`** (Cobalt primary button — writes perf, lighting colors, all 3 key layers, and per-key RGB, then refreshes `device_state`).
    - **`Duplicate`**
    - **`Delete`**

---

## 6. Contributor & AI Agent Engineering Rules

When extending or modifying files under `src/ui/`, follow these mandatory rules:

1. **Element IDs in Loops:** Every interactive element in GPUI must have a globally unique ID using `(&'static str, usize)` tuples (e.g. `.id(("kb-key", slot))`, `.id(("effect-btn", idx))`). Never pass bare repeated string labels across different sections.
2. **No Blocking HID Work on the Render Thread:** Every call into `KeyboardService` or `receiver` must run via `cx.background_executor().spawn(...)` and update UI state inside `this.update(cx, ...)`.
3. **Always Refresh Snapshot After Mutations:** Route hardware mutations through `Dashboard::run_control_action`, which re-reads `KeyboardService::read_control_state()` (or updates state deterministically if read fails on sleep) so active pills, colors, and keycap labels update immediately.
4. **Preserve Protocol Safety Guards:** Never bypass full-block readback verification or rollback logic inside `src/services/keyboard.rs` and `src/services/receiver.rs`.
5. **Respect G75 Pro Slot & Mac-Mode Semantics:**
   - Valid `keyList$6` key slots live in `0..96` (with 82 physical keys and 14 spacer slots).
   - Valid brightness range is `1..=9`; speed is `0..=4`; `multiColor` is `7` (multi) vs `0` (single); `sleep_raw` is `minutes * 2`; `macSwitch` is `0` (Windows/Custom) vs `2` (Mac built-in).
6. **File Organization:**
   - `src/ui/theme.rs` — M HUB Obsidian Studio palette & spacing constants.
   - `src/ui/keyboard_layout.rs` — Static `G75ProKeyBoard` physical key geometry (`82` keys, row grouping, `slot`, `default_code`), action catalogs (`BASIC_KEY_CHOICES`, `SHORTCUT_CHOICES`, `MEDIA_CHOICES`, `MOUSE_CHOICES`, `SPECIAL_CHOICES`), and `decode_key_code` helper.
   - `src/ui/components.rs` — Reusable cards, status chips, active option buttons, and shared `render_physical_keyboard(...)` interactive 75% canvas.
   - `src/ui/mod.rs` — App shell (`Dashboard` state, sidebar, telemetry header, status bar, auto-sync).
   - `src/ui/pages/*.rs` — Individual page renderers (`overview`, `keys`, `lighting`, `macros`, `performance`, `profiles`).
