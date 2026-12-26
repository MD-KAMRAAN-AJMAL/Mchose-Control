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
      'How quickly the keyboard responds',
      statusChip(perf ? `${perf.pollingRate} · ${perf.latency}` : 'Not read yet', 'muted'),
    )}
    <div class="settings-card">
      ${settingRow(
        'Polling rate',
        'How often the keyboard updates the computer',
        model.perfPolling !== null
          ? pillOptions(pollingOptions)
          : '<span class="small-note">This keyboard does not have a polling-rate choice.</span>',
      )}
      ${hairline()}
      ${settingRow(
        'Response speed',
        model.supportsLatencyOne
          ? 'Speed, low latency, or Standard'
          : 'Speed for the quickest response, or Standard',
        pillOptions(latencyOptions),
      )}
    </div>`,
  );

  const keyboardBehaviorCard = card(
    `${cardHeader(
      'Keyboard behavior',
      'Windows / Mac layout and Windows key lock',
      statusChip(perf ? osModeLabel(macActive) : 'Not read yet', 'muted'),
    )}
    <div class="settings-card">
      ${settingRow(
        'Operating mode',
        'Use the Mac layout or the Windows / Custom layout',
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
      'Battery saving when using the 2.4 GHz receiver',
      statusChip(`Sleep after ${sleepText}`, 'muted'),
    )}
    <div class="settings-card">
      ${settingRow(
        'Sleep after',
        'How long the keyboard waits before sleeping',
        pillOptions(SLEEP_OPTIONS.map((entry) => ({ label: entry.label, selected: perf?.sleepRaw === entry.raw }))),
      )}
    </div>
    <div class="small-note">Applies when using the 2.4 GHz receiver. A USB-C cable keeps the keyboard awake.</div>`,
  );

  const maintenanceCard = card(
    `${cardHeader(
      'Maintenance',
      'Restore the original default keys',
      statusChip('Default keys', 'muted'),
    )}
    <div class="maintenance-row">
      <div class="summary-inset">
        <div class="summary-cell">
          <div class="summary-label">Sleep timeout</div>
          <div class="summary-value">${sleepText}</div>
        </div>
        <div class="summary-cell">
          <div class="summary-label">What gets reset</div>
          <div class="summary-value">Default keys</div>
        </div>
      </div>
      <div class="maintenance-action">
        ${staticButton('Restore default keys', 'secondary')}
        <div class="maintenance-note">You'll be asked to confirm before anything changes.</div>
      </div>
    </div>
    <div class="maintenance-foot">
      <div class="maintenance-note">Puts the main keys back to their original actions. Fn keys, lighting, and saved setups are left alone.</div>
      <div class="maintenance-note">Read-only preview: restoring keys is only available in the desktop app.</div>
    </div>`,
  );

  return `<div class="perf-grid">${deviceResponseCard}${keyboardBehaviorCard}</div>${wirelessCard}${maintenanceCard}`;
}
