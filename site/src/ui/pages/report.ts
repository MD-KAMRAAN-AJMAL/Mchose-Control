import { SITE_VERSION, type SharedProbeResult } from '../../../shared/report';
import {
  REPORT_COLLECTED_FIELDS,
  REPORT_NOT_COLLECTED,
  isSharedReportTooLarge,
} from '../../lib/diagnostics';
import { effectLabel, formatSleep } from '../../lib/models';
import { configuredEndpoint } from '../../lib/share';
import { latestReleaseUrl, repositoryUrl } from '../assets';
import {
  button,
  card,
  cardHeader,
  escapeHtml,
  notice,
  probeLabel,
  statusChip,
} from '../components';
import { batterySummary, formatElapsed, hasSnapshotData } from '../selectors';
import type { UiState } from '../types';

function detectionLabel(detection: string): string {
  switch (detection) {
    case 'wireless-signature':
      return "Matched from the keyboard's wireless ID";
    case 'product-string':
      return 'Matched from the USB device name';
    default:
      return 'Showing G75 Pro as a guess';
  }
}

function probeStateLabel(status: SharedProbeResult['status']): string {
  switch (status) {
    case 'pass':
      return 'Read';
    case 'fail':
      return "Couldn't read";
    default:
      return 'Skipped';
  }
}

function probeDetail(probe: SharedProbeResult): string {
  if (probe.status === 'pass') return `Read in ${formatElapsed(probe.elapsedMs)}`;
  if (probe.status === 'fail') return "Didn't finish";
  return 'Not checked';
}

function probeListHtml(state: UiState): string {
  const rows = state.probes.map((probe) => {
    const detail = probeDetail(probe);
    return `<div class="probe-row ${probe.status}">
      <span class="probe-dot" aria-hidden="true"></span>
      <span class="probe-name">${escapeHtml(probeLabel(probe.id))}</span>
      <span class="probe-state">${probeStateLabel(probe.status)}</span>
      <span class="probe-detail">${escapeHtml(detail)}</span>
    </div>`;
  });

  if (state.activeProbe && !state.probes.some((probe) => probe.id === state.activeProbe)) {
    rows.push(`<div class="probe-row pending">
      <span class="probe-dot" aria-hidden="true"></span>
      <span class="probe-name">${escapeHtml(probeLabel(state.activeProbe))}</span>
      <span class="probe-state">Reading…</span>
      <span class="probe-detail">Waiting for the keyboard</span>
    </div>`);
  }

  if (rows.length === 0) {
    return `<div class="inline-panel">
      <div class="panel-title strong">Nothing read yet</div>
      <div class="panel-hint">${
        state.device
          ? 'Choose Read keyboard to check your keyboard. Each part appears here as it is read.'
          : 'Choose Connect keyboard, allow access to a USB-C or 2.4 GHz keyboard, then choose Read keyboard. This page only reads your keyboard and never changes settings.'
      }</div>
    </div>`;
  }
  return `<div class="probe-list">${rows.join('')}</div>`;
}

function summaryCells(state: UiState): string[] {
  const model = state.model.model;
  const perf = state.snapshot.performance;
  const battery = batterySummary(state);
  const layers = state.snapshot.keyLayers;
  const rgb = state.snapshot.rgb;
  const macro = state.snapshot.macro;
  const synced = hasSnapshotData(state.snapshot);

  const cells: Array<{ label: string; value: string; detail: string }> = [];

  cells.push({
    label: 'Model',
    value: `MCHOSE ${model.displayName}`,
    detail: `${model.verified ? 'Tested on a real G75 Pro' : 'Not tested with this tool yet'} · ${
      state.device ? detectionLabel(state.model.detection) : 'Model is checked when you read the keyboard'
    }`,
  });

  const transport =
    state.transport === 'wired'
      ? 'USB-C wired'
      : state.transport === 'receiver'
        ? '2.4 GHz receiver'
        : 'Not connected';
  cells.push({
    label: 'Connection',
    value: transport,
    detail:
      state.transport === 'wired'
        ? 'Connected with a USB-C cable'
        : state.transport === 'receiver'
          ? 'Connected with the 2.4 GHz receiver'
          : 'No keyboard connected',
  });

  cells.push({
    label: 'Lighting effect',
    value: perf ? perf.effectName : '—',
    detail: perf
      ? perf.isCustom
        ? `Brightness ${perf.brightnessLabel} · Key colors`
        : `Brightness ${perf.brightnessLabel} · ${perf.lightingMulticolor ? 'Multi-color' : 'Single color'} · Speed ${perf.lightingSpeed + 1}`
      : synced
        ? "Couldn't be read"
        : 'Read the keyboard to see this',
  });

  cells.push({
    label: 'Response speed',
    value: perf ? perf.pollingRate : '—',
    detail: perf ? `Response setting: ${perf.latency}` : 'Read the keyboard to see this',
  });

  let batteryValue = '—';
  let batteryDetail = 'Read the keyboard to see this';
  if (state.transport === 'wired' && synced) {
    batteryValue = 'USB-C power';
    batteryDetail = 'Stays powered while plugged in';
  } else if (battery) {
    batteryValue = `${battery.pct}%`;
    batteryDetail = battery.label;
  }
  cells.push({ label: 'Battery', value: batteryValue, detail: batteryDetail });

  cells.push({
    label: 'Sleep timeout',
    value: perf ? formatSleep(perf.sleepRaw) : '—',
    detail: perf ? 'How long the keyboard waits before sleeping' : 'Read the keyboard to see this',
  });

  const layerCounts = [0, 1, 2].map((index) => layers[index]?.populated ?? '—');
  const anyLayer = layers.some((layer) => layer !== null);
  cells.push({
    label: 'Key actions',
    value: anyLayer ? `${layerCounts.join(' / ')} keys set` : '—',
    detail: anyLayer ? 'Default / Fn / Fn2 keys with an action' : 'Read the keyboard to see this',
  });

  cells.push({
    label: 'Key colors',
    value: rgb ? `${rgb.nonZeroLeds} of ${rgb.ledCount} lights on` : '—',
    detail: rgb
      ? rgb.nonZeroLeds > 0
        ? 'Some keys have custom colors saved'
        : 'All key lights are off'
      : 'Read the keyboard to see this',
  });

  cells.push({
    label: 'Macros',
    value: macro ? `${macro.entries} saved` : '—',
    detail: macro
      ? 'Only the count is kept — names and key sequences are never included'
      : 'Read the keyboard to see this',
  });

  const modeTest = state.report?.lightingModeTest ?? state.lastLightingModeTest;
  if (modeTest) {
    const from = effectLabel(modeTest.fromMode, model, modeTest.fromLightType);
    const to = effectLabel(modeTest.toMode, model, modeTest.toLightType);
    const value =
      modeTest.answer === 'yes'
        ? 'Changed (Yes)'
        : modeTest.answer === 'no'
          ? modeTest.restoreVerified
            ? 'No · restored'
            : 'No · restore unconfirmed'
          : modeTest.restoreVerified
            ? 'Failed · restored'
            : 'Failed';
    cells.push({
      label: 'Lighting check',
      value,
      detail: `${from} → ${to} · readback ${modeTest.readbackMatched ? 'matched' : 'did not match'}`,
    });
  }

  return cells.map(
    (cell) => `<div class="kv-card">
      <div class="kv-label">${escapeHtml(cell.label)}</div>
      <div class="kv-value">${escapeHtml(cell.value)}</div>
      <div class="kv-detail">${escapeHtml(cell.detail)}</div>
    </div>`,
  );
}

function shareCard(state: UiState): string {
  const endpoint = configuredEndpoint();
  const report = state.report;

  if (state.sharingChoice === 'off') {
    return card(
      `${cardHeader(
        'Share this report',
        'Only if you choose to',
        statusChip('Sharing is off', 'muted'),
      )}
      <div class="share-choice-off">
        <div class="share-choice-title">You chose not to share data</div>
        <div class="privacy-text">Sharing is turned off in this browser. Nothing will be sent anywhere. Copy report and Download report still work whenever you need them.</div>
      </div>
      <div class="actions-row">
        ${button('Change privacy choice', 'open-privacy', 'secondary')}
      </div>`,
    );
  }

  if (!endpoint) {
    return card(
      `${cardHeader(
        'Share this report',
        'Only if you choose to',
        statusChip('Not set up', 'muted'),
      )}
      ${notice(
        "Sharing isn't set up for this site, so reports stay in your browser. Use Copy report or Download report to save one for yourself.",
        'muted',
      )}
      <div class="consent-row" aria-disabled="true" style="opacity:0.62">
        <input type="checkbox" disabled aria-label="Sharing unavailable — no sharing service is set up" />
        <span>This site doesn't have a sharing service yet.</span>
      </div>
      <div class="actions-row">
        ${button('Share report', 'share-report', 'primary', '', true)}
        ${button("Don't share my data", 'privacy-choice', 'secondary', 'data-choice="off"')}
      </div>`,
    );
  }

  const tooLarge = report ? isSharedReportTooLarge(report) : false;
  const submitting = state.shareState === 'submitting';
  const consentDisabled = !report || submitting;
  const shareDisabled = !report || !state.consent || submitting || tooLarge;

  let statusClass = '';
  let statusText = '';
  if (submitting) {
    statusClass = 'accent';
    statusText = 'Sending your report…';
  } else if (state.shareState === 'success') {
    statusClass = 'success';
    statusText =
      state.shareMessage ||
      `Thanks — your report was sent.${state.shareId ? ` Reference: ${state.shareId}.` : ''}`;
  } else if (state.shareState === 'error') {
    statusClass = 'error';
    statusText = state.shareMessage || "Couldn't send the report. Please try again.";
  } else if (!report) {
    statusText = 'Read your keyboard first to create a report.';
  } else if (!state.consent) {
    statusText = 'Tick the box to turn on sharing. Nothing is sent automatically.';
  } else {
    statusText = 'Ready to send — press Share report.';
  }

  return card(
    `${cardHeader(
      'Share this report',
      'Only if you choose to',
      statusChip(report ? 'Ready to share' : 'Not ready', 'muted'),
    )}
    <div class="privacy-box">
      <div class="privacy-text"><strong>Where it goes:</strong> the report sharing service for this site.</div>
      <div class="privacy-text">Sharing sends the small summary described on this page. Nothing leaves this browser until you tick the box and press Share report. To stop spam, the sharing service briefly sees your internet address and stores only a scrambled one-way code. Its server logs may still record your internet address.</div>
    </div>
    <label class="consent-row">
      <input type="checkbox" id="share-consent" ${state.consent ? 'checked' : ''} ${consentDisabled ? 'disabled' : ''} />
      <span>I understand what the report includes and agree to send it to this site's report sharing service.</span>
    </label>
    ${
      tooLarge && report
        ? notice(
            'This report is too large to share. Use Copy report or Download report instead.',
            'red',
          )
        : ''
    }
    <div class="actions-row">
      ${button(submitting ? 'Sending…' : 'Share report', 'share-report', 'primary', 'id="share-report-button"', shareDisabled)}
      ${button("Don't share my data", 'privacy-choice', 'secondary', 'data-choice="off"', submitting)}
    </div>
    <div class="share-status ${statusClass}" role="status">${escapeHtml(statusText)}</div>`,
    'share-card',
  );
}

export function renderReport(state: UiState): string {
  const model = state.model.model;
  const verified = model.verified;
  const detected = state.model.detected;
  const profileChip = !verified
    ? statusChip('Not tested with this tool yet', 'amber')
    : detected
      ? statusChip('G75 Pro · tested on real hardware', 'green')
      : statusChip('G75 Pro guess · model not confirmed', 'amber');

  const transportLabel =
    state.transport === 'wired'
      ? 'USB-C wired'
      : state.transport === 'receiver'
        ? '2.4 GHz receiver'
        : 'Not connected';

  const notices: string[] = [];
  if (state.controlStatus === 'error' && state.message) {
    notices.push(notice(state.message, 'red'));
  } else if (state.controlStatus === 'warning' && state.message) {
    notices.push(notice(state.message, 'amber'));
  }
  if (!verified) {
    notices.push(
      notice(
        `${model.displayName} has not been tested with this tool on a real keyboard yet. Its key layout and settings come from reference information, so some values may be wrong. Only the G75 Pro has been tested on real hardware.`,
        'amber',
      ),
    );
  } else if (!detected && state.probes.length > 0) {
    notices.push(
      notice(
        "We couldn't confirm which keyboard model this is, so the G75 Pro layout is shown as a guess. Values may not match your keyboard.",
        'amber',
      ),
    );
  }

  const diagnosticsCard = card(
    `<div class="report-status-row">
      <div class="report-status-main">
        <div class="report-status-text">Keyboard check report</div>
        ${statusChip(transportLabel, state.transport ? 'accent' : 'muted')}
        ${profileChip}
      </div>
      <div class="actions-row">
        ${button('Copy report', 'copy-report', 'secondary', '', !state.report)}
        ${button('Download report', 'download-report', 'secondary', '', !state.report)}
      </div>
    </div>
    <div class="report-model-line">
      <span class="dot ${detected ? 'green' : 'amber'}"></span>
      <span>MCHOSE ${escapeHtml(model.displayName)}${detected ? '' : ' (guess)'}</span>
      <span>·</span>
      <span>${escapeHtml(detectionLabel(state.model.detection))}</span>
    </div>
    <div class="small-note">Only lighting effects can be changed from this page. Everything else is read-only — it never reads what you type and never keeps macro names or key sequences.</div>
    ${notices.join('')}
    ${probeListHtml(state)}`,
  );

  const summaryCard = card(
    `${cardHeader(
      'Summary',
      'A simple summary of what was read. No full copies of keyboard data or macro contents are included.',
      state.report ? statusChip('Ready', 'muted') : '',
    )}
    <div class="kv-grid">${summaryCells(state).join('')}</div>`,
  );

  const privacyCard = card(
    `${cardHeader(
      'What the shared report includes',
      'Optional sharing only — nothing is sent unless you agree.',
      statusChip('Small text report', 'muted'),
    )}
    <div class="privacy-box">
      <div class="privacy-text"><strong>Why share it.</strong> You can choose to send a small report so the maintainers can see whether this page reads your keyboard correctly. It includes your browser and connection type and a summary of what was read. Nothing is sent automatically.</div>
      <div class="privacy-text"><strong>Privacy.</strong> The report never includes serial numbers, what you type, macro names or steps, or full copies of your keyboard data. If you share it, the sharing service briefly sees your internet address to stop spam and stores only a scrambled one-way code. Its server logs may still record your internet address. Reports stay in your browser unless you choose to share.</div>
    </div>
    <div class="disclosure-columns">
      <div class="disclosure-group">
        <div class="disclosure-title">Included in the shared report</div>
        <ul class="disclosure-list">
          ${REPORT_COLLECTED_FIELDS.map(
            (group) =>
              `<li><strong>${escapeHtml(group.group)}.</strong> ${escapeHtml(group.fields.join('; '))}</li>`,
          ).join('')}
        </ul>
      </div>
      <div class="disclosure-group">
        <div class="disclosure-title">Never collected</div>
        <ul class="disclosure-list">
          ${REPORT_NOT_COLLECTED.map((item) => `<li>${escapeHtml(item)}</li>`).join('')}
        </ul>
      </div>
    </div>`,
  );

  const aboutCard = card(
    `<div class="about-links">
      <a class="link" href="${escapeHtml(repositoryUrl())}" target="_blank" rel="noopener noreferrer">Source on GitHub</a>
      <a class="link" href="${escapeHtml(latestReleaseUrl())}" target="_blank" rel="noopener noreferrer">Latest release</a>
      <span class="small-note">Browser check v${escapeHtml(SITE_VERSION)} · USB-C and 2.4 GHz · Lighting effect check · Bluetooth not supported</span>
    </div>
    <div class="small-note">Only the G75 Pro has been tested with this tool on a real keyboard. The other 17 models are based on reference information and are marked as not yet tested, so values shown for them may be wrong.</div>`,
  );

  return `${shareCard(state)}${diagnosticsCard}${summaryCard}${privacyCard}${aboutCard}`;
}
