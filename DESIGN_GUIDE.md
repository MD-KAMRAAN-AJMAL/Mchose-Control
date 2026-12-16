# MCHOSE Control — interface guide

This guide describes the visual and interaction system for the Rust/GPUI G75 Pro configurator. Keep it current when changing the application shell or a feature page.

## Direction

Use a calm, device-first control surface. The reference is the Linux MCHOSE configurator family: OpenMHub's compact feature navigation and lighting controls, and MCHOSE-HUB's native device page with clear label/value rows. Rebuild those patterns in GPUI; do not copy their source code or product images. The exact G75 Pro controls and verified protocol remain our own.

References:

- [OpenMHub](https://github.com/brayanspagnol/OpenMHub) — feature navigation, profile rail, lighting effect chooser, clear blue selection.
- [MCHOSE-HUB for Linux](https://github.com/ddmt0000/MCHOSE-HUB) — native keyboard settings, straightforward information rows, and focused device pages.

## Visual rules

- Light, neutral workspace: pale gray app canvas, white work surfaces, charcoal text, one saturated blue action color.
- Green, amber, and red indicate connection, caution, and failure only. Never use color as the only status cue.
- Avoid dashboard KPI grids, decorative gradients, oversized hero cards, repeated pill controls, and empty marketing copy. Show the setting and its value in the same row or control group.
- Use one compact app header, one horizontal feature navigation row, and one page title/description. Do not repeat global device telemetry on every page.
- Prefer flat sections and thin separators. Use cards only when they contain a coherent task or editor; keep corner radii restrained and consistent.
- Use text labels with controls. Avoid emoji and decorative glyphs as primary icons.
- Keep the interactive keyboard prominent only on Key Mapping, Custom Lighting, and Macro assignment pages.

## Tokens

All UI color values belong in `src/ui/theme.rs`.

| Token | Role |
|---|---|
| `BG` | App canvas, `#E9EBF0` |
| `SIDEBAR_BG` | Quiet chrome, `#F4F5F8` |
| `PANEL` | Main work surface, `#FFFFFF` |
| `PANEL_2` | Secondary control fill, `#F0F2F6` |
| `PANEL_HOVER` | Hover state, `#E5E9F1` |
| `TEXT` | Main text, `#17191E` |
| `MUTED` | Secondary text, `#656B76` |
| `BORDER` | Dividers and outlines, `#D7DBE3` |
| `ACCENT` / `ACCENT_BRIGHT` | Primary blue, `#0757DF` |
| `ACCENT_SURFACE` | Selected blue tint, `#E7EFFF` |
| `GREEN`, `AMBER`, `RED` | Semantic status only |

Use a 4/8 px spacing rhythm. Standard controls should be at least 36 px tall with visible hover and selected states. Keep body copy readable and maintain strong text contrast on both normal and selected surfaces.

## Application structure

1. **App header** — MCHOSE Control identity on the left; connection and keyboard mode on the right; no extra decoration.
2. **Feature navigation** — Device, Keys, Lighting, Macros, Performance, Profiles. Active page uses a pale blue surface and blue text; inactive pages stay neutral.
3. **Page header** — title, a single short description, and page-specific actions such as Rescan or Sync.
4. **Page workspace** — feature controls only. Live values belong on Device and their owning feature page, not as a global repeated panel.
5. **Status footer** — concise operation result; include errors and readback status here.

At narrower window widths, let navigation wrap or scroll, and let settings stack naturally. Avoid fixed-width content that creates horizontal clipping.

## Page patterns

- **Device:** Device identity and transport at the top; show device facts and current settings as compact, aligned label/value rows. Use one section for identity and one for current state. Keep sync/rescan in the page header.
- **Keys:** Layer selector, physical keyboard, then a categorized action chooser for the selected key. Explain when a layer or OS mode affects whether a binding can execute.
- **Lighting:** Effect tiles use consistent dimensions and simple effect previews. Put brightness, speed, color mode, and color controls in labeled groups below. Only show the keyboard painter for Custom/per-key RGB.
- **Macros:** Macro list and editor are the main workspace. Keep sequence editing and assignment target visible together; make the selected physical key and execution mode explicit before writing.
- **Performance:** Group polling, latency, OS mode, lock, and sleep controls into labeled rows or small related sections. Show the live value and clear write status.
- **Profiles:** Use a compact list of named local profiles with their key settings and clear Apply, Duplicate, and Delete actions. Confirm destructive actions.

## Interaction and hardware truth

- Every control must visibly distinguish selected, disabled, pending, success, and failure states.
- Disable conflicting writes while a hardware operation is pending and show progress in the footer.
- A successful write is not complete until readback confirms the device state. Keep the displayed value tied to the latest verified snapshot.
- Label local-only edits separately from changes saved to the keyboard.
- Preserve keyboard navigation and visible focus. Do not make critical functions hover-only.
- Do not send HID work from the render thread. Reuse the background-action and verified-readback paths in `src/ui/components.rs` and the services layer.

## GPUI conventions

- Keep each page in `src/ui/pages/` and shared palette values in `src/ui/theme.rs`.
- Reuse `pill_button`, `primary_button`, and the physical keyboard renderer where their semantics fit; avoid adding a new visual variant for a one-off page.
- Give controls in repeated lists stable, unique GPUI IDs.
- Keep event handlers focused on state changes and call the existing verified hardware actions for device writes.
- Never change HID framing, offsets, slot order, or rollback behavior as part of visual work.
