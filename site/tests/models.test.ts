import { describe, expect, it } from 'vitest';
import {
  MODELS,
  MODEL_DATA_META,
  brightnessPresets,
  byWirelessSignature,
  colorOffset,
  decodeBattery,
  decodeEffectColors,
  decodeKeyLayer,
  decodeLedColors,
  decodePerformance,
  describeKeyBinding,
  effectLabel,
  effectModes,
  effectName,
  formatBrightness,
  formatBrightnessCompact,
  formatSleep,
  fromProductString,
  getDefaultModel,
  getModel,
  isCustomEffect,
  lightSlot,
  lightingCapabilities,
  resolveWiredProduct,
  resolveWirelessSignature,
  summarizeRgb,
  supportsMode,
  validatePerformanceBlock,
  type ModelSpec,
} from '../src/lib/models';
import { decodeKeyCodeShort } from '../src/lib/keycode';

type PerfOverrides = Partial<
  Record<'latency' | 'winLock' | 'sleep' | 'macSwitch' | 'lightMode' | 'lightType', number>
>;

function perfBlock(model: ModelSpec, overrides: PerfOverrides = {}): Uint8Array {
  const block = new Uint8Array(model.perfLen);
  if (model.perfPolling !== null) block[model.perfPolling] = 3;
  block[model.perfLatency] = overrides.latency ?? 0;
  block[model.perfWinLock] = overrides.winLock ?? 1;
  block[model.perfSleep] = overrides.sleep ?? 4;
  block[model.perfMacSwitch] = overrides.macSwitch ?? model.macSwitchOn;
  const slot = model.effectSlots.find((entry) => entry.mode === 15) ?? model.effectSlots[0]!;
  block[model.perfLightMode] = overrides.lightMode ?? slot.mode;
  block[model.perfLightType] = overrides.lightType ?? 0;
  block[slot.brightness] = model.usesDiscreteBrightness ? 9 : 100;
  block[slot.brightness + 1] = 0x47; // speed 4 << 4 | multicolor nibble 7
  block[model.perfLen - 2] = 0x5a;
  block[model.perfLen - 1] = 0xa5;
  return block;
}

const G75 = getDefaultModel();
const GROUP_B = MODELS.find((model) => model.reportId === 9)!;
const DLX = MODELS.find((model) => !model.usesDiscreteBrightness && model.reportId === 6)!;

describe('generated model registry', () => {
  it('contains 18 models and marks only G75_Pro verified', () => {
    expect(MODELS).toHaveLength(18);
    expect(MODELS.filter((model) => model.verified).map((model) => model.id)).toEqual(['G75_Pro']);
    expect(new Set(MODELS.map((model) => model.id)).size).toBe(18);
    expect(G75.displayName).toBe('G75 Pro');
    expect(G75.reportId).toBe(0x06);
    expect(G75.usesDiscreteBrightness).toBe(true);
    expect(MODEL_DATA_META.generatedBy).toContain('generate-web-data.py');
  });

  it('has internally consistent per-model block lengths, slots and layouts', () => {
    for (const model of MODELS) {
      expect(model.wirelessSignature).toHaveLength(6);
      expect(model.wirelessSignatureHex).toBe(
        model.wirelessSignature.map((byte) => byte.toString(16).padStart(2, '0')).join(''),
      );
      expect(model.reportId === 6 || model.reportId === 9).toBe(true);
      expect(model.keyTableLen).toBe(model.keyRecords * 4);
      expect(model.keyWireLen).toBe(model.keyTableLen + model.keySpace15Len + 2);
      expect(model.keyWireLen).toBeLessThanOrEqual(512);
      expect(model.perfLen).toBe(128);
      expect(model.lightLen === 490 || model.lightLen === 483).toBe(true);
      expect(model.rgbLen).toBe(model.ledCount * 3);
      expect(model.ledCount).toBe(126);
      expect(model.perfLightMode).toBeLessThan(model.perfLen - 2);
      expect(model.effectSlots.length).toBeGreaterThan(0);
      for (const slot of model.effectSlots) {
        expect(slot.brightness + 1).toBeLessThan(model.perfLen - 2);
      }
      for (const slot of model.colorSlots) {
        expect(slot.offset + 3).toBeLessThanOrEqual(model.lightLen);
      }
      expect(model.layout.length).toBeGreaterThan(70);
      for (const key of model.layout) {
        expect(key.slot).toBeLessThan(model.keyRecords);
        expect(key.defaultCode).toHaveLength(4);
        expect(key.defaultFnCode).toHaveLength(4);
      }
    }
  });

  it('keeps registry lookups case-sensitive first then case-insensitive', () => {
    expect(getModel('G75_Pro')?.id).toBe('G75_Pro');
    expect(getModel('g75_pro')?.id).toBe('G75_Pro');
    expect(getModel('does-not-exist')).toBeUndefined();
  });
});

describe('model resolution', () => {
  it('resolves every registered wireless signature and falls back for unknown ones', () => {
    for (const model of MODELS) {
      expect(byWirelessSignature(model.wirelessSignature)?.id).toBe(model.id);
      const resolved = resolveWirelessSignature(model.wirelessSignature);
      expect(resolved.model.id).toBe(model.id);
      expect(resolved.detected).toBe(true);
      expect(resolved.detection).toBe('wireless-signature');
      expect(resolved.signatureHex).toBe(model.wirelessSignatureHex);
    }
    expect(byWirelessSignature([3, 0, 0])).toBeNull();

    const unknown = resolveWirelessSignature([9, 9, 9, 9, 9, 9]);
    expect(unknown.model.id).toBe('G75_Pro');
    expect(unknown.detected).toBe(false);
    expect(unknown.detection).toBe('fallback');
    expect(unknown.signatureHex).toBe('090909090909');

    const missing = resolveWirelessSignature(null);
    expect(missing.model.id).toBe('G75_Pro');
    expect(missing.detected).toBe(false);
    expect(missing.signatureHex).toBeNull();
  });

  it('resolves wired product strings with longest-token matching and fallback', () => {
    expect(fromProductString('MCHOSE G75 Pro')?.id).toBe('G75_Pro');
    expect(fromProductString('Gaming Keyboard')?.id).toBeUndefined();
    expect(resolveWiredProduct('Gaming Keyboard').detected).toBe(false);
    expect(resolveWiredProduct('MCHOSE G75 Pro')).toMatchObject({
      detected: true,
      detection: 'product-string',
      model: { id: 'G75_Pro' },
    });
    expect(fromProductString('MCHOSE K99 V2')?.id).toBe('K99_V2');
    expect(fromProductString('MCHOSE Z75S')?.id).toBe('Z75S');
    expect(fromProductString('MCHOSE Z75')).toBeTruthy();
    expect(fromProductString('G75_V2')).toBeTruthy();
    expect(fromProductString('Compx / MCHOSE 2.4G Wireless')).toBeNull();
    expect(resolveWiredProduct('MCHOSE K99 V2').detected).toBe(true);
    expect(resolveWiredProduct(null).model.id).toBe('G75_Pro');
    expect(resolveWiredProduct('MCHOSE G87').model.id).toBe('G87');
  });

  it('handles compact product-string fallback and ambiguous matches honestly', () => {
    expect(fromProductString('MCHOSEK99V2')?.id).toBe('K99_V2');
    expect(fromProductString('MCHOSEZ75S')?.id).toBe('Z75S');
    // Matches K87 and K99? No: single token "MCHOSEK87K99V2" contains both
    // compact model ids; the longest id wins when unique.
    expect(fromProductString('MCHOSEG87')).toBeTruthy();
    expect(fromProductString('')).toBeNull();
  });
});

describe('lighting metadata and capabilities', () => {
  it('lists supported effects and fixed capababilities for Pinwheel', () => {
    const modes = effectModes(G75);
    expect(modes).toEqual([...modes].sort((a, b) => a - b));
    expect(modes).toContain(0);
    expect(modes).toContain(15);
    expect(modes).toContain(21);
    expect(supportsMode(G75, 15)).toBe(true);
    expect(supportsMode(G75, 21)).toBe(true);
    expect(supportsMode(G75, 6)).toBe(false);
    expect(effectName(15, G75)).toBe('Pinwheel');
    expect(effectLabel(21, G75)).toBe('Custom key colors');
    expect(isCustomEffect(21, G75)).toBe(true);
    expect(isCustomEffect(18, G75)).toBe(false);
    // Live G75 Pro hardware reports lightType=1 with lightMode=18.
    expect(isCustomEffect(18, G75, 1)).toBe(true);
    expect(effectName(18, G75)).toBe('Other lighting effect');
    expect(effectName(18, G75, 1)).toBe('Custom');
    expect(effectLabel(18, G75, 1)).toBe('Custom key colors');
    expect(lightingCapabilities(G75, 15)).toEqual({
      brightness: false,
      speed: false,
      color: false,
      multicolor: false,
    });
    expect(lightingCapabilities(G75, 3)).toEqual({
      brightness: true,
      speed: true,
      color: false,
      multicolor: false,
    });
    expect(lightingCapabilities(G75, 0)).toEqual({
      brightness: false,
      speed: false,
      color: false,
      multicolor: false,
    });
    expect(lightingCapabilities(G75, 6)).toEqual({
      brightness: false,
      speed: false,
      color: false,
      multicolor: false,
    });
    expect(supportsMode(GROUP_B, GROUP_B.customLightMode)).toBe(true);
    expect(lightSlot(G75, 15)).toBe(84);
    expect(lightSlot(G75, 99)).toBeNull();
    expect(colorOffset(G75, 1)).toBe(21);
    expect(colorOffset(G75, 99)).toBeNull();
  });

  it('formats discrete and percentage brightness and sleep', () => {
    expect(brightnessPresets(G75)).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9]);
    expect(brightnessPresets(DLX)).toEqual([0, 20, 40, 60, 80, 100]);
    expect(formatBrightness(G75, 9)).toBe('9 / 9');
    expect(formatBrightness(G75, 100)).toBe('100 (saved level)');
    expect(formatBrightnessCompact(G75, 9)).toBe('9/9');
    expect(formatBrightness(DLX, 60)).toBe('60%');
    expect(formatSleep(0)).toBe('Never');
    expect(formatSleep(4)).toBe('2 min');
  });
});

describe('block decoding', () => {
  it('decodes battery percentage, charging and full flags', () => {
    expect(decodeBattery(Uint8Array.from([64, 0x01]))).toEqual({
      rawPercent: 64,
      statusRaw: 1,
      charging: false,
      full: true,
    });
    expect(decodeBattery(Uint8Array.from([50, 0x10]))).toEqual({
      rawPercent: 50,
      statusRaw: 0x10,
      charging: true,
      full: false,
    });
    expect(() => decodeBattery(Uint8Array.from([64]))).toThrow(/incomplete battery reading/);
  });

  it('validates and decodes the G75 Pro performance block at model offsets', () => {
    const block = perfBlock(G75);
    expect(validatePerformanceBlock(block, G75)).toBeNull();
    const info = decodePerformance(block, G75);
    expect(info.effectMode).toBe(15);
    expect(info.effectName).toBe('Pinwheel');
    expect(info.brightness).toBe(9);
    expect(info.brightnessLabel).toBe('9 / 9');
    expect(info.lightingSpeed).toBe(4);
    expect(info.lightingMulticolor).toBe(true);
    expect(info.pollingRate).toBe('1000 Hz');
    expect(info.latency).toBe('Speed');
    expect(info.latencyMode).toBe(0);
    expect(info.winKeyLocked).toBe(true);
    expect(info.sleepRaw).toBe(4);
    expect(info.sleepMinutes).toBe(2);
    expect(info.macMode).toBe(2);
    expect(info.macModeActive).toBe(true);

    const standard = decodePerformance(
      perfBlock(G75, { latency: 2, macSwitch: 0, winLock: 4, sleep: 0 }),
      G75,
    );
    expect(standard.latency).toBe('Standard');
    expect(standard.latencyMode).toBe(2);
    expect(standard.macModeActive).toBe(false);
    expect(standard.winKeyLocked).toBeNull();
    expect(standard.sleepMinutes).toBeNull();
  });

  it('labels custom lighting from lightType even when the reported mode differs', () => {
    const live = decodePerformance(perfBlock(G75, { lightMode: 18, lightType: 1 }), G75);
    expect(live.effectMode).toBe(18);
    expect(live.lightType).toBe(1);
    expect(live.isCustom).toBe(true);
    expect(live.effectName).toBe('Custom');

    const plain = decodePerformance(perfBlock(G75, { lightMode: 18, lightType: 0 }), G75);
    expect(plain.isCustom).toBe(false);
    expect(plain.effectName).toBe('Other lighting effect');

    const schemaCustom = decodePerformance(perfBlock(G75, { lightMode: 21, lightType: 0 }), G75);
    expect(schemaCustom.isCustom).toBe(true);
    expect(schemaCustom.effectName).toBe('Custom');
  });

  it('decodes group-B and non-discrete models dynamically', () => {
    for (const model of [GROUP_B, DLX]) {
      const block = perfBlock(model);
      expect(validatePerformanceBlock(block, model)).toBeNull();
      const info = decodePerformance(block, model);
      expect(info.pollingRate).toBe(model.perfPolling === null ? 'Auto' : '1000 Hz');
      expect(info.brightnessLabel).toBe('100%');
      expect(info.effectMode).toBe(
        model.effectSlots.find((slot) => slot.mode === 15)?.mode ?? model.effectSlots[0]!.mode,
      );
    }
    const latencyOneModel = MODELS.find((model) => model.supportsLatencyOne);
    if (latencyOneModel) {
      const info = decodePerformance(perfBlock(latencyOneModel, { latency: 1 }), latencyOneModel);
      expect(info.latency).toBe('Low latency');
      expect(info.latencyMode).toBe(1);
    }
  });

  it('rejects performance blocks with wrong size, signature, or out-of-range brightness', () => {
    expect(validatePerformanceBlock(new Uint8Array(127), G75)).toMatch(/unexpected amount of settings data/);
    const noSig = perfBlock(G75);
    noSig[127] = 0;
    expect(validatePerformanceBlock(noSig, G75)).toMatch(/doesn't recognize/);
    const tooBright = perfBlock(G75);
    tooBright[84] = 101;
    expect(validatePerformanceBlock(tooBright, G75)).toMatch(/brightness level this page doesn't understand/);
    expect(() => decodePerformance(new Uint8Array(127), G75)).toThrow(/unexpected amount of settings data/);
    expect(() => decodePerformance(new Uint8Array(128), G75)).toThrow(/doesn't recognize/);
  });

  it('decodes effect colors using model color slots', () => {
    const colors = new Uint8Array(G75.lightLen);
    colors.set([255, 0, 0], 21); // mode 1
    colors.set([0, 255, 128], 42); // mode 2
    const decoded = decodeEffectColors(colors, G75);
    expect(decoded).toHaveLength(G75.colorSlots.length);
    expect(decoded[0]).toEqual({ mode: 1, rgb: [255, 0, 0], hex: '#ff0000' });
    expect(decoded[1]).toEqual({ mode: 2, rgb: [0, 255, 128], hex: '#00ff80' });
    expect(decodeEffectColors(new Uint8Array(GROUP_B.lightLen), GROUP_B)).toHaveLength(
      GROUP_B.colorSlots.length,
    );
  });

  it('decodes per-key RGB channel planes and summarizes non-zero LEDs', () => {
    const rgb = new Uint8Array(G75.rgbLen);
    rgb[0] = 255;
    rgb[G75.ledCount + 5] = 255;
    rgb[2 * G75.ledCount + 10] = 128;
    const leds = decodeLedColors(rgb, G75);
    expect(leds).toHaveLength(126);
    expect(leds[0]!.hex).toBe('#ff0000');
    expect(leds[5]!.hex).toBe('#00ff00');
    expect(leds[10]!.hex).toBe('#000080');
    const summary = summarizeRgb(rgb, G75);
    expect(summary.nonZeroLeds).toBe(3);
    expect(summary.ledCount).toBe(126);
    expect(summary.firstNonZero.map((led) => [led.index, led.hex])).toEqual([
      [0, '#ff0000'],
      [5, '#00ff00'],
      [10, '#000080'],
    ]);
    expect(summary.leds).toHaveLength(126);
    expect(() => summarizeRgb(new Uint8Array(10), G75)).toThrow(/incomplete key-color reading/);
  });

  it('decodes key layers with per-model record counts', () => {
    const table = new Uint8Array(G75.keyTableLen);
    table.set([0, 0, 0, 4], 9 * 4); // A on slot 9
    table.set([0, 0, 0, 5], 34 * 4); // B on slot 34
    const layer = decodeKeyLayer(table, 0, G75);
    expect(layer.layer).toBe(0);
    expect(layer.populated).toBe(2);
    expect(layer.totalRecords).toBe(96);
    expect(layer.aRecordSlots).toEqual([9]);
    expect(layer.records).toHaveLength(96);
    expect(layer.bytes).toHaveLength(384);
    expect(() => decodeKeyLayer(new Uint8Array(10), 0, G75)).toThrow(/incomplete key reading/);

    const g87Table = new Uint8Array(408);
    const g87 = getModel('G87')!;
    const g87Layer = decodeKeyLayer(g87Table, 1, g87);
    expect(g87Layer.totalRecords).toBe(102);
    expect(g87Layer.populated).toBe(0);
  });

  it('describes key-binding records in plain language without guessing unknown actions', () => {
    expect(describeKeyBinding(Uint8Array.from([0, 0, 0, 0]))).toMatchObject({
      kind: 'unassigned',
      label: 'No action',
    });
    expect(describeKeyBinding(Uint8Array.from([0, 0, 0, 4]))).toMatchObject({
      kind: 'hid',
      label: 'A',
      detail: 'Acts as the A key.',
    });
    expect(describeKeyBinding(Uint8Array.from([0, 0, 0, 0x2c]))).toMatchObject({
      kind: 'hid',
      label: 'Space',
      detail: 'Acts as the Space key.',
    });
    expect(describeKeyBinding(Uint8Array.from([3, 2, 1, 7]))).toMatchObject({
      kind: 'macro',
      label: 'Saved macro',
      detail: 'Starts or stops the saved macro each time you press the key.',
    });
    expect(describeKeyBinding(Uint8Array.from([3, 4, 1, 0]))).toMatchObject({
      detail: 'Keeps playing the saved macro while you hold the key.',
    });
    expect(describeKeyBinding(Uint8Array.from([8, 0, 0, 0]))).toMatchObject({ kind: 'custom' });
  });

  it('decodes compact keycode sublabels matching the desktop app', () => {
    expect(decodeKeyCodeShort([0, 0, 0, 0])).toBe('—');
    expect(decodeKeyCodeShort([0, 0, 0, 4])).toBe('A');
    expect(decodeKeyCodeShort([0, 1, 0, 0])).toBe('LCtrl');
    expect(decodeKeyCodeShort([0, 0, 0, 44])).toBe('Space');
    expect(decodeKeyCodeShort([0, 0x2, 0, 0])).toBe('LShft');
    expect(decodeKeyCodeShort([3, 2, 1, 5])).toBe('M5·∞');
    expect(decodeKeyCodeShort([3, 4, 1, 1])).toBe('M1·H');
    expect(decodeKeyCodeShort([13, 0, 0, 0])).toBe('Fn');
    expect(decodeKeyCodeShort([7, 0, 0, 4])).toBe('Bt4');
    expect(decodeKeyCodeShort([8, 2, 0, 0])).toBe('L2.0.0');
    expect(decodeKeyCodeShort([2, 0, 0, 205])).toBe('Play');
    expect(decodeKeyCodeShort([2, 0, 0, 112])).toBe('Bri−');
    expect(decodeKeyCodeShort([2, 0, 1, 146])).toBe('Calc');
    expect(decodeKeyCodeShort([0, 0, 0, 58])).toBe('F1');
    expect(decodeKeyCodeShort([0x11, 0, 0, 0])).toBe('11:00');
  });
});
