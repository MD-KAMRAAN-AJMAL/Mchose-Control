import { describe, expect, it } from 'vitest';
import { emptySnapshot } from '../src/lib/diagnostics';
import {
  decodePerformance,
  getDefaultModel,
  resolveWirelessSignature,
  type ModelSpec,
} from '../src/lib/models';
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

describe('lighting page custom effect rendering', () => {
  it('labels live lightType=1 custom lighting as Custom everywhere on the page', () => {
    const model = getDefaultModel();
    const snapshot = {
      ...emptySnapshot(),
      performance: decodePerformance(liveCustomBlock(model), model),
    };
    const state = {
      page: 'lighting',
      connection: 'connected',
      device: null,
      transport: 'receiver',
      deviceLabel: 'Test receiver',
      model: resolveWirelessSignature(model.wirelessSignature),
      snapshot,
      probes: [],
      activeProbe: null,
      controlStatus: 'ok',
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
    } as UiState;

    const html = renderLighting(state);
    expect(html).toContain('Custom · Brightness 5/9 · Per-key colors');
    expect(html).toContain('aria-label="Custom (Per-Key) (current effect)"');
    expect(html).not.toContain('Unknown');
    expect(html).not.toContain('Painting a key switches the keyboard to Custom');
  });
});
