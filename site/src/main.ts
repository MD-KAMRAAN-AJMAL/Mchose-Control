import './styles.css';

import type {
  LightingModeAnswer,
  SharedDiagnosticReport,
  SharedLightingModeTest,
  TransportKind,
} from '../shared/report';
import {
  buildSharedReport,
  emptySnapshot,
  isSharedReportTooLarge,
  serializeSharedReport,
} from './lib/diagnostics';
import { truncateError } from './lib/hex';
import {
  restoreDevicePerformance,
  switchDeviceLightingMode,
} from './lib/lightingMode';
import {
  effectLabel,
  resolveWiredProduct,
  resolveWirelessSignature,
} from './lib/models';
import {
  reportFromRun,
  runReceiverDevice,
  runWiredDevice,
  type RunProgress,
} from './lib/runner';
import { configuredEndpoint, submitSharedReport } from './lib/share';
import {
  classifySupportedDevice,
  closeHidDevice,
  getGrantedSupportedDevices,
  requestSupportedDevice,
  webHidUnavailableReason,
  type HidDeviceLike,
  type SupportedDevice,
} from './lib/webhid';
import { latestReleaseUrl, logoUrl } from './ui/assets';
import { escapeAttr, escapeHtml } from './ui/components';
import {
  initialModal,
  modalAfterUnsupported,
  readPrivacyPrefs,
  renderLightingConfirmModal,
  renderLightingShareModal,
  renderPrivacyModal,
  renderUnsupportedModal,
  writePrivacyPrefs,
  type SharingChoice,
} from './ui/modals';
import { renderKeys } from './ui/pages/keys';
import { renderLighting } from './ui/pages/lighting';
import { renderMacros } from './ui/pages/macros';
import { renderOverview } from './ui/pages/overview';
import { renderPerformance } from './ui/pages/performance';
import { renderProfiles } from './ui/pages/profiles';
import { renderReport } from './ui/pages/report';
import {
  connectionChip,
  footerSummary,
  hasSnapshotData,
  modeChip,
  sidebarSummary,
} from './ui/selectors';
import type { PageId, UiState } from './ui/types';

interface PageMeta {
  title: string;
  description: string;
}

const PAGE_META: Record<PageId, PageMeta> = {
  overview: { title: 'Device', description: 'Your keyboard at a glance' },
  keys: { title: 'Key Mapping', description: 'See what each key does' },
  lighting: { title: 'Lighting', description: 'Lighting effects, brightness, and key colors' },
  macros: { title: 'Macros', description: 'Macros saved on your keyboard' },
  performance: {
    title: 'Performance',
    description: 'Response speed, sleep, and keyboard behavior',
  },
  profiles: { title: 'Profiles', description: 'Saved keyboard setups' },
  report: { title: 'Report', description: 'What was read and optional sharing' },
};

const NAV_GROUPS: ReadonlyArray<{
  label: string;
  items: ReadonlyArray<{ page: PageId; label: string }>;
}> = [
  { label: 'DEVICE', items: [{ page: 'overview', label: 'Device' }] },
  {
    label: 'KEYBOARD',
    items: [
      { page: 'keys', label: 'Key Mapping' },
      { page: 'lighting', label: 'Lighting' },
      { page: 'macros', label: 'Macros' },
      { page: 'performance', label: 'Performance' },
    ],
  },
  { label: 'LIBRARY', items: [{ page: 'profiles', label: 'Profiles' }] },
  { label: 'REPORT', items: [{ page: 'report', label: 'Report' }] },
];

function initialPage(): PageId {
  if (typeof window === 'undefined') return 'overview';
  const raw = window.location.hash.replace(/^#\/?/, '').trim();
  return raw in PAGE_META ? (raw as PageId) : 'overview';
}

const startupWebHidUnavailable = webHidUnavailableReason();
const startupPrivacyPrefs = readPrivacyPrefs();

let state: UiState = {
  page: initialPage(),
  connection: 'idle',
  device: null,
  transport: null,
  deviceLabel: null,
  model: resolveWirelessSignature(null),
  snapshot: emptySnapshot(),
  rawPerformance: null,
  probes: [],
  activeProbe: null,
  controlStatus: 'idle',
  message: '',
  report: null,
  lightingSwitching: false,
  lightingTest: null,
  lastLightingModeTest: null,
  lightingShareState: 'idle',
  lightingShareMessage: '',
  lightingShareId: null,
  selectedLayer: 0,
  selectedKeySlot: 9,
  selectedLedSlot: 9,
  rgbBrush: '',
  consent: false,
  shareState: 'idle',
  shareMessage: '',
  shareId: null,
  webHidUnavailable: startupWebHidUnavailable,
  modal: initialModal(startupWebHidUnavailable, startupPrivacyPrefs),
  sharingChoice: startupPrivacyPrefs.choice,
  privacyAcknowledged: startupPrivacyPrefs.acknowledged,
};

let busy = false;
let renderQueued = false;
const observedDevices = new WeakSet<HidDeviceLike>();

function root(): HTMLElement | null {
  return document.getElementById('app');
}

function isBusy(): boolean {
  return (
    busy ||
    state.connection === 'connecting' ||
    state.connection === 'syncing' ||
    state.lightingSwitching ||
    state.lightingTest?.phase === 'restoring' ||
    state.lightingShareState === 'submitting' ||
    state.shareState === 'submitting'
  );
}

function resetShare(): void {
  state.consent = false;
  state.shareState = 'idle';
  state.shareMessage = '';
  state.shareId = null;
}

function resetLightingShare(): void {
  state.lightingShareState = 'idle';
  state.lightingShareMessage = '';
  state.lightingShareId = null;
}

function buildCurrentReport(lightingModeTest?: SharedLightingModeTest | null): SharedDiagnosticReport | null {
  if (!state.transport || state.probes.length === 0) return null;
  const test = lightingModeTest === undefined ? state.lastLightingModeTest : lightingModeTest;
  return buildSharedReport({
    transport: state.transport,
    model: state.model,
    probes: state.probes,
    snapshot: state.snapshot,
    ...(test ? { lightingModeTest: test } : {}),
  });
}

function readyMessage(): string {
  if (state.connection === 'connecting') return 'Waiting for browser permission…';
  if (state.connection === 'syncing') return 'Reading your keyboard…';
  if (state.lightingSwitching) return 'Switching lighting effect…';
  if (state.lightingTest?.phase === 'restoring') return 'Restoring previous lighting effect…';
  if (state.controlStatus === 'error' || state.controlStatus === 'warning') return state.message;
  if (state.webHidUnavailable && !state.device) {
    return 'Preview mode — use Chrome, Edge, or Opera to connect.';
  }
  if (state.device && hasSnapshotData(state.snapshot)) {
    return state.message || 'Keyboard ready — lighting effects can be switched here.';
  }
  return state.message || 'Ready — only lighting effects can be changed here.';
}

function sidebarHtml(): string {
  const summary = sidebarSummary(state);
  const model = state.model.model;
  const nav = NAV_GROUPS.map((group) => {
    const items = group.items
      .map((item) => {
        const active = state.page === item.page;
        return `<button type="button" class="nav-item${active ? ' active' : ''}" data-action="navigate" data-page="${item.page}" ${active ? 'aria-current="page"' : ''}>
          <span class="nav-dot" aria-hidden="true"></span>
          <span>${escapeHtml(item.label)}</span>
        </button>`;
      })
      .join('');
    return `<div class="nav-group">
      <div class="nav-group-label">${escapeHtml(group.label)}</div>
      ${items}
    </div>`;
  }).join('');

  return `<aside class="sidebar" aria-label="MCHOSE Control navigation">
    <div class="brand-row">
      <img class="brand-logo" src="${escapeAttr(logoUrl())}" alt="" />
      <div class="brand-wordmark">
        <span class="brand-name">MCHOSE</span>
        <span class="brand-sub">CONTROL</span>
      </div>
    </div>
    <div class="sidebar-identity">
      <div class="identity-card">
        <div class="identity-top">
          <div class="identity-name">MCHOSE ${escapeHtml(model.displayName)}</div>
          <span class="identity-dot ${summary.dotTone}" aria-hidden="true"></span>
        </div>
        <div class="identity-bottom">
          <span class="identity-link">${escapeHtml(summary.link)}</span>
          <span class="identity-mode${summary.modeTone === 'amber' ? ' amber' : ''}">${escapeHtml(summary.mode)}</span>
        </div>
      </div>
    </div>
    <nav class="sidebar-nav" aria-label="Pages">${nav}</nav>
    <div class="sidebar-download">
      <a class="btn btn-primary sidebar-download-btn" href="${escapeHtml(latestReleaseUrl())}" target="_blank" rel="noopener noreferrer">Download desktop app</a>
    </div>
  </aside>`;
}

function headerHtml(): string {
  const meta = PAGE_META[state.page];
  const connection = connectionChip(state);
  const mode = modeChip(state);
  const disabled = !state.device || isBusy();
  const canShare =
    Boolean(state.report) &&
    state.sharingChoice !== 'off' &&
    configuredEndpoint() !== null;

  return `<header class="workspace-header">
    <div class="page-heading">
      <h1 class="page-title">${escapeHtml(meta.title)}</h1>
      <div class="page-description">${escapeHtml(meta.description)}</div>
    </div>
    <div class="header-controls">
      ${mode ? `<span class="chip chip-${mode.tone}">${escapeHtml(mode.label)}</span>` : ''}
      <span class="chip chip-${connection.tone}">${escapeHtml(connection.label)}</span>
      <button type="button" class="btn btn-secondary btn-header" data-action="rescan" ${isBusy() ? 'disabled' : ''}>Check again</button>
      ${canShare ? `<button type="button" class="btn btn-secondary btn-header" data-action="open-share" ${isBusy() ? 'disabled' : ''}>Share report</button>` : ''}
      <button type="button" class="btn btn-primary btn-header" data-action="sync" ${disabled ? 'disabled' : ''}>Read keyboard</button>
    </div>
  </header>`;
}

function pageHtml(): string {
  switch (state.page) {
    case 'keys':
      return renderKeys(state);
    case 'lighting':
      return renderLighting(state);
    case 'macros':
      return renderMacros(state);
    case 'performance':
      return renderPerformance(state);
    case 'profiles':
      return renderProfiles(state);
    case 'report':
      return renderReport(state);
    default:
      return renderOverview(state);
  }
}

function footerHtml(): string {
  const footer = footerSummary(state);
  return `<footer class="app-footer">
    <div class="footer-status">
      <span class="footer-dot ${footer.dotTone}" aria-hidden="true"></span>
      <span class="footer-message">${escapeHtml(readyMessage())}</span>
    </div>
    <div class="footer-right">
      <button type="button" class="footer-link" data-action="open-privacy">Privacy &amp; data</button>
      <span class="footer-badge ${footer.badgeTone}">${escapeHtml(footer.badge)}</span>
    </div>
  </footer>`;
}

function readOnlyNoticeHtml(): string {
  return `<div class="readonly-notice" role="note" aria-label="Lighting effects only">
    <span class="readonly-icon" aria-hidden="true">
      <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="11" width="16" height="10" rx="2"></rect><path d="M8 11V7a4 4 0 0 1 8 0v4"></path></svg>
    </span>
    <span class="readonly-text">
      <span class="readonly-title">Only lighting effects can be changed here</span>
      <span class="readonly-copy">Everything else on this page is read-only. To change brightness, colors, keys, or macros, use the desktop app.</span>
    </span>
  </div>`;
}

function modalHtml(): string {
  if (state.modal === 'unsupported') {
    return renderUnsupportedModal(state.webHidUnavailable ?? "This browser can't connect to a keyboard.");
  }
  if (state.modal === 'privacy') {
    return renderPrivacyModal({
      choice: state.sharingChoice,
      acknowledged: state.privacyAcknowledged,
      endpoint: configuredEndpoint(),
    });
  }
  if (state.modal === 'lighting-confirm' && state.lightingTest) {
    return renderLightingConfirmModal({
      test: state.lightingTest,
      modelName: `MCHOSE ${state.model.model.displayName}`,
      verified: state.model.model.verified,
    });
  }
  if (state.modal === 'lighting-share' && state.lightingTest) {
    return renderLightingShareModal({
      test: state.lightingTest,
      modelName: `MCHOSE ${state.model.model.displayName}`,
      choice: state.sharingChoice,
      endpoint: configuredEndpoint(),
      shareState: state.lightingShareState,
      shareMessage: state.lightingShareMessage,
      shareId: state.lightingShareId,
    });
  }
  return '';
}

function renderNow(): void {
  renderQueued = false;
  const app = root();
  if (!app) return;
  const scroll = app.querySelector<HTMLElement>('.page-scroll');
  const previousScroll = scroll ? scroll.scrollTop : 0;
  const previousPage = app.dataset.page;
  const pageChanged = previousPage !== state.page;
  const modalWasOpen = Boolean(app.querySelector('.modal'));
  const active = document.activeElement as HTMLElement | null;
  const activeId = active && active.id && app.contains(active) ? active.id : '';

  app.dataset.page = state.page;
  app.innerHTML = `<div class="app-shell"${state.modal ? ' inert' : ''}>
    ${sidebarHtml()}
    <div class="workspace">
      ${headerHtml()}
      <main class="page-scroll" id="page-scroll">
        <div class="page-root">${readOnlyNoticeHtml()}${pageHtml()}</div>
      </main>
      ${footerHtml()}
    </div>
  </div>${modalHtml()}`;

  const nextScroll = app.querySelector<HTMLElement>('.page-scroll');
  if (nextScroll && !pageChanged) nextScroll.scrollTop = previousScroll;

  if (!pageChanged && activeId && !state.modal) {
    const nextFocus = document.getElementById(activeId);
    if (nextFocus && app.contains(nextFocus)) nextFocus.focus({ preventScroll: true });
  }

  const modal = app.querySelector<HTMLElement>('.modal');
  if (modal && (!modalWasOpen || !modal.contains(document.activeElement))) {
    modal.focus({ preventScroll: true });
  }
}

function render(): void {
  if (renderQueued) return;
  renderQueued = true;
  const run = () => {
    if (renderQueued) renderNow();
  };
  if (typeof requestAnimationFrame === 'function') requestAnimationFrame(run);
  else run();
}

function renderImmediate(): void {
  renderQueued = true;
  renderNow();
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function cleanupDevice(): void {
  const old = state.device;
  if (old) {
    try {
      if (classifySupportedDevice(old)) void closeHidDevice(old);
    } catch {
      // Closing a disconnected device can fail; state is reset regardless.
    }
  }
  state.device = null;
  state.transport = null;
  state.deviceLabel = null;
  state.connection = 'idle';
  state.model = resolveWirelessSignature(null);
  state.snapshot = emptySnapshot();
  state.rawPerformance = null;
  state.probes = [];
  state.activeProbe = null;
  state.report = null;
  state.lightingSwitching = false;
  state.lightingTest = null;
  state.lastLightingModeTest = null;
  if (state.modal === 'lighting-confirm' || state.modal === 'lighting-share') state.modal = null;
  state.controlStatus = 'idle';
  resetShare();
  resetLightingShare();
}

function resetSyncedState(model = state.model): void {
  state.model = model;
  state.snapshot = emptySnapshot();
  state.rawPerformance = null;
  state.probes = [];
  state.activeProbe = null;
  state.report = null;
  state.lightingSwitching = false;
  state.lightingTest = null;
  state.lastLightingModeTest = null;
  if (state.modal === 'lighting-confirm' || state.modal === 'lighting-share') state.modal = null;
  state.message = '';
  resetShare();
  resetLightingShare();
}

function bindDeviceEvents(device: HidDeviceLike): void {
  if (observedDevices.has(device)) return;
  observedDevices.add(device);
  device.addEventListener('disconnect', () => {
    if (state.device !== device) return;
    cleanupDevice();
    state.message = 'Keyboard disconnected.';
    if (state.page === 'report') {
      // Keep the report page but clear stale probe summaries.
    }
    render();
  });
}

function attachSupported(selected: SupportedDevice, autoSync = true): void {
  if (state.device && state.device !== selected.device) {
    try {
      void closeHidDevice(state.device);
    } catch {
      // Ignore failures when closing a previously attached device.
    }
  }
  const initialModel =
    selected.transport === 'wired'
      ? resolveWiredProduct(selected.device.productName)
      : resolveWirelessSignature(null);
  state.device = selected.device;
  state.transport = selected.transport;
  state.deviceLabel = selected.label;
  state.connection = 'connected';
  state.controlStatus = 'idle';
  resetSyncedState(initialModel);
  bindDeviceEvents(selected.device);
  if (autoSync) {
    void syncCurrentDevice();
  } else {
    render();
  }
}

async function syncCurrentDevice(): Promise<void> {
  const device = state.device;
  const transport = state.transport;
  if (!device || !transport || busy) return;
  busy = true;

  const previousModel = state.model;
  state.connection = 'syncing';
  state.controlStatus = 'busy';
  state.activeProbe = null;
  state.probes = [];
  state.report = null;
  state.message = 'Reading your keyboard…';
  resetShare();
  renderImmediate();

  const onProgress = (progress: RunProgress): void => {
    if (state.device !== device) return;
    state.transport = progress.transport;
    state.model = progress.model;
    state.probes = progress.probes;
    state.snapshot = progress.snapshot;
    state.activeProbe = progress.activeProbe;
    render();
  };

  try {
    const result =
      transport === 'wired'
        ? await runWiredDevice(device, { onProgress })
        : await runReceiverDevice(device, { onProgress });

    if (state.device !== device) {
      busy = false;
      return;
    }

    state.transport = result.transport;
    state.model = result.model;
    state.probes = result.probes;
    state.snapshot = result.snapshot;
    state.rawPerformance = result.rawPerformance;
    state.lastLightingModeTest = null;
    state.activeProbe = null;
    state.connection = 'connected';
    state.report = reportFromRun(result);
    const status = state.report.status;

    if (status === 'passed') {
      state.controlStatus = 'ok';
      state.message =
        result.transport === 'wired'
          ? 'Keyboard read successfully over USB-C.'
          : 'Keyboard read successfully over 2.4 GHz.';
    } else if (status === 'partial') {
      state.controlStatus = 'warning';
      state.message =
        "Some settings couldn't be read. Open the Report page to see what worked.";
    } else {
      state.controlStatus = 'error';
      state.message =
        "Couldn't read your keyboard. Press a key to wake it, then choose Read keyboard to try again.";
    }
    state.page = state.page;
  } catch (error) {
    if (state.device !== device) {
      busy = false;
      return;
    }
    state.model = previousModel;
    state.activeProbe = null;
    state.connection = 'connected';
    state.controlStatus = 'error';
    void error;
    state.message =
      "Couldn't read your keyboard. Press a key to wake it, then choose Read keyboard to try again.";
  } finally {
    busy = false;
    renderImmediate();
  }
}

async function handleConnect(): Promise<void> {
  if (state.webHidUnavailable || isBusy()) return;
  state.connection = 'connecting';
  state.controlStatus = 'busy';
  state.message = 'Waiting for browser permission…';
  renderImmediate();
  try {
    const selected = await requestSupportedDevice();
    state.connection = 'idle';
    state.controlStatus = 'idle';
    if (!selected) {
      state.message =
        "No supported keyboard was chosen. Pick your MCHOSE keyboard connected by USB-C or the 2.4 GHz receiver.";
      renderImmediate();
      return;
    }
    state.message = '';
    attachSupported(selected, true);
  } catch (error) {
    state.connection = state.device ? 'connected' : 'idle';
    state.controlStatus = state.device ? 'idle' : 'warning';
    const name = error instanceof Error ? error.name : '';
    state.message =
      name === 'NotFoundError'
        ? 'No keyboard selected.'
        : "Couldn't connect to the keyboard. Unplug it, plug it back in, and try again.";
    renderImmediate();
  }
}

async function handleRescan(): Promise<void> {
  if (isBusy()) return;
  if (state.webHidUnavailable) {
    state.controlStatus = 'warning';
    state.message = state.webHidUnavailable;
    renderImmediate();
    return;
  }
  state.message = "Checking for keyboards you've connected before…";
  renderImmediate();
  try {
    const granted = await getGrantedSupportedDevices();
    if (granted.length === 0) {
      if (state.device) {
        cleanupDevice();
      }
      state.message =
        'No previously connected MCHOSE keyboard was found. Go to the Device page and choose Connect keyboard to pick one.';
      state.controlStatus = 'warning';
      renderImmediate();
      return;
    }
    const first = granted[0]!;
    if (state.device === first.device && state.transport === first.transport) {
      state.deviceLabel = first.label;
      state.message = 'Your keyboard is still connected. Choose Read keyboard to read it again.';
      state.controlStatus = 'idle';
      renderImmediate();
      return;
    }
    state.message = '';
    attachSupported(first, false);
  } catch (error) {
    void error;
    state.controlStatus = 'warning';
    state.message = "Couldn't check for keyboards right now. Please try again.";
    renderImmediate();
  }
}

async function copyReport(): Promise<void> {
  if (!state.report) return;
  const json = serializeSharedReport(state.report);
  try {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
      await navigator.clipboard.writeText(json);
      state.message = 'Report copied to clipboard.';
    } else {
      const area = document.createElement('textarea');
      area.value = json;
      area.setAttribute('readonly', '');
      area.style.position = 'fixed';
      area.style.opacity = '0';
      document.body.appendChild(area);
      area.select();
      const ok = document.execCommand('copy');
      area.remove();
      if (!ok) throw new Error('Clipboard copy was not permitted.');
      state.message = 'Report copied to clipboard.';
    }
  } catch (error) {
    void error;
    state.message = "Couldn't copy the report. Try downloading it instead.";
    state.controlStatus = 'warning';
  }
  renderImmediate();
}

function downloadReport(): void {
  if (!state.report) return;
  const json = serializeSharedReport(state.report);
  const stamp = state.report.generatedAt.replace(/[:.]/g, '-');
  const blob = new Blob([`${json}\n`], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = `mchose-keyboard-report-${stamp}.json`;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
  state.message = 'Report downloaded.';
  renderImmediate();
}

async function shareReport(): Promise<void> {
  const endpoint = configuredEndpoint();
  const report = state.report;
  if (state.sharingChoice === 'off' || !endpoint || !report || !state.consent || state.shareState === 'submitting') return;
  if (isSharedReportTooLarge(report)) {
    state.shareState = 'error';
    state.shareMessage = 'This report is too large to share. Use Copy report or Download report instead.';
    state.message = state.shareMessage;
    renderImmediate();
    return;
  }
  state.shareState = 'submitting';
  state.shareMessage = '';
  state.message = 'Sending your report…';
  renderImmediate();
  try {
    const result = await submitSharedReport(endpoint, report);
    state.shareState = 'success';
    state.shareId = result.id;
    state.shareMessage = `Thanks — your report was sent. Reference: ${result.id}.`;
    state.message = state.shareMessage;
  } catch (error) {
    state.shareState = 'error';
    state.shareMessage = errorMessage(error);
    state.message = state.shareMessage;
  }
  renderImmediate();
}

function openShareFlow(): void {
  state.page = 'report';
  if (state.controlStatus === 'error' || state.controlStatus === 'warning') {
    state.message = '';
    state.controlStatus = 'idle';
  }
  try {
    window.history.replaceState(null, '', `${window.location.pathname}${window.location.search}#/report`);
  } catch {
    // History updates can fail in sandboxed frames; navigation still works locally.
  }
  renderImmediate();
  const shareCardEl = document.querySelector<HTMLElement>('.share-card');
  if (shareCardEl) {
    const reduceMotion =
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    shareCardEl.scrollIntoView({
      block: 'center',
      behavior: reduceMotion ? 'auto' : 'smooth',
    });
  }
  const target = state.consent
    ? document.getElementById('share-report-button')
    : document.getElementById('share-consent');
  if (target && !(target as HTMLButtonElement).disabled) {
    target.focus({ preventScroll: true });
  }
}

function navigate(page: PageId): void {
  state.page = page;
  if (state.controlStatus === 'error' || state.controlStatus === 'warning') {
    state.message = '';
    state.controlStatus = 'idle';
  }
  try {
    const hash = page === 'overview' ? '' : `#/${page}`;
    window.history.replaceState(null, '', `${window.location.pathname}${window.location.search}${hash}`);
  } catch {
    // History updates can fail in sandboxed frames; navigation still works locally.
  }
  renderImmediate();
}

function persistPrivacyChoice(choice: SharingChoice, acknowledged: boolean): void {
  state.sharingChoice = choice;
  state.privacyAcknowledged = acknowledged;
  writePrivacyPrefs({ choice, acknowledged });
}

async function handleSetLightMode(targetMode: number): Promise<void> {
  const device = state.device;
  const transport = state.transport;
  const perf = state.snapshot.performance;
  if (!device || !transport || !perf || !state.rawPerformance || isBusy()) return;

  const model = state.model.model;
  const currentSelected = perf.isCustom ? model.customLightMode : perf.effectMode;
  if (targetMode === currentSelected) {
    state.controlStatus = 'idle';
    state.message = `${effectLabel(targetMode, model, perf.lightType)} is already active. Pick a different effect to test it.`;
    renderImmediate();
    return;
  }

  busy = true;
  state.lightingSwitching = true;
  state.controlStatus = 'busy';
  state.message = `Switching lighting to ${effectLabel(targetMode, model)}…`;
  resetLightingShare();
  renderImmediate();

  try {
    const result = await switchDeviceLightingMode(device, transport, model, targetMode);
    if (state.device !== device) return;

    const fromLabel = effectLabel(result.fromMode, model, result.fromLightType);
    const toLabel = effectLabel(result.toMode, model, result.toLightType);

    if (result.status === 'unchanged') {
      state.rawPerformance = result.originalPerf;
      if (result.performance) state.snapshot.performance = result.performance;
      state.controlStatus = 'idle';
      state.message = `${fromLabel} is already active on the keyboard.`;
      return;
    }

    if (result.status === 'applied' && result.updatedPerf) {
      state.rawPerformance = result.updatedPerf;
      if (result.performance) state.snapshot.performance = result.performance;
      state.lightingTest = {
        fromMode: result.fromMode,
        fromLightType: result.fromLightType,
        fromLabel,
        toMode: result.toMode,
        toLightType: result.toLightType,
        toLabel,
        originalPerf: result.originalPerf,
        updatedPerf: result.updatedPerf,
        readbackMatched: true,
        elapsedMs: result.elapsedMs,
        restored: false,
        restoreVerified: false,
        answer: null,
        phase: 'confirm',
      };
      state.modal = 'lighting-confirm';
      state.controlStatus = 'ok';
      state.message = `Switched from ${fromLabel} to ${toLabel}. Confirm whether the lighting visibly changed.`;
      return;
    }

    // Write or readback failed; record the failure and offer explicit reporting.
    if (result.performance) state.snapshot.performance = result.performance;
    if (result.restoreVerified) state.rawPerformance = result.originalPerf;
    const error = result.error ?? "Couldn't switch the lighting effect.";
    const record: SharedLightingModeTest = {
      fromMode: result.fromMode,
      fromLightType: result.fromLightType,
      toMode: result.toMode,
      toLightType: result.toLightType,
      readbackMatched: false,
      answer: 'error',
      restored: result.restored,
      restoreVerified: result.restoreVerified,
      elapsedMs: result.elapsedMs,
      error,
    };
    state.lastLightingModeTest = record;
    state.report = buildCurrentReport(record);
    resetShare();
    state.lightingTest = {
      fromMode: result.fromMode,
      fromLightType: result.fromLightType,
      fromLabel,
      toMode: result.toMode,
      toLightType: result.toLightType,
      toLabel,
      originalPerf: result.originalPerf,
      updatedPerf: null,
      readbackMatched: false,
      elapsedMs: result.elapsedMs,
      restored: result.restored,
      restoreVerified: result.restoreVerified,
      answer: 'error',
      error,
      phase: 'share',
    };
    state.modal = 'lighting-share';
    state.controlStatus = 'warning';
    state.message = error;
  } catch (error) {
    if (state.device !== device) return;
    const message = errorMessage(error);
    state.controlStatus = 'error';
    state.message = `Couldn't switch the lighting effect: ${message}`;
  } finally {
    busy = false;
    state.lightingSwitching = false;
    renderImmediate();
  }
}

async function handleLightingAnswer(answer: Exclude<LightingModeAnswer, 'error'>): Promise<void> {
  const test = state.lightingTest;
  const device = state.device;
  const transport = state.transport;
  if (!test || test.phase !== 'confirm' || !device || !transport || busy) return;

  const model = state.model.model;
  resetLightingShare();

  if (answer === 'yes') {
    const record: SharedLightingModeTest = {
      fromMode: test.fromMode,
      fromLightType: test.fromLightType,
      toMode: test.toMode,
      toLightType: test.toLightType,
      readbackMatched: test.readbackMatched,
      answer: 'yes',
      restored: false,
      restoreVerified: false,
      elapsedMs: test.elapsedMs,
    };
    state.lastLightingModeTest = record;
    state.report = buildCurrentReport(record);
    resetShare();
    state.lightingTest = { ...test, answer: 'yes', phase: 'share' };
    state.modal = 'lighting-share';
    state.controlStatus = 'ok';
    state.message = `Switched to ${test.toLabel}.`;
    renderImmediate();
    return;
  }

  // Answer is "no": restore the captured original performance block first.
  busy = true;
  state.lightingTest = { ...test, answer: 'no', phase: 'restoring' };
  state.controlStatus = 'busy';
  state.message = `Restoring ${test.fromLabel}…`;
  renderImmediate();

  try {
    const restore = await restoreDevicePerformance(device, transport, model, test.originalPerf);
    if (state.device !== device) return;
    if (restore.restoreVerified) {
      state.rawPerformance = test.originalPerf;
      if (restore.performance) state.snapshot.performance = restore.performance;
    }
    const totalElapsed = Math.min(600_000, test.elapsedMs + restore.elapsedMs);
    const record: SharedLightingModeTest = {
      fromMode: test.fromMode,
      fromLightType: test.fromLightType,
      toMode: test.toMode,
      toLightType: test.toLightType,
      readbackMatched: test.readbackMatched,
      answer: 'no',
      restored: restore.restored,
      restoreVerified: restore.restoreVerified,
      elapsedMs: totalElapsed,
      ...(restore.error ? { error: restore.error } : {}),
    };
    state.lastLightingModeTest = record;
    state.report = buildCurrentReport(record);
    resetShare();
    state.lightingTest = {
      ...test,
      answer: 'no',
      restored: restore.restored,
      restoreVerified: restore.restoreVerified,
      elapsedMs: totalElapsed,
      ...(restore.error ? { error: restore.error } : {}),
      phase: 'share',
    };
    state.modal = 'lighting-share';
    state.controlStatus = restore.restoreVerified ? 'warning' : 'error';
    state.message = restore.restoreVerified
      ? `${test.fromLabel} was restored and verified.`
      : `Couldn't verify that ${test.fromLabel} was restored.`;
  } catch (error) {
    if (state.device !== device) return;
    const message = truncateError(errorMessage(error), 300) || 'Could not restore previous lighting settings.';
    const record: SharedLightingModeTest = {
      fromMode: test.fromMode,
      fromLightType: test.fromLightType,
      toMode: test.toMode,
      toLightType: test.toLightType,
      readbackMatched: test.readbackMatched,
      answer: 'no',
      restored: false,
      restoreVerified: false,
      elapsedMs: test.elapsedMs,
      error: message,
    };
    state.lastLightingModeTest = record;
    state.report = buildCurrentReport(record);
    resetShare();
    state.lightingTest = {
      ...test,
      answer: 'no',
      restored: false,
      restoreVerified: false,
      error: message,
      phase: 'share',
    };
    state.modal = 'lighting-share';
    state.controlStatus = 'error';
    state.message = `Couldn't restore ${test.fromLabel}: ${message}`;
  } finally {
    busy = false;
    renderImmediate();
  }
}

async function sendLightingReport(): Promise<void> {
  const endpoint = configuredEndpoint();
  const report = state.report;
  if (
    state.sharingChoice === 'off' ||
    !endpoint ||
    !report ||
    state.lightingShareState === 'submitting'
  ) {
    return;
  }
  if (isSharedReportTooLarge(report)) {
    state.lightingShareState = 'error';
    state.lightingShareMessage =
      'This report is too large to share. Use Copy report or Download report instead.';
    renderImmediate();
    return;
  }
  state.lightingShareState = 'submitting';
  state.lightingShareMessage = '';
  state.message = 'Sending your report…';
  renderImmediate();
  try {
    const result = await submitSharedReport(endpoint, report);
    state.lightingShareState = 'success';
    state.lightingShareId = result.id;
    state.lightingShareMessage = `Thanks — your report was sent. Reference: ${result.id}.`;
    state.shareState = 'success';
    state.shareId = result.id;
    state.shareMessage = state.lightingShareMessage;
    state.message = state.lightingShareMessage;
  } catch (error) {
    state.lightingShareState = 'error';
    state.lightingShareMessage = errorMessage(error);
    state.message = state.lightingShareMessage;
  }
  renderImmediate();
}

function dismissActiveModal(): void {
  if (state.modal === 'unsupported') {
    state.modal = modalAfterUnsupported({
      choice: state.sharingChoice,
      acknowledged: state.privacyAcknowledged,
    });
    renderImmediate();
    return;
  }
  if (state.modal === 'privacy') {
    // Closing preserves the current choice (default: manual-only, never automatic).
    persistPrivacyChoice(state.sharingChoice, true);
    state.modal = null;
    renderImmediate();
    return;
  }
  if (state.modal === 'lighting-confirm') {
    // The confirmation dialog has no close button; ignore Escape/backdrop
    // clicks so a write can only end with an explicit Yes or No answer.
    return;
  }
  if (state.modal === 'lighting-share') {
    if (state.lightingTest?.phase === 'restoring' || state.lightingShareState === 'submitting') {
      return;
    }
    state.modal = null;
    state.lightingTest = null;
    resetLightingShare();
    renderImmediate();
  }
}

function setSharingChoice(choice: SharingChoice): void {
  persistPrivacyChoice(choice, true);
  state.modal = null;
  resetShare();
  if (choice === 'off') {
    state.message = 'Sharing is off in this browser. Nothing will be sent.';
  } else if (configuredEndpoint() === null) {
    state.message =
      "Manual sharing is allowed, but this site doesn't have a sharing service set up. Reports stay in your browser.";
  } else {
    state.message =
      'Manual sharing is allowed. Nothing is sent until you tick the box and press Share report.';
  }
  renderImmediate();
}

function handleClick(event: MouseEvent): void {
  const target = event.target as Element | null;
  if (target && target.classList.contains('modal-backdrop')) {
    dismissActiveModal();
    return;
  }
  const actionEl = target?.closest<HTMLElement>('[data-action]') ?? null;
  if (!actionEl) return;
  if (actionEl.hasAttribute('disabled')) return;
  const action = actionEl.dataset.action;
  switch (action) {
    case 'navigate': {
      const page = actionEl.dataset.page as PageId | undefined;
      if (page && page in PAGE_META) navigate(page);
      break;
    }
    case 'open-privacy':
      state.modal = 'privacy';
      renderImmediate();
      break;
    case 'dismiss-modal':
      dismissActiveModal();
      break;
    case 'privacy-choice': {
      const choice = actionEl.dataset.choice;
      if (choice === 'off' || choice === 'manual') setSharingChoice(choice);
      break;
    }
    case 'privacy-details':
      persistPrivacyChoice(state.sharingChoice, true);
      state.modal = null;
      navigate('report');
      break;
    case 'connect':
      void handleConnect();
      break;
    case 'rescan':
      void handleRescan();
      break;
    case 'sync':
      void syncCurrentDevice();
      break;
    case 'select-key': {
      const slot = Number(actionEl.dataset.slot);
      if (!Number.isInteger(slot) || slot < 0) break;
      if (actionEl.dataset.target === 'led') state.selectedLedSlot = slot;
      else state.selectedKeySlot = slot;
      renderImmediate();
      break;
    }
    case 'select-layer': {
      const layer = Number(actionEl.dataset.layer);
      if (layer !== 0 && layer !== 1 && layer !== 2) break;
      state.selectedLayer = layer;
      renderImmediate();
      break;
    }
    case 'select-brush': {
      const brush = actionEl.dataset.brush ?? '';
      state.rgbBrush = state.rgbBrush === brush ? '' : brush;
      renderImmediate();
      break;
    }
    case 'led-prev':
      state.selectedLedSlot = Math.max(
        0,
        Math.min(state.model.model.ledCount - 1, state.selectedLedSlot - 1),
      );
      renderImmediate();
      break;
    case 'led-next':
      state.selectedLedSlot = Math.max(
        0,
        Math.min(state.model.model.ledCount - 1, state.selectedLedSlot + 1),
      );
      renderImmediate();
      break;
    case 'copy-report':
      void copyReport();
      break;
    case 'download-report':
      downloadReport();
      break;
    case 'share-report':
      void shareReport();
      break;
    case 'set-light-mode': {
      const mode = Number(actionEl.dataset.mode);
      if (!Number.isInteger(mode) || mode < 0 || mode > 255) break;
      void handleSetLightMode(mode);
      break;
    }
    case 'lighting-answer': {
      const answer = actionEl.dataset.answer;
      if (answer === 'yes' || answer === 'no') void handleLightingAnswer(answer);
      break;
    }
    case 'send-lighting-report':
      void sendLightingReport();
      break;
    case 'open-report-from-modal':
      state.modal = null;
      state.lightingTest = null;
      resetLightingShare();
      navigate('report');
      break;
    case 'open-share':
      openShareFlow();
      break;
    default:
      break;
  }
}

function handleChange(event: Event): void {
  const target = event.target as HTMLInputElement | null;
  if (target && target.id === 'share-consent') {
    state.consent = target.checked;
    renderImmediate();
  }
}

async function boot(): Promise<void> {
  const app = root();
  if (!app) return;
  app.addEventListener('click', handleClick);
  app.addEventListener('change', handleChange);
  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && state.modal) {
      event.preventDefault();
      dismissActiveModal();
    }
  });
  window.addEventListener('hashchange', () => {
    const page = initialPage();
    if (page !== state.page) {
      state.page = page;
      renderImmediate();
    }
  });

  renderImmediate();

  if (state.webHidUnavailable) return;
  try {
    const granted = await getGrantedSupportedDevices();
    if (granted.length > 0 && !state.device) {
      attachSupported(granted[0]!, true);
    }
  } catch {
    // Browser granted-device enumeration refusal is non-fatal; user can connect manually.
  }
}

void boot();
