import { afterEach, describe, expect, it } from 'vitest';
import { emptySnapshot } from '../src/lib/diagnostics';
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
    probes: [],
    activeProbe: null,
    controlStatus: 'idle',
    message: '',
    report: null,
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
  it('does not display the configured collector host', () => {
    (globalThis as { window?: unknown }).window = {
      MCHOSE_DIAGNOSTICS_CONFIG: { endpoint: 'https://diag.example.workers.dev' },
    };

    const html = renderReport(reportState());
    expect(html).not.toContain('diag.example.workers.dev');
    expect(html).toContain('the report sharing service for this site');
    expect(html).toContain("this site's report sharing service");
  });
});
