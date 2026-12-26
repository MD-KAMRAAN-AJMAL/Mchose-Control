import { afterEach, describe, expect, it } from 'vitest';
import {
  buildSharedReport,
  emptySnapshot,
  makeProbe,
} from '../src/lib/diagnostics';
import { getDefaultModel, resolveWirelessSignature } from '../src/lib/models';
import { renderReport } from '../src/ui/pages/report';
import type { UiState } from '../src/ui/types';

afterEach(() => {
  delete (globalThis as { window?: unknown }).window;
});

function reportState(): UiState {
  const model = getDefaultModel();
  return {
    page: 'report',
    connection: 'connected',
    device: null,
    transport: 'receiver',
    deviceLabel: 'Test receiver',
    model: resolveWirelessSignature(model.wirelessSignature),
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
    webHidUnavailable: null,
    modal: null,
    sharingChoice: 'manual',
    privacyAcknowledged: true,
  };
}

describe('report sharing card', () => {
  it('puts the share card first so sharing is the first thing on the page', () => {
    (globalThis as { window?: unknown }).window = {
      MCHOSE_DIAGNOSTICS_CONFIG: { endpoint: 'https://diag.example.workers.dev' },
    };

    const html = renderReport(reportState());
    const shareIndex = html.indexOf('Share this report');
    const diagnosticsIndex = html.indexOf('Keyboard check report');
    expect(shareIndex).toBeGreaterThanOrEqual(0);
    expect(diagnosticsIndex).toBeGreaterThan(shareIndex);
  });

  it('enables Share report only after a report exists and consent is ticked', () => {
    (globalThis as { window?: unknown }).window = {
      MCHOSE_DIAGNOSTICS_CONFIG: { endpoint: 'https://diag.example.workers.dev' },
    };
    const model = getDefaultModel();
    const report = buildSharedReport({
      transport: 'receiver',
      model: resolveWirelessSignature(model.wirelessSignature),
      probes: [makeProbe('signature', '0x05', 'pass', 6)],
      snapshot: emptySnapshot(),
      generatedAt: '2026-12-26T12:00:00.000Z',
      browser: { family: 'Chrome', major: '143' },
      os: 'macOS',
    });

    const waiting = reportState();
    waiting.report = report;
    let html = renderReport(waiting);
    expect(html).toContain('id="share-report-button"');
    expect(html).toMatch(/id="share-report-button"[^>]*disabled/);
    expect(html).toContain('Tick the box to turn on sharing.');

    const ready = reportState();
    ready.report = report;
    ready.consent = true;
    html = renderReport(ready);
    expect(html).toMatch(/id="share-report-button"(?![^>]*disabled)/);
    expect(html).toContain('Ready to send — press Share report.');
  });

  it('does not display the configured collector host', () => {
    (globalThis as { window?: unknown }).window = {
      MCHOSE_DIAGNOSTICS_CONFIG: { endpoint: 'https://diag.example.workers.dev' },
    };

    const html = renderReport(reportState());
    expect(html).not.toContain('diag.example.workers.dev');
    expect(html).toContain('the report sharing service for this site');
    expect(html).toContain("this site's report sharing service");
  });

  it('shows the lighting effect check summary cell when present', () => {
    const state = reportState();
    state.lastLightingModeTest = {
      fromMode: 1,
      fromLightType: 0,
      toMode: 3,
      toLightType: 0,
      readbackMatched: true,
      answer: 'no',
      restored: true,
      restoreVerified: true,
      elapsedMs: 1400,
    };
    const html = renderReport(state);
    expect(html).toContain('Lighting check');
    expect(html).toContain('No · restored');
    expect(html).toContain('Steady → Rainbow · readback matched');
  });
});
