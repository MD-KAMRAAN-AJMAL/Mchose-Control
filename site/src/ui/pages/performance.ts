import { formatSleep } from '../../lib/models';
import {
  card,
  cardHeader,
  hairline,
  staticButton,
  staticPill,
  statusChip,
} from '../components';
import { osModeLabel } from '../selectors';
import type { UiState } from '../types';

function settingRow(title: string, hint: string, controls: string): string {
  return `<div class="setting-row">
    <div class="setting-copy">
      <div class="setting-title">${title}</div>
      <div class="setting-hint">${hint}</div>
    </div>
    <div class="setting-controls">${controls}</div>
  </div>`;
}

function pillOptions(options: ReadonlyArray<{ label: string; selected: boolean }>): string {
  return options.map((option) => staticPill(option.label, option.selected)).join('');
}

const SLEEP_OPTIONS: ReadonlyArray<{ label: string; raw: number }> = [
  { label: 'Never', raw: 0 },
  { label: '1 min', raw: 2 },
  { label: '2 min', raw: 4 },
  { label: '3 min', raw: 6 },
  { label: '5 min', raw: 10 },
  { label: '10 min', raw: 20 },
  { label: '15 min', raw: 30 },
  { label: '20 min', raw: 40 },
  { label: '30 min', raw: 60 },
];

export function renderPerformance(state: UiState): string {
  const model = state.model.model;
  const perf = state.snapshot.performance;
  const macActive = perf?.macModeActive === true;
  const sleepText = perf ? formatSleep(perf.sleepRaw) : '—';

  const pollingOptions =
    model.perfPolling !== null
      ? [
          { label: '250 Hz', value: '250 Hz' },
          { label: '500 Hz', value: '500 Hz' },
          { label: '1000 Hz', value: '1000 Hz' },
        ].map((entry) => ({ label: entry.label, selected: perf?.pollingRate === entry.value }))
      : [];

  const latencyOptions = [
    { label: 'Speed', selected: perf?.latencyMode === 0 },
    ...(model.supportsLatencyOne ? [{ label: 'Low latency', selected: perf?.latencyMode === 1 }] : []),
    { label: 'Standard', selected: perf && perf.latencyMode === 2 ? true : false },
  ];

  const deviceResponseCard = card(
    `${cardHeader(
      'Device response',
      'Polling rate and response mode',
      statusChip(perf ? `${perf.pollingRate} · ${perf.latency}` : 'Not synced', 'muted'),
    )}
    <div class="settings-card">
      ${settingRow(
        'Polling rate',
        'Report frequency',
        model.perfPolling !== null
          ? pillOptions(pollingOptions)
          : '<span class="small-note">This model does not expose a polling-rate selector.</span>',
      )}
      ${hairline()}
      ${settingRow(
        'Latency',
        model.supportsLatencyOne
          ? 'Speed (low latency), low-latency mode, or Standard'
          : 'Speed (low latency) or Standard',
        pillOptions(latencyOptions),
      )}
    </div>`,
  );

  const keyboardBehaviorCard = card(
    `${cardHeader(
      'Keyboard behavior',
      'OS mode and Windows key handling',
      statusChip(perf ? osModeLabel(macActive) : 'Not synced', 'muted'),
    )}
    <div class="settings-card">
      ${settingRow(
        'Operating mode',
        'Mac layout or remappable Windows / Custom mode',
        pillOptions([
          { label: 'Windows / Custom', selected: perf !== null && !macActive },
          { label: 'Mac mode', selected: perf !== null && macActive },
        ]),
      )}
      ${hairline()}
      ${settingRow(
        'Windows key',
        'Lock the Windows key',
        pillOptions([
          { label: 'Unlocked', selected: perf?.winKeyLocked === false },
          { label: 'Locked', selected: perf?.winKeyLocked === true },
        ]),
      )}
    </div>`,
  );

  const wirelessCard = card(
    `${cardHeader(
      'Wireless',
      'Power saving for wireless use',
      statusChip(`Sleep · ${sleepText}`, 'muted'),
    )}
    <div class="settings-card">
      ${settingRow(
        'Sleep after',
        'Idle time before sleep',
        pillOptions(SLEEP_OPTIONS.map((entry) => ({ label: entry.label, selected: perf?.sleepRaw === entry.raw }))),
      )}
    </div>
    <div class="small-note">Applies on the 2.4 GHz receiver. USB-C keeps the keyboard awake.</div>`,
  );

  const maintenanceCard = card(
    `${cardHeader(
      'Maintenance',
      'Factory restore for the Default Layer',
      statusChip('Layer 0', 'muted'),
    )}
    <div class="maintenance-row">
      <div class="summary-inset">
        <div class="summary-cell">
          <div class="summary-label">Sleep timeout</div>
          <div class="summary-value">${sleepText}</div>
        </div>
        <div class="summary-cell">
          <div class="summary-label">Restore target</div>
          <div class="summary-value">Default Layer</div>
        </div>
      </div>
      <div class="maintenance-action">
        ${staticButton('Restore default key mapping', 'secondary')}
        <div class="maintenance-note">You'll be asked to confirm before anything changes.</div>
      </div>
    </div>
    <div class="maintenance-foot">
      <div class="maintenance-note">Restores the original Default Layer layout. Fn layers, lighting, and profiles are untouched.</div>
      <div class="maintenance-note">Read-only browser preview: restoring is disabled here. Use the desktop app to change keyboard settings.</div>
    </div>`,
  );

  return `<div class="perf-grid">${deviceResponseCard}${keyboardBehaviorCard}</div>${wirelessCard}${maintenanceCard}`;
}
