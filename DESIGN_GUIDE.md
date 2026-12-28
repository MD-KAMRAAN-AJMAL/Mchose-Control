# MCHOSE Control — interface guide

This guide is the single source of truth for the Rust/GPUI G75 Pro configurator UI. Read it before editing the shell or any feature page, and update it when the shared system changes.

## Direction — "Soft Studio"

A calm, premium desktop control surface for a single piece of hardware. Think modern
device utilities (macOS System Settings clarity, Linear density, the MCHOSE-HUB Linux
device card): pale neutral canvas, white rounded cards with hairline borders and a soft
shadow, one cobalt selection accent, near-black primary buttons, and a dark keyboard
chassis that reads like a product render.

References (patterns only — never copy source or images):

- [MCHOSE-HUB for Linux](https://github.com/aipno/mchose-linux) — sidebar with device
  card, grouped navigation, large page title, soft rounded surface cards.
- [OpenMHub](https://github.com/brayanspagnol/OpenMHub) — compact feature navigation,
  lighting effect chooser, clear blue selection.
- M HUB web/desktop — the feature set and control semantics we must match.

### Explicitly avoid ("AI slop" checklist)

- No repeated pill-shaped buttons for every single action, no pill soup.
- No grid of identical bordered cards for unrelated settings; group related rows in one card.
- No nested outlined boxes inside outlined boxes; use spacing and hairlines.
- No oversized marketing hero copy, no emoji or decorative glyphs as icons.
- No rainbow gradients or more than one saturated accent hue.
- No raw debug text on screen unless it is a deliberate status/telemetry value.

## Visual tokens

All colours live in `src/ui/theme.rs`. Never hard-code a hex value in a page.

| Token | Value | Role |
|---|---|---|
| `BG` | `#EEF0F4` | App canvas behind cards |
| `SIDEBAR_BG` | `#FFFFFF` | Left navigation rail and footer bar |
| `PANEL` | `#FFFFFF` | Cards / work surfaces |
| `PANEL_2` | `#F4F5F8` | Secondary fill, sidebar device card, inset rows |
| `PANEL_HOVER` | `#E9ECF2` | Hover state |
| `KB_CHASSIS` | `#191C22` | Keyboard body |
| `KB_CHASSIS_EDGE` | `#2A2E37` | Keyboard body outline |
| `KEYCAP_BG` / `KEYCAP_MOD_BG` | `#FAFBFD` / `#E4E8EF` | Keycaps |
| `BORDER` / `BORDER_STRONG` | `#E4E7EE` / `#CBD1DC` | Hairlines / control outlines |
| `TEXT` | `#101216` | Primary text |
| `INK` / `INK_HOVER` | `#14161B` / `#2A2D35` | Primary buttons |
| `MUTED` | `#6B7280` | Labels, hints, secondary text |
| `ACCENT` / `ACCENT_BRIGHT` | `#0A5AE6` | Selection, active nav, focus ring |
| `ACCENT_SURFACE` | `#E8F0FF` | Selected background tint |
| `GREEN`, `AMBER`, `RED` (+ `*_SURFACE`) | — | Status only: connected/ok, caution, destructive/error |

Spacing rhythm: 4 / 8 px. Radii: `rounded_lg` (8) for controls, `rounded_xl` (12) for
insets/notices, `rounded_2xl` (16) for cards and the keyboard chassis. Controls are
34 px tall. Card padding is `p_5` (20 px) with `gap_4` (16 px) internal rhythm.

Typography scale:

- Page title: `text_xl` bold (20 px) — rendered by the shell, never repeated in a page.
- Card / section title: `text_sm` semibold (14 px).
- Body / row label: `text_sm` medium or regular.
- Hints, chips, buttons, field labels: `text_xs` (12 px).
- Hero metric value: `text_2xl` bold (24 px).
- Section eyebrow labels: 10 px semibold in `MUTED`, used sparingly.

## Application shell (owned by `src/ui/mod.rs`)

```
┌──────────────┬────────────────────────────────────────────────────┐
│ MCHOSE       │ Page title                 [chips] [Rescan] [Sync] │
│ Control      ├────────────────────────────────────────────────────┤
│ ┌──────────┐ │                                                    │
│ │ device   │ │  scrollable workspace (cards, gap_5)              │
│ │ card     │ │                                                    │
│ └──────────┘ │                                                    │
│ DEVICE       │                                                    │
│  • Device    │                                                    │
│ KEYBOARD     │                                                    │
│  • Key Mapping                                                    │
│  • Lighting  │                                                    │
│  • Macros    │                                                    │
│  • Performance                                                    │
│ LIBRARY      │                                                    │
│  • Profiles  │                                                    │
│ footer       ├────────────────────────────────────────────────────┤
│              │ ● operation status                  Readback verified│
└──────────────┴────────────────────────────────────────────────────┘
```

- Sidebar is fixed 248 px, white, right hairline. Active nav item: `ACCENT_SURFACE`
  background, `ACCENT` text, semibold, cobalt dot; inactive: plain text with a muted dot.
- Shell owns the page header (title + one-line description + status chips + Rescan + Sync).
  Pages must NOT render their own page title, Rescan, or Sync buttons.
- The workspace scroll container (`#page-scroll`) is the only vertical scroller. The
  `min_h(px(0.))` on the workspace column and scroll container is mandatory — removing it
  breaks scrolling.
- The footer bar shows operation status (`control_message`) and a fixed "Readback verified"
  label; pages must not duplicate operation status text in their body (inline pending
  hints for a section are fine only when they add context not present in the footer).

## Shared components (`src/ui/components.rs`)

Reuse these — do not invent parallel variants.

| Helper | Use |
|---|---|
| `Dashboard::card()` | Padded white card (`p_5`, `rounded_2xl`, border, `shadow_xs`, col, `gap_4`). Standard container for a task/section. |
| `Dashboard::surface()` | Same card without padding — use for lists or custom padding. |
| `Dashboard::card_header(title, hint, right)` | Card title + muted hint + optional right-side control element. |
| `Dashboard::stat_card(label, value, detail, accent)` | Hero metric tile (Overview only) with a small status dot. |
| `Dashboard::pill_button((id, n), label, selected, on_click, cx)` | Selectable option chip / segmented choice. Selected = cobalt tint + border + text. |
| `Dashboard::primary_button((id, n), label, on_click, cx)` | The one main write/commit action on a page (near-black). Max 1–2 visible per view. |
| `Dashboard::secondary_button(...)` | Neutral toolbar/utility action. |
| `Dashboard::danger_button(...)` | Destructive action (delete, remove, restore defaults). |
| `Dashboard::status_chip(label, fg, bg)` | Small status/label chip. |
| `Dashboard::notice(text, fg, bg)` | Full-width inline notice/banner (amber caution, etc). |
| `Dashboard::hairline()` | 1 px divider. |
| `Dashboard::section_label(text)` | 12 px muted semibold label above a control group. |
| `Dashboard::render_physical_keyboard(prefix, mode, layer, on_key_click, cx)` | Dark 82-key G75 Pro canvas with live bindings, macros, and LED bars. |
| `Dashboard::run_control_action(...)` | Every hardware write. Shows pending/result in the footer and re-syncs the snapshot. |

Hardware actions, HID framing, offsets, slot order, and rollback logic are owned by
`src/services/**` and `src/protocol/**`. Never change protocol behavior in UI work.

## Page patterns

Every page returns a single root `div().flex().flex_col().gap_5().w_full()` (full width)
whose children are `Dashboard::card()` sections. Use `.flex_wrap()` with `.min_w(px(…))`
for side-by-side columns so narrow windows stack instead of clipping. Never use fixed
widths wider than ~520 px without a `min_w` fallback.

- **Device (`overview.rs`)**: hero identity card (product, transport, battery bar,
  permission/usage facts, primary quick actions), a row of 3 `stat_card`s (active effect,
  polling rate, battery / connection), and a compact "current settings" card with label/value
  rows + shortcuts into Lighting / Keys / Macros. No full keyboard canvas here.
- **Key Mapping (`keys.rs`)**: compact toolbar card with layer segmented control
  (Default / Fn / Fn2) and Mac modifier presets; the dark keyboard canvas; a two-column
  inspector (selected key summary + reset on one side, categorized action chooser on the
  other) using a segmented category row and an option grid of `pill_button`s. Show the
  Mac-mode caution notice (`Dashboard::notice`) when `snapshot.mac_mode_active` is true.
- **Lighting (`lighting.rs`)**: effect chooser grid of uniform preview tiles (selected tile
  = cobalt border + tint + check dot); a controls card with brightness (`1–9` levels on G75
  Pro; `0–100%` presets on unverified schema-derived models),
  speed (5 steps), color mode and effect color swatches; a **Music Sync** card (wired-only
  warning when no USB-C keyboard is connected, status chip, Style / Sensitivity /
  Brightness pill groups, Start/Stop control, live frame counter + input level/peak bar,
  and a status notice); then a per-key card with brush swatches,
  paint-on-click toggle, Paint selected / Fill all / Clear all actions, and the keyboard
  canvas. Only show effect color when the effect supports it. Music Sync is wired USB-C
  only; do not offer it over wireless/Bluetooth.
- **Macros (`macros.rs`)**: two-column workspace — left: macro list cards (name, step count,
  delay, sequence summary, Copy/Remove), right: selected macro editor (name, default delay
  presets, step list with per-step delay/remove, add-key step controls) plus an assignment
  card (click a physical key on the canvas to pick the trigger, playback mode, Save &
  Assign, plus Reset Key to Default when the selected key is bound to a macro). Make the
  selected macro and target key unmistakable.
- **Performance (`performance.rs`)**: grouped cards ("Device response", "Keyboard
  behavior", "Wireless") with rows: label + hint on the left, segmented `pill_button`s on
  the right, hairline separators. Maintenance card at the bottom with sleep summary and
  two-step factory key restore (armed state uses `danger_button`, cancel uses
  `secondary_button`).
- **Profiles (`profiles.rs`)**: header action card with "Save current keyboard state" primary
  action; profile list where each row is a card with name, metadata chips (effect, brightness,
  polling, latency, OS mode), and Apply / Duplicate / Delete actions; destructive delete must
  be confirmed (two-step arm/cancel) and empty state should be a calm, helpful card.

## Interaction and hardware truth

- Every control must visibly distinguish selected, hover, disabled, pending, success, and
  failure states.
- A successful write is not complete until readback confirms it. Displayed values always come
  from the latest verified `device_state` snapshot.
- Label local-only edits (macro/profile drafts in `LocalLibrary`) separately from writes to
  the keyboard.
- Do not send HID work from the render thread. All writes go through `run_control_action`.
- Music Sync owns the wired keyboard transaction while active or restoring. Guard
  competing hardware actions with `Dashboard::music_sync_active()` /
  `guard_music_sync_action(cx)`, show the shell status chip/footer priority while
  streaming or restoring, and never trigger a rescan/sync that overwrites the live
  streaming state until the session has restored and verified originals.
- Give repeated list items stable, unique GPUI IDs (`(prefix, index)` tuples).

## GPUI conventions

- One page per file in `src/ui/pages/`; shared palette in `src/ui/theme.rs`; shared shell in
  `src/ui/mod.rs`; reusable helpers in `src/ui/components.rs`.
- `div()` is flex by default with `flex_col`; use `.flex()` for rows, `.flex_wrap()`,
  `.min_w(px(0.))` for truncation, and `.id(...)` on every clickable or scrollable element.
- `AnyElement` is produced by `.into_any_element()`.
- Do not add new crate dependencies without checking `Cargo.toml`.
- Keep `cargo check` clean of new warnings.
