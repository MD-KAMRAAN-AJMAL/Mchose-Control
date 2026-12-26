import { formatBrightnessCompact } from '../../lib/models';
import {
  button,
  card,
  cardHeader,
  escapeHtml,
  navButton,
  notice,
  statCard,
} from '../components';
import { logoUrl } from '../assets';
import {
  batterySummary,
  connectionLabel,
  hasSnapshotData,
  osModeLabel,
  selectedPhysicalKey,
  sidebarSummary,
  sleepMinutesLabel,
} from '../selectors';
import type { UiState } from '../types';

function overviewPill(label: string, tone: 'green' | 'muted' | 'amber' | 'accent'): string {
  return `<span class="overview-pill overview-pill-${tone}"><span class="dot"></span>${escapeHtml(label)}</span>`;
}

function batteryBar(percent: number, tone: 'green' | 'amber'): string {
  const pct = Math.min(100, Math.max(1, percent));
  return `<div class="battery-bar" role="presentation"><div class="battery-bar-fill${tone === 'amber' ? ' amber' : ''}" style="width:${pct}%"></div></div>`;
}

function batteryPanel(state: UiState): string {
  const syncing = state.connection === 'syncing' || state.connection === 'connecting';
  const failed = state.controlStatus === 'error';
  let eyebrow = 'BATTERY';
  let value = '—';
  let valueClass = 'battery-value muted';
  let bar = batteryBar(0, 'green');
  let caption = 'Read keyboard to see the battery level';
  let captionClass = 'battery-caption';

  if (state.transport === 'wired' && hasSnapshotData(state.snapshot)) {
    eyebrow = 'POWER';
    value = 'USB-C';
    valueClass = 'battery-value';
    bar = batteryBar(100, 'green');
    caption = 'USB power';
  } else if (state.transport === 'receiver' && state.snapshot.battery) {
    const summary = batterySummary(state)!;
    value = `${summary.pct}%`;
    valueClass = 'battery-value';
    bar = batteryBar(summary.pct, summary.low ? 'amber' : 'green');
    caption = summary.label;
    captionClass = summary.low ? 'battery-caption amber' : 'battery-caption';
  } else if (syncing) {
    caption = 'Reading battery level…';
    captionClass = 'battery-caption accent';
  } else if (failed) {
    caption = "Couldn't read the battery level";
    captionClass = 'battery-caption amber';
  }

  return `<div class="battery-panel">
    <div class="battery-eyebrow">${eyebrow}</div>
    <div class="${valueClass}">${escapeHtml(value)}</div>
    ${bar}
    <div class="${captionClass}">${escapeHtml(caption)}</div>
  </div>`;
}

function emptyConnectCard(state: UiState): string {
  const webHidWarning = state.webHidUnavailable
    ? notice(state.webHidUnavailable, 'amber')
    : '';
  const errorNotice =
    state.controlStatus === 'error' && state.message ? notice(state.message, 'red') : '';
  return card(
    `<div class="connect-row">
      <div class="brand-tile" aria-hidden="true">MCHOSE</div>
      <div class="connect-body">
        <div class="row wrap align-center gap-2">
          <div class="connect-title">No keyboard connected</div>
          ${overviewPill('Disconnected', 'muted')}
        </div>
        <div class="muted-text">
          Connect a MCHOSE keyboard with its 2.4 GHz receiver or a USB-C cable, then allow this page to access it.
          Bluetooth isn't supported in the browser.
        </div>
        <div class="actions-row">
          ${button('Connect keyboard', 'connect', 'primary', '', state.webHidUnavailable !== null)}
          ${navButton('Open report', 'report', 'secondary')}
        </div>
        ${webHidWarning}
        ${errorNotice}
      </div>
    </div>`,
  );
}

function offlineLinksCard(): string {
  return card(
    `${cardHeader('Available without a keyboard', 'You can look around the key map, lighting, and report pages before connecting.')}
    <div class="actions-row">
      ${navButton('See the key map', 'keys', 'secondary')}
      ${navButton('View lighting', 'lighting', 'secondary')}
      ${navButton('Open report', 'report', 'secondary')}
    </div>`,
  );
}

function connectedOverview(state: UiState): string {
  const model = state.model;
  const modelSpec = model.model;
  const perf = state.snapshot.performance;
  const syncing = state.connection === 'syncing' || state.connection === 'connecting';
  const summary = sidebarSummary(state);

  const hero = card(
    `<div class="hero-row">
      <div class="hero-main">
        <div class="hero-identity">
          <div class="row wrap align-center gap-2">
            <div class="hero-title">MCHOSE ${escapeHtml(modelSpec.displayName)}</div>
            ${overviewPill('Connected', 'green')}
          </div>
          <div class="hero-subtitle">${escapeHtml(connectionLabel(state))}</div>
        </div>
        <div class="actions-row">
          ${button('Lighting', 'navigate', 'primary', 'data-page="lighting"')}
          ${button('Key mapping', 'navigate', 'secondary', 'data-page="keys"')}
          ${button('Macros', 'navigate', 'secondary', 'data-page="macros"')}
        </div>
      </div>
      ${batteryPanel(state)}
    </div>`,
  );

  const notes: string[] = [];
  if (!modelSpec.verified) {
    notes.push(
      notice(
        `${modelSpec.displayName} has not been tested with this tool on a real keyboard yet. ` +
          'Its key layout and settings come from reference information, so some values may be wrong. ' +
          'Only the G75 Pro has been tested on real hardware.',
        'amber',
      ),
    );
  }
  if (state.probes.length > 0 && !model.detected) {
    notes.push(
      notice(
        model.detection === 'fallback'
          ? "We couldn't confirm which keyboard model this is, so the G75 Pro layout is shown as a guess. Values may not match your keyboard."
          : "We couldn't confirm which keyboard model this is. Values may not match your keyboard.",
        'amber',
      ),
    );
  }
  if (state.controlStatus === 'error' && state.message && !syncing) {
    notes.push(notice(state.message, 'red'));
  }
  if (state.controlStatus === 'warning' && state.message && !syncing) {
    notes.push(notice(state.message, 'amber'));
  }

  let summaryHtml = '';
  if (perf) {
    const macActive = perf.macModeActive;
    summaryHtml = `<div class="stat-row">
      ${statCard(
        'Lighting',
        perf.effectName,
        perf.isCustom
          ? `Brightness ${formatBrightnessCompact(modelSpec, perf.brightness)} · Key colors`
          : `Brightness ${formatBrightnessCompact(modelSpec, perf.brightness)} · ${
              perf.lightingMulticolor ? 'Multi-color' : 'Single color'
            } · Speed ${perf.lightingSpeed + 1}`,
        'var(--accent)',
      )}
      ${statCard('Polling rate', perf.pollingRate, `Response speed: ${perf.latency}`, 'var(--accent)')}
      ${statCard(
        'Keyboard mode',
        osModeLabel(macActive),
        `Sleep after · ${sleepMinutesLabel(perf.sleepRaw)}`,
        macActive ? 'var(--amber)' : 'var(--green)',
      )}
    </div>`;
  } else {
    let line = 'Choose Read keyboard to see your live settings.';
    let tone = 'muted';
    if (syncing) {
      line = 'Reading keyboard settings…';
      tone = 'accent';
    } else if (state.controlStatus === 'error') {
      line = "Couldn't read keyboard settings. Wake the keyboard and choose Read keyboard to try again.";
      tone = 'amber';
    } else if (state.probes.length > 0) {
      line = "Some settings couldn't be read. Open the Report page for details.";
      tone = 'amber';
    }
    summaryHtml = `<div class="surface status-line"><span class="dot ${tone}"></span><span>${escapeHtml(line)}</span></div>`;
  }

  void summary;
  return `${hero}${notes.join('')}${summaryHtml}`;
}

export function renderOverview(state: UiState): string {
  if (!state.device) {
    const connect = emptyConnectCard(state);
    const links = offlineLinksCard();
    const key = selectedPhysicalKey(state);
    void key;
    const logo = logoUrl();
    void logo;
    return `${connect}${links}`;
  }
  return connectedOverview(state);
}
