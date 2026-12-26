import { describe, expect, it } from 'vitest';
import { emptySnapshot } from '../src/lib/diagnostics';
import {
  decodePerformance,
  getDefaultModel,
  getModel,
  resolveWirelessSignature,
  type ModelSpec,
} from '../src/lib/models';
import type { HidDeviceLike } from '../src/lib/webhid';
import { renderLighting } from '../src/ui/pages/lighting';
import type { UiState } from '../src/ui/types';

function liveCustomBlock(model: ModelSpec): Uint8Array {
  const block = new Uint8Array(model.perfLen);
  block[model.perfPolling!] = 3;
  block[model.perfLatency] = 2;
  block[model.perfLightMode] = 18; // live G75 Pro custom-lighting mode
  block[model.perfLightType] = 1;
  block[model.perfWinLock] = 0;
  block[model.perfSleep] = 4;
  block[model.perfMacSwitch] = 2;
  block[58] = 5; // fallback brightness slot for custom lighting
  block[59] = 0x32;
  block[model.perfLen - 2] = 0x5a;
  block[model.perfLen - 1] = 0xa5;
  return block;
}

function baseLightingState(model: ModelSpec, raw: Uint8Array, overrides: Partial<UiState> = {}): UiState {
  const snapshot = {
    ...emptySnapshot(),
    performance: decodePerformance(raw, model),
  };
  return {
    page: 'lighting',
    connection: 'connected',
    device: null,
    transport: 'receiver',
    deviceLabel: 'Test receiver',
    model: resolveWirelessSignature(model.wirelessSignature),
    snapshot,
    rawPerformance: raw,
    probes: [],
    activeProbe: null,
    controlStatus: 'ok',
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
    ...overrides,
  };
}

describe('lighting page custom effect rendering', () => {
  it('labels live lightType=1 custom lighting as Custom everywhere on the page', () => {
    const model = getDefaultModel();
    const state = baseLightingState(model, liveCustomBlock(model));

    const html = renderLighting(state);
    expect(html).toContain('Custom · Brightness 5/9 · Key colors');
    expect(html).toContain('aria-label="Custom key colors (current effect)"');
    expect(html).not.toContain('Unknown');
    expect(html).not.toContain('Painting a key switches the keyboard to Custom');
  });

  it('disables effect switching offline and enables it once connected and synced', () => {
    const model = getDefaultModel();
    const raw = liveCustomBlock(model);

    const offlineHtml = renderLighting(baseLightingState(model, raw));
    expect(offlineHtml).toContain('data-action="set-light-mode"');
    expect(offlineHtml).toMatch(/data-action="set-light-mode"[^>]*disabled/);
    expect(offlineHtml).toContain('Connect and read your keyboard to switch lighting effects.');

    const connectedHtml = renderLighting(
      baseLightingState(model, raw, { device: {} as HidDeviceLike }),
    );
    expect(connectedHtml).toContain('data-action="set-light-mode" data-mode="3"');
    expect(connectedHtml).toMatch(/data-action="set-light-mode" data-mode="3"[^>]*(?<!disabled)>/);
    expect(connectedHtml).not.toMatch(/data-action="set-light-mode" data-mode="3"[^>]*disabled/);
    expect(connectedHtml).toContain('We&#39;ll ask if it visibly changed.');

    const syncingHtml = renderLighting(
      baseLightingState(model, raw, {
        device: {} as HidDeviceLike,
        connection: 'syncing',
      }),
    );
    expect(syncingHtml).toMatch(/data-action="set-light-mode"[^>]*disabled/);
  });

  it('shows the unverified restore hint and last lighting check summary', () => {
    const unverified = getModel('G75_V2')!;
    const raw = liveCustomBlock(unverified);
    raw[unverified.perfLightType] = 0;
    raw[unverified.perfLightMode] = 1;
    const html = renderLighting(
      baseLightingState(unverified, raw, {
        device: {} as HidDeviceLike,
        lastLightingModeTest: {
          fromMode: 1,
          fromLightType: 0,
          toMode: 3,
          toLightType: 0,
          readbackMatched: true,
          answer: 'no',
          restored: true,
          restoreVerified: true,
          elapsedMs: 1200,
        },
      }),
    );
    expect(html).toContain('G75 V2 has not been tested on real hardware yet.');
    expect(html).toContain('Last effect check: Steady → Rainbow');
    expect(html).toContain('Steady was restored and confirmed.');
  });
});
