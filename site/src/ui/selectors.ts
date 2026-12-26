import type { DiagnosticsSnapshot } from '../lib/diagnostics';
import type { UiState } from './types';

export function hasSnapshotData(snapshot: DiagnosticsSnapshot): boolean {
  return (
    snapshot.battery !== null ||
    snapshot.performance !== null ||
    snapshot.lightingColors.length > 0 ||
    snapshot.macro !== null ||
    snapshot.rgb !== null ||
    snapshot.keyLayers.some((layer) => layer !== null)
  );
}

export function formatPercent(raw: number): string {
  return `${Math.min(100, Math.max(0, raw))}%`;
}

export function removeTrailingSlash(value: string): string {
  return value.replace(/\/+$/, '');
}

export interface BatterySummary {
  pct: number;
  low: boolean;
  full: boolean;
  charging: boolean;
  label: string;
  short: string;
}

export function batterySummary(state: UiState): BatterySummary | null {
  const battery = state.snapshot.battery;
  if (!battery) return null;
  const pct = Math.min(100, Math.max(0, battery.rawPercent));
  const full = battery.full;
  const charging = battery.charging && !full;
  const low = pct <= 15 && !charging && !full;
  let label: string;
  if (full) label = 'Fully charged';
  else if (charging) label = 'Charging';
  else if (low) label = 'Low battery';
  else label = 'Remaining charge';
  const short = full ? `${pct}% · Full` : charging ? `${pct}% · Charging` : `${pct}%`;
  return { pct, low, full, charging, label, short };
}

/** Mirrors `Dashboard::battery_link_summary` for the active transport. */
export function batteryLinkSummary(state: UiState): string | null {
  if (!state.transport) return null;
  if (state.transport === 'wired') return 'USB-C wired';
  const battery = state.snapshot.battery;
  if (!battery) return '2.4 GHz';
  return `2.4 GHz · ${batterySummary(state)!.short}`;
}

export type ChipTone = 'green' | 'amber' | 'accent' | 'muted' | 'red';

export function connectionChip(state: UiState): { label: string; tone: ChipTone } {
  if (!state.device) return { label: 'Not connected', tone: 'muted' };
  if (state.connection === 'connecting') return { label: 'Connecting', tone: 'accent' };
  if (state.connection === 'syncing') return { label: 'Reading…', tone: 'accent' };
  if (state.controlStatus === 'error' && !hasSnapshotData(state.snapshot)) {
    return { label: "Couldn't read keyboard", tone: 'amber' };
  }
  if (!hasSnapshotData(state.snapshot)) return { label: 'Connected', tone: 'accent' };
  if (state.transport === 'wired') return { label: 'USB-C wired', tone: 'green' };
  return { label: batteryLinkSummary(state) ?? '2.4 GHz', tone: 'green' };
}

export function modeChip(state: UiState): { label: string; tone: ChipTone } | null {
  const perf = state.snapshot.performance;
  if (!perf) return null;
  return perf.macModeActive
    ? { label: 'Mac mode', tone: 'amber' }
    : { label: 'Windows / Custom', tone: 'green' };
}

export function connectionLabel(state: UiState): string {
  if (state.transport === 'receiver') return '2.4 GHz receiver';
  if (state.transport === 'wired') return 'USB-C wired';
  return state.deviceLabel ?? 'Not connected';
}

export function osModeLabel(macActive: boolean): string {
  return macActive ? 'Mac mode' : 'Windows / Custom';
}

export function osModeShort(macActive: boolean): string {
  return macActive ? 'Mac' : 'Windows';
}

export function sleepLabel(raw: number): string {
  return raw === 0 ? 'Never' : `${Math.floor(raw / 2)} min`;
}

export function sleepMinutesLabel(raw: number): string {
  if (raw === 0) return 'Never';
  return `${Math.floor(raw / 2)} min`;
}

export function activeLayer(state: UiState) {
  return state.snapshot.keyLayers[state.selectedLayer] ?? null;
}

export function selectedPhysicalKey(state: UiState) {
  const layout = state.model.model.layout;
  return (
    layout.find((key) => key.slot === state.selectedKeySlot) ??
    layout.find((key) => key.slot === 9) ??
    layout[0] ??
    null
  );
}

export function selectedLedKey(state: UiState) {
  const layout = state.model.model.layout;
  return (
    layout.find((key) => key.slot === state.selectedLedSlot) ??
    layout.find((key) => key.slot === 9) ??
    layout[0] ??
    null
  );
}

export function formatElapsed(ms: number): string {
  if (ms < 1000) return 'under a second';
  const seconds = ms / 1000;
  return seconds === 1 ? '1 second' : `${seconds.toFixed(1)} seconds`;
}

export interface SidebarSummary {
  dotTone: 'green' | 'amber' | 'muted';
  link: string;
  mode: string;
  modeTone: 'amber' | 'muted';
}

export function sidebarSummary(state: UiState): SidebarSummary {
  if (!state.device || !state.transport) {
    return { dotTone: 'muted', link: 'Not connected', mode: '—', modeTone: 'muted' };
  }
  const perf = state.snapshot.performance;
  const mac = perf?.macModeActive === true;
  const link =
    state.transport === 'wired'
      ? hasSnapshotData(state.snapshot)
        ? 'USB-C wired'
        : 'Connected'
      : hasSnapshotData(state.snapshot)
        ? (batteryLinkSummary(state) ?? '2.4 GHz')
        : '2.4 GHz · reading';
  const mode = perf ? osModeShort(mac) : '—';
  const dotTone =
    state.controlStatus === 'error' && !hasSnapshotData(state.snapshot) ? 'amber' : 'green';
  return { dotTone, link, mode, modeTone: mac ? 'amber' : 'muted' };
}

export interface FooterSummary {
  dotTone: 'green' | 'amber' | 'red' | 'accent' | 'muted';
  badge: string;
  badgeTone: 'green' | 'amber' | 'red' | 'accent' | 'muted';
}

export function footerSummary(state: UiState): FooterSummary {
  if (
    state.connection === 'connecting' ||
    state.connection === 'syncing' ||
    state.lightingSwitching ||
    state.lightingTest?.phase === 'restoring' ||
    state.lightingShareState === 'submitting' ||
    state.shareState === 'submitting'
  ) {
    return { dotTone: 'accent', badge: 'In progress', badgeTone: 'accent' };
  }
  switch (state.controlStatus) {
    case 'ok':
      return { dotTone: 'green', badge: 'All good', badgeTone: 'green' };
    case 'warning':
      return { dotTone: 'amber', badge: 'Some things missing', badgeTone: 'amber' };
    case 'error':
      return { dotTone: 'red', badge: 'Try again', badgeTone: 'red' };
    case 'busy':
      return { dotTone: 'accent', badge: 'In progress', badgeTone: 'accent' };
    default:
      return {
        dotTone: state.device ? 'green' : 'muted',
        badge: 'Ready',
        badgeTone: 'muted',
      };
  }
}
