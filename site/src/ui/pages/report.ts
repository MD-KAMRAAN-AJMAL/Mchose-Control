import {
  MAX_REPORT_BODY_BYTES,
  REPORT_SCHEMA_VERSION,
  SITE_VERSION,
  type SharedProbeResult,
} from '../../../shared/report';
import {
  REPORT_COLLECTED_FIELDS,
  REPORT_NOT_COLLECTED,
  isSharedReportTooLarge,
  probeCommandLabel,
  sharedReportByteLength,
} from '../../lib/diagnostics';
import { formatSleep } from '../../lib/models';
import {
  configuredEndpoint,
  endpointHost,
  shareUrlFor,
} from '../../lib/share';
import { latestReleaseUrl, repositoryUrl } from '../assets';
import {
  button,
  card,
  cardHeader,
  escapeHtml,
  formatBytes,
  notice,
  probeLabel,
  statusChip,
} from '../components';
import { batterySummary, formatElapsed, hasSnapshotData } from '../selectors';
import type { UiState } from '../types';

function detectionLabel(detection: string): string {
  switch (detection) {
    case 'wireless-signature':
      return 'Model matched by wireless signature';
    case 'product-string':
      return 'Model matched by wired product string';
    default:
      return 'Unverified G75 Pro fallback';
  }
}

function probeStateLabel(status: SharedProbeResult['status']): string {
  switch (status) {
    case 'pass':
      return 'Pass';
    case 'fail':
      return 'Fail';
    default:
      return 'Skipped';
  }
}

function probeDetail(probe: SharedProbeResult): string {
  if (probe.status === 'skipped' && probe.receivedBytes === null) return '—';
  const parts: string[] = [];
  if (probe.receivedBytes !== null) {
    parts.push(`${formatBytes(probe.receivedBytes)} / ${formatBytes(probe.expectedBytes)}`);
  } else {
    parts.push(`expected ${formatBytes(probe.expectedBytes)}`);
  }
  if (probe.packetsExpected !== null) {
    parts.push(`${probe.packetsReceived ?? '—'}/${probe.packetsExpected} pkt`);
  }
  parts.push(formatElapsed(probe.elapsedMs));
  return parts.join(' · ');
}

function probeListHtml(state: UiState): string {
  const rows = state.probes.map((probe) => {
    const detail = probeDetail(probe);
    return `<div class="probe-row ${probe.status}">
      <span class="probe-dot" aria-hidden="true"></span>
      <span class="probe-name">${escapeHtml(probeLabel(probe.id))}</span>
      <span class="probe-command">${escapeHtml(probe.command)}</span>
      <span class="probe-state">${probeStateLabel(probe.status)}</span>
      <span class="probe-detail" title="${escapeHtml(detail)}">${escapeHtml(detail)}</span>
      ${
        probe.error
          ? `<span class="probe-error">${escapeHtml(probe.error)}</span>`
          : ''
      }
    </div>`;
  });

  if (state.activeProbe && !state.probes.some((probe) => probe.id === state.activeProbe)) {
    const command = state.transport
      ? probeCommandLabel(state.transport, state.activeProbe, state.model)
      : '';
    rows.push(`<div class="probe-row pending">
      <span class="probe-dot" aria-hidden="true"></span>
      <span class="probe-name">${escapeHtml(probeLabel(state.activeProbe))}</span>
      <span class="probe-command">${escapeHtml(command)}</span>
      <span class="probe-state">Reading…</span>
      <span class="probe-detail">waiting for reply</span>
    </div>`);
  }

  if (rows.length === 0) {
    return `<div class="inline-panel">
      <div class="panel-title strong">No probes run yet</div>
      <div class="panel-hint">${
        state.device
          ? 'Choose Sync Keyboard to send the fixed read requests for this transport. Results appear here one probe at a time.'
          : 'Choose Connect keyboard, grant WebHID access to a wired USB-C or 2.4 GHz receiver keyboard, then choose Sync Keyboard. Only fixed read requests are sent.'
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
    detail: `${model.verified ? 'G75 Pro hardware-verified profile' : 'Schema-derived · unverified'} · ${
      state.device ? detectionLabel(state.model.detection) : 'Model detection runs on sync'
    }`,
  });

  const transport =
    state.transport === 'wired'
      ? 'USB-C wired'
      : state.transport === 'receiver'
        ? '2.4 GHz receiver'
        : 'Not connected';
  cells.push({
    label: 'Transport',
    value: transport,
    detail: state.deviceLabel ?? 'No device selected',
  });

  cells.push({
    label: 'Lighting effect',
    value: perf ? perf.effectName : '—',
    detail: perf
      ? perf.isCustom
        ? `Brightness ${perf.brightnessLabel} · Per-key colors`
        : `Brightness ${perf.brightnessLabel} · ${perf.lightingMulticolor ? 'Multi-color' : 'Single color'} · Speed ${perf.lightingSpeed + 1}`
      : synced
        ? 'Not decoded'
        : 'Sync to read',
  });

  cells.push({
    label: 'Polling & latency',
    value: perf ? `${perf.pollingRate} · ${perf.latency}` : '—',
    detail: perf ? `Raw mode ${perf.latencyMode} · read with ${model.perfLen}-byte block` : 'Sync to read',
  });

  let batteryValue = '—';
  let batteryDetail = 'Sync to read';
  if (state.transport === 'wired' && synced) {
    batteryValue = 'USB-C power';
    batteryDetail = 'Wired connection stays powered';
  } else if (battery) {
    const raw = state.snapshot.battery!;
    batteryValue = `${battery.pct}%`;
    batteryDetail = `${battery.label} · raw status 0x${raw.statusRaw.toString(16).padStart(2, '0')}`;
  }
  cells.push({ label: 'Battery', value: batteryValue, detail: batteryDetail });

  cells.push({
    label: 'Sleep timeout',
    value: perf ? formatSleep(perf.sleepRaw) : '—',
    detail: perf ? `Raw value ${perf.sleepRaw} (minutes × 2)` : 'Sync to read',
  });

  const layerCounts = [0, 1, 2].map((index) => layers[index]?.populated ?? '—');
  const anyLayer = layers.some((layer) => layer !== null);
  cells.push({
    label: 'Key layers (L0 / L1 / L2)',
    value: anyLayer ? `${layerCounts.join(' / ')} populated` : '—',
    detail: anyLayer
      ? `${layers.find((layer) => layer !== null)?.totalRecords ?? model.keyRecords} records per layer · A record slots listed in the JSON`
      : 'Sync to read',
  });

  cells.push({
    label: 'Per-key RGB',
    value: rgb ? `${rgb.nonZeroLeds} of ${rgb.ledCount} LEDs non-zero` : '—',
    detail:
      rgb && rgb.firstNonZero.length > 0
        ? `First non-zero: ${rgb.firstNonZero
            .slice(0, 3)
            .map((led) => `LED ${String(led.index).padStart(3, '0')} ${led.hex}`)
            .join(', ')}`
        : rgb
          ? 'All LEDs read as off'
          : 'Sync to read',
  });

  cells.push({
    label: 'Macro table',
    value: macro ? `${macro.entries} stored` : '—',
    detail: macro
      ? 'Entry count only — names and events never enter the report'
      : 'Sync to read',
  });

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
        'Optional collector submission',
        statusChip('Sharing off by you', 'muted'),
      )}
      <div class="share-choice-off">
        <div class="share-choice-title">You chose not to share data</div>
        <div class="privacy-text">Data sharing is turned off on this browser. Nothing can be sent to a collector — not automatically, and not from the Share button. Copy report and Download JSON still work locally whenever you need them.</div>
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
        'Optional collector submission',
        statusChip('Local only', 'muted'),
      )}
      ${notice(
        'No collector endpoint is configured for this deployment, so sharing is unavailable. Reports stay in this browser tab — use Copy report or Download JSON to keep or share the JSON yourself.',
        'muted',
      )}
      <div class="consent-row" aria-disabled="true" style="opacity:0.62">
        <input type="checkbox" disabled aria-label="Consent disabled — no collector configured" />
        <span>Sharing is disabled in local-only mode. Deploy the optional collector and set its endpoint in <strong>config.js</strong> to enable explicit-consent submission.</span>
      </div>
      <div class="actions-row">
        ${button('Share report', 'share-report', 'primary', '', true)}
        ${button("Don't share my data", 'privacy-choice', 'secondary', 'data-choice="off"')}
      </div>`,
    );
  }

  const host = endpointHost(endpoint);
  const url = shareUrlFor(endpoint);
  const tooLarge = report ? isSharedReportTooLarge(report) : false;
  const submitting = state.shareState === 'submitting';
  const consentDisabled = !report || submitting;
  const shareDisabled = !report || !state.consent || submitting || tooLarge;

  let statusClass = '';
  let statusText = '';
  if (submitting) {
    statusClass = 'accent';
    statusText = 'Submitting report to collector…';
  } else if (state.shareState === 'success') {
    statusClass = 'success';
    statusText =
      state.shareMessage ||
      `Report shared successfully. Reference ID: ${state.shareId ?? 'unknown'}.`;
  } else if (state.shareState === 'error') {
    statusClass = 'error';
    statusText = state.shareMessage || 'Sharing failed.';
  } else if (!report) {
    statusText = 'Run a keyboard sync first to create a report.';
  } else if (!state.consent) {
    statusText = 'Tick the consent box to enable sharing. Nothing is sent automatically.';
  } else {
    statusText = 'Ready to share — press Share report to submit.';
  }

  const sizeNote = report
    ? `${formatBytes(sharedReportByteLength(report))} JSON report · schema v${REPORT_SCHEMA_VERSION}`
    : `Schema v${REPORT_SCHEMA_VERSION} · max ${formatBytes(MAX_REPORT_BODY_BYTES)}`;

  return card(
    `${cardHeader(
      'Share this report',
      'Optional collector submission',
      statusChip(sizeNote, 'muted'),
    )}
    <div class="privacy-box">
      <div class="privacy-text"><strong>Endpoint:</strong> ${escapeHtml(url)}</div>
      <div class="privacy-text">Submitting sends the JSON report shown by Copy report / Download JSON to this collector. Nothing leaves this browser until you tick the consent box and press Share report. The collector sees your IP address transiently for rate limiting and stores only a salted hash, but server logs may still record IP addresses.</div>
    </div>
    <label class="consent-row">
      <input type="checkbox" id="share-consent" ${state.consent ? 'checked' : ''} ${consentDisabled ? 'disabled' : ''} />
      <span>I understand what is collected above and consent to sending this read-only diagnostics report to <strong>${escapeHtml(host)}</strong>.</span>
    </label>
    ${
      tooLarge && report
        ? notice(
            `This report is ${formatBytes(sharedReportByteLength(report))}, above the ${formatBytes(MAX_REPORT_BODY_BYTES)} collector limit. Sharing is disabled; use Copy report or Download JSON instead.`,
            'red',
          )
        : ''
    }
    <div class="actions-row">
      ${button(submitting ? 'Sharing…' : 'Share report', 'share-report', 'primary', '', shareDisabled)}
      ${button("Don't share my data", 'privacy-choice', 'secondary', 'data-choice="off"', submitting)}
    </div>
    <div class="share-status ${statusClass}" role="status">${escapeHtml(statusText)}</div>`,
  );
}

export function renderReport(state: UiState): string {
  const model = state.model.model;
  const verified = model.verified;
  const detected = state.model.detected;
  const profileChip = !verified
    ? statusChip('Schema-derived · unverified', 'amber')
    : detected
      ? statusChip('G75 Pro · hardware-verified', 'green')
      : statusChip('G75 Pro fallback · identity unconfirmed', 'amber');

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
        `${model.displayName} is schema-derived and has not been tested on physical hardware here. Its lengths, offsets, and decoded values are unverified; only G75 Pro has live hardware verification.`,
        'amber',
      ),
    );
  } else if (!detected && state.probes.length > 0) {
    notices.push(
      notice(
        'The keyboard identity did not match a registered product string or wireless signature, so the G75 Pro profile is used as an unverified fallback.',
        'amber',
      ),
    );
  }

  const diagnosticsCard = card(
    `<div class="report-status-row">
      <div class="report-status-main">
        <div class="report-status-text">Read-only diagnostics</div>
        ${statusChip(transportLabel, state.transport ? 'accent' : 'muted')}
        ${profileChip}
      </div>
      <div class="actions-row">
        ${button('Copy report', 'copy-report', 'secondary', '', !state.report)}
        ${button('Download JSON', 'download-report', 'secondary', '', !state.report)}
      </div>
    </div>
    <div class="report-model-line">
      <span class="dot ${detected ? 'green' : 'amber'}"></span>
      <span>MCHOSE ${escapeHtml(model.displayName)}${detected ? '' : ' (fallback)'}</span>
      <span>·</span>
      <span>${escapeHtml(detectionLabel(state.model.detection))}</span>
      ${
        state.model.signatureHex
          ? `<span>·</span><span>Signature ${escapeHtml(state.model.signatureHex)}</span>`
          : ''
      }
    </div>
    <div class="small-note">Every keyboard request is a fixed read-only request (wired feature reads or 2.4 GHz read commands). This tool has no write helpers, never reads keystrokes, and never retains macro names or macro events.</div>
    ${notices.join('')}
    ${probeListHtml(state)}`,
  );

  const summaryCard = card(
    `${cardHeader(
      'Snapshot summary',
      'Decoded values included in the report — no raw blocks or macro contents.',
      state.report ? statusChip(`${formatBytes(sharedReportByteLength(state.report))} JSON`, 'muted') : '',
    )}
    <div class="kv-grid">${summaryCells(state).join('')}</div>`,
  );

  const privacyCard = card(
    `${cardHeader(
      'What the report contains',
      'Optional sharing only — explicit consent is required before anything is sent.',
      statusChip(`Schema v${REPORT_SCHEMA_VERSION} · ${formatBytes(MAX_REPORT_BODY_BYTES)} max`, 'muted'),
    )}
    <div class="privacy-box">
      <div class="privacy-text"><strong>Purpose.</strong> Optional, manually triggered diagnostics so maintainers can check whether fixed read-only probes and decoding work for your browser, transport, and keyboard model. Nothing is shared automatically.</div>
      <div class="privacy-text"><strong>Privacy.</strong> No serial numbers, keystrokes, macro names, macro events, or raw protocol dumps are collected. The optional collector uses your IP address transiently to rate-limit submissions and stores only a salted hash; infrastructure logs may still record IP addresses. Reports stay in your browser unless you explicitly consent and share.</div>
    </div>
    <div class="disclosure-columns">
      <div class="disclosure-group">
        <div class="disclosure-title">Collected in the shared report</div>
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
      <span class="small-note">Browser diagnostics v${escapeHtml(SITE_VERSION)} · Wired &amp; 2.4 GHz read-only · Bluetooth disabled</span>
    </div>
    <div class="small-note">Scope boundary: only G75 Pro has physical hardware verification in this project. The other 17 registry entries are schema-derived and labeled unverified, including values decoded after matching one of those profiles.</div>`,
  );

  return `${diagnosticsCard}${summaryCard}${privacyCard}${shareCard(state)}${aboutCard}`;
}
