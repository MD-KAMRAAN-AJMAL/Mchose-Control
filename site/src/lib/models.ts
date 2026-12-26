/**
 * Model registry lookups, protocol decoding and small shared helpers.
 *
 * The registry itself is generated from the same vendored schema data the
 * desktop app uses (`src/data/models.generated.ts`). Only `G75_Pro` is marked
 * verified; every other entry is schema-derived and explicitly unverified.
 */

import { MODELS, MODEL_DATA_META, type ModelSpec, type PhysicalKey } from '../data/models.generated';
import { rgbHex, toHex } from './hex';

export { MODELS, MODEL_DATA_META };
export type { ModelSpec, PhysicalKey };

export const DEFAULT_MODEL_ID = 'G75_Pro';

const MODEL_BY_ID = new Map(MODELS.map((model) => [model.id, model]));

export function getModel(id: string): ModelSpec | undefined {
  return MODEL_BY_ID.get(id) ?? MODELS.find((model) => model.id.toLowerCase() === id.toLowerCase());
}

export function getDefaultModel(): ModelSpec {
  const model = getModel(DEFAULT_MODEL_ID);
  if (!model) throw new Error('Generated model registry is missing G75_Pro.');
  return model;
}

export function byWirelessSignature(signature: ArrayLike<number>): ModelSpec | null {
  if (signature.length < 6) return null;
  const prefix = [signature[0], signature[1], signature[2], signature[3], signature[4], signature[5]];
  return (
    MODELS.find(
      (model) =>
        model.wirelessSignature.length === 6 &&
        model.wirelessSignature.every((byte, index) => byte === prefix[index]),
    ) ?? null
  );
}

function upperTokens(input: string): string[] {
  return input
    .toUpperCase()
    .replaceAll('Z75S', 'Z75_S')
    .split(/[^A-Z0-9]+/)
    .filter((part) => part.length > 0);
}

function containsSubsequence(haystack: readonly string[], needle: readonly string[]): boolean {
  let needleIndex = 0;
  for (const token of haystack) {
    if (needle[needleIndex] === token) {
      needleIndex += 1;
      if (needleIndex === needle.length) return true;
    }
  }
  return false;
}

/**
 * Faithful port of `ModelSpec::from_product_string` from `src/model.rs`.
 * Returns null for unknown or ambiguous names so callers can use the
 * unverified G75 Pro fallback (`detected = false`).
 */
export function fromProductString(product: string): ModelSpec | null {
  const productTokens = upperTokens(product);
  const matched: Array<{ model: ModelSpec; length: number }> = [];
  for (const model of MODELS) {
    const needle = upperTokens(model.id);
    if (needle.length === 0 || productTokens.length < needle.length) continue;
    if (containsSubsequence(productTokens, needle)) {
      matched.push({ model, length: needle.length });
    }
  }
  if (matched.length > 0) {
    const maxLen = Math.max(...matched.map((entry) => entry.length));
    const best = matched.filter((entry) => entry.length === maxLen).map((entry) => entry.model);
    return best.length === 1 ? best[0]! : null;
  }

  const compactProduct = productTokens.join('');
  const compactMatches: Array<{ model: ModelSpec; length: number }> = [];
  for (const model of MODELS) {
    const needle = [...model.id].filter((ch) => /[A-Za-z0-9]/.test(ch)).join('').toUpperCase();
    if (needle.length === 0 || !compactProduct.includes(needle)) continue;
    compactMatches.push({ model, length: needle.length });
  }
  if (compactMatches.length === 0) return null;
  const maxLen = Math.max(...compactMatches.map((entry) => entry.length));
  const best = compactMatches.filter((entry) => entry.length === maxLen).map((entry) => entry.model);
  return best.length === 1 ? best[0]! : null;
}

export type DetectionSource = 'wireless-signature' | 'product-string' | 'fallback';

export interface ResolvedModel {
  model: ModelSpec;
  detected: boolean;
  detection: DetectionSource;
  /** Lowercase hex of the six signature bytes, when wireless signature bytes were supplied. */
  signatureHex: string | null;
}

export function resolveWirelessSignature(signature: ArrayLike<number> | null): ResolvedModel {
  const signatureHex =
    signature && signature.length >= 6
      ? toHex(Uint8Array.from({ length: 6 }, (_, index) => signature[index]!))
      : null;
  const match = signature ? byWirelessSignature(signature) : null;
  if (match) {
    return { model: match, detected: true, detection: 'wireless-signature', signatureHex };
  }
  return {
    model: getDefaultModel(),
    detected: false,
    detection: 'fallback',
    signatureHex,
  };
}

export function resolveWiredProduct(product: string | null | undefined): ResolvedModel {
  const match = product ? fromProductString(product) : null;
  if (match) {
    return { model: match, detected: true, detection: 'product-string', signatureHex: null };
  }
  return {
    model: getDefaultModel(),
    detected: false,
    detection: 'fallback',
    signatureHex: null,
  };
}

export function supportsMode(model: ModelSpec, mode: number): boolean {
  return (
    mode === 0 ||
    mode === model.customLightMode ||
    model.effectSlots.some((slot) => slot.mode === mode)
  );
}

export function lightSlot(model: ModelSpec, mode: number): number | null {
  return model.effectSlots.find((slot) => slot.mode === mode)?.brightness ?? null;
}

export function colorOffset(model: ModelSpec, mode: number): number | null {
  return model.colorSlots.find((slot) => slot.mode === mode)?.offset ?? null;
}

export function effectModes(model: ModelSpec): number[] {
  const modes = new Set<number>([0, model.customLightMode]);
  for (const slot of model.effectSlots) modes.add(slot.mode);
  return [...modes].sort((a, b) => a - b);
}

/**
 * Custom per-key lighting is selected either by the model's schema custom
 * mode or by the protocol `lightType` flag (`1`). Live G75 Pro hardware has
 * been observed reporting `lightType = 1` with `lightMode = 18` rather than
 * the schema's custom mode `21`.
 */
export function isCustomEffect(mode: number, model: ModelSpec, lightType = 0): boolean {
  return mode === model.customLightMode || lightType === 1;
}

export function effectName(mode: number, model: ModelSpec, lightType = 0): string {
  if (isCustomEffect(mode, model, lightType)) return 'Custom';
  switch (mode) {
    case 0:
      return 'Off';
    case 1:
      return 'Steady';
    case 2:
      return 'Breathing';
    case 3:
      return 'Rainbow';
    case 4:
      return 'Reactive';
    case 5:
      return 'Rain';
    case 6:
      return 'Rainbow Wheel';
    case 7:
      return 'Ripple';
    case 8:
      return 'Stars';
    case 10:
      return 'Stream';
    case 11:
      return 'Wave';
    case 12:
      return 'Shadow';
    case 13:
    case 14:
      return 'Sine';
    case 15:
      return 'Pinwheel';
    case 16:
      return 'Waterfall';
    case 17:
      return 'Bloom';
    default:
      return 'Other lighting effect';
  }
}

export function effectLabel(mode: number, model: ModelSpec, lightType = 0): string {
  if (isCustomEffect(mode, model, lightType)) return 'Custom key colors';
  return effectName(mode, model, lightType);
}

export interface LightingCapabilities {
  brightness: boolean;
  speed: boolean;
  color: boolean;
  multicolor: boolean;
}

/** Mirrors `lighting_capabilities` in `src/services/keyboard.rs`. */
export function lightingCapabilities(model: ModelSpec, mode: number): LightingCapabilities {
  if (!supportsMode(model, mode)) {
    return { brightness: false, speed: false, color: false, multicolor: false };
  }
  const fixed = new Set([0, 15, 17, 19, 21]);
  const noSpeed = new Set([0, 1, 15, 17, 19, 21]);
  const noColor = new Set([0, 3, 6, 15, 16, 17]);
  const color = !noColor.has(mode);
  return {
    brightness: !fixed.has(mode),
    speed: !noSpeed.has(mode),
    color,
    multicolor: color,
  };
}

export function brightnessPresets(model: ModelSpec): number[] {
  return model.usesDiscreteBrightness ? [1, 2, 3, 4, 5, 6, 7, 8, 9] : [0, 20, 40, 60, 80, 100];
}

export function formatBrightness(model: ModelSpec, value: number): string {
  if (model.usesDiscreteBrightness) {
    return value >= 1 && value <= 9 ? `${value} / 9` : `${value} (saved level)`;
  }
  return `${value}%`;
}

export function formatBrightnessCompact(model: ModelSpec, value: number): string {
  if (model.usesDiscreteBrightness) {
    return value >= 1 && value <= 9 ? `${value}/9` : `${value} (saved)`;
  }
  return `${value}%`;
}

export function formatSleep(raw: number): string {
  return raw === 0 ? 'Never' : `${Math.floor(raw / 2)} min`;
}

export function validatePerformanceBlock(
  block: Uint8Array,
  model: ModelSpec,
): string | null {
  if (block.length !== model.perfLen) {
    return 'Your keyboard sent an unexpected amount of settings data, so the settings could not be read.';
  }
  const fixAt = model.perfLen - 2;
  if (block[fixAt] !== 0x5a || block[fixAt + 1] !== 0xa5) {
    return "Your keyboard sent settings data this page doesn't recognize.";
  }
  if (block.length <= model.perfLightMode) {
    return 'The settings data from your keyboard is incomplete.';
  }
  const mode = block[model.perfLightMode]!;
  const slot = lightSlot(model, mode);
  if (slot !== null && slot < block.length && block[slot]! > 100) {
    return "Your keyboard reported a brightness level this page doesn't understand.";
  }
  return null;
}

export function validateLightingModeMutation(
  original: Uint8Array,
  updated: Uint8Array,
  model: ModelSpec,
  targetMode: number,
): string | null {
  const originalError = validatePerformanceBlock(original, model);
  if (originalError) return originalError;
  const updatedError = validatePerformanceBlock(updated, model);
  if (updatedError) return updatedError;
  if (!supportsMode(model, targetMode)) {
    return `Lighting effect ${targetMode} is not supported by ${model.displayName}.`;
  }
  const expectedLightType = targetMode === model.customLightMode ? 1 : 0;
  if (updated[model.perfLightType] !== expectedLightType) {
    return 'Refusing lighting mode change with an unexpected light-type byte.';
  }
  if (updated[model.perfLightMode] !== targetMode) {
    return 'Refusing lighting mode change with an unexpected light-mode byte.';
  }
  for (let index = 0; index < original.length; index += 1) {
    if (index === model.perfLightType || index === model.perfLightMode) continue;
    if (updated[index] !== original[index]) {
      return 'Refusing lighting mode change that modifies other settings.';
    }
  }
  return null;
}

export function applyLightingModeToBlock(
  original: Uint8Array,
  model: ModelSpec,
  targetMode: number,
): Uint8Array {
  const originalError = validatePerformanceBlock(original, model);
  if (originalError) throw new Error(originalError);
  if (!supportsMode(model, targetMode)) {
    throw new Error(`Lighting effect ${targetMode} is not supported by ${model.displayName}.`);
  }
  const updated = original.slice();
  updated[model.perfLightType] = targetMode === model.customLightMode ? 1 : 0;
  updated[model.perfLightMode] = targetMode;
  const mutationError = validateLightingModeMutation(original, updated, model, targetMode);
  if (mutationError) throw new Error(mutationError);
  return updated;
}

export interface BatteryInfo {
  rawPercent: number;
  statusRaw: number;
  charging: boolean;
  full: boolean;
}

export function decodeBattery(block: Uint8Array): BatteryInfo {
  if (block.length < 2) throw new Error('The keyboard sent an incomplete battery reading.');
  const rawPercent = block[0]!;
  const statusRaw = block[1]!;
  return {
    rawPercent,
    statusRaw,
    charging: (statusRaw >> 4) === 1,
    full: (statusRaw & 0x0f) !== 0,
  };
}

export interface PerformanceInfo {
  effectName: string;
  effectMode: number;
  /** Raw `lightType` byte; `1` selects custom per-key lighting. */
  lightType: number;
  /** True when the keyboard reports custom per-key lighting. */
  isCustom: boolean;
  /** True when the model's schema includes the reported effect mode. */
  effectSupported: boolean;
  brightness: number;
  brightnessLabel: string;
  lightingSpeed: number;
  lightingMulticolor: boolean;
  pollingRate: string;
  latency: string;
  latencyMode: number;
  winKeyLocked: boolean | null;
  sleepRaw: number;
  sleepMinutes: number | null;
  macMode: number;
  macModeActive: boolean;
}

export function decodePerformance(block: Uint8Array, model: ModelSpec): PerformanceInfo {
  const error = validatePerformanceBlock(block, model);
  if (error) throw new Error(error);

  const mode = block[model.perfLightMode]!;
  const lightType = block[model.perfLightType] ?? 0;
  const isCustom = isCustomEffect(mode, model, lightType);
  const activeSlot = lightSlot(model, mode);
  const fallbackSlot = lightSlot(model, 1);
  const brightnessSlot = activeSlot ?? fallbackSlot;
  const brightness = brightnessSlot !== null ? (block[brightnessSlot] ?? 0) : 0;
  const packedMode = activeSlot !== null ? (block[activeSlot + 1] ?? 0) : 0;
  const hi = packedMode >> 4;
  const lo = packedMode & 0x0f;
  const lightingSpeed = Math.min(hi <= 4 ? hi : lo, 4);
  const lightingMulticolor = (hi <= 4 ? lo : hi) === 7;

  let pollingRate = 'Auto';
  if (model.perfPolling !== null) {
    const raw = block[model.perfPolling] ?? 0;
    pollingRate =
      raw === 1 ? '250 Hz' : raw === 2 ? '500 Hz' : raw === 3 ? '1000 Hz' : 'Unknown';
  }

  const rawLatency = block[model.perfLatency] ?? 0;
  let latency = 'Standard';
  let latencyMode = 2;
  if (rawLatency === 0) {
    latency = 'Speed';
    latencyMode = 0;
  } else if (rawLatency === 1 && model.supportsLatencyOne) {
    latency = 'Low latency';
    latencyMode = 1;
  }

  const macMode = block[model.perfMacSwitch] ?? 0;
  const rawWinLock = block[model.perfWinLock] ?? 0;
  const winKeyLocked = rawWinLock === 0 ? false : rawWinLock === 1 ? true : null;
  const sleepRaw = block[model.perfSleep] ?? 0;

  return {
    effectName: effectName(mode, model, lightType),
    effectMode: mode,
    lightType,
    isCustom,
    effectSupported: supportsMode(model, mode),
    brightness,
    brightnessLabel: formatBrightness(model, brightness),
    lightingSpeed,
    lightingMulticolor,
    pollingRate,
    latency,
    latencyMode,
    winKeyLocked,
    sleepRaw,
    sleepMinutes: sleepRaw === 0 ? null : Math.floor(sleepRaw / 2),
    macMode,
    macModeActive: macMode === model.macSwitchOn,
  };
}

export interface EffectColor {
  mode: number;
  rgb: [number, number, number];
  hex: string;
}

export function decodeEffectColors(colorsRaw: Uint8Array, model: ModelSpec): EffectColor[] {
  return model.colorSlots.map((slot) => {
    const offset = slot.offset;
    const r = colorsRaw[offset] ?? 0;
    const g = colorsRaw[offset + 1] ?? 0;
    const b = colorsRaw[offset + 2] ?? 0;
    return { mode: slot.mode, rgb: [r, g, b], hex: rgbHex(r, g, b) };
  });
}

export interface LedColor {
  index: number;
  rgb: [number, number, number];
  hex: string;
}

export function decodeLedColors(rgb: Uint8Array, model: ModelSpec): LedColor[] {
  const count = model.ledCount;
  const out: LedColor[] = [];
  for (let index = 0; index < count; index += 1) {
    const r = rgb[index] ?? 0;
    const g = rgb[count + index] ?? 0;
    const b = rgb[2 * count + index] ?? 0;
    out.push({ index, rgb: [r, g, b], hex: rgbHex(r, g, b) });
  }
  return out;
}

export interface RgbSummary {
  nonZeroLeds: number;
  ledCount: number;
  firstNonZero: LedColor[];
  leds: LedColor[];
}

export function summarizeRgb(rgb: Uint8Array, model: ModelSpec): RgbSummary {
  if (rgb.length < model.rgbLen) {
    throw new Error('The keyboard sent an incomplete key-color reading.');
  }
  const leds = decodeLedColors(rgb, model);
  const nonZero = leds.filter((led) => led.rgb.some((channel) => channel !== 0));
  return {
    nonZeroLeds: nonZero.length,
    ledCount: model.ledCount,
    firstNonZero: nonZero.slice(0, 16),
    leds,
  };
}

export interface KeyLayerInfo {
  layer: number;
  populated: number;
  totalRecords: number;
  aRecordSlots: number[];
  records: Uint8Array[];
  bytes: Uint8Array;
}

export function decodeKeyLayer(
  payload: Uint8Array,
  layer: number,
  model: ModelSpec,
): KeyLayerInfo {
  const tableLen = model.keyTableLen;
  if (payload.length < tableLen) {
    throw new Error('The keyboard sent an incomplete key reading.');
  }
  const bytes = payload.slice(0, tableLen);
  const records: Uint8Array[] = [];
  let populated = 0;
  const aRecordSlots: number[] = [];
  for (let slot = 0; slot < tableLen / 4; slot += 1) {
    const record = bytes.slice(slot * 4, slot * 4 + 4);
    records.push(record);
    if (record.some((byte) => byte !== 0)) populated += 1;
    if (record[0] === 0 && record[1] === 0 && record[2] === 0 && record[3] === 0x04) {
      aRecordSlots.push(slot);
    }
  }
  return { layer, populated, totalRecords: tableLen / 4, aRecordSlots, records, bytes };
}

export interface KeyBindingDescription {
  kind: 'unassigned' | 'hid' | 'macro' | 'custom';
  label: string;
  detail: string;
  hex: string;
}

const BASIC_HID: Record<number, string> = {
  0x04: 'A',
  0x05: 'B',
  0x06: 'C',
  0x07: 'D',
  0x08: 'E',
  0x09: 'F',
  0x0a: 'G',
  0x0b: 'H',
  0x0c: 'I',
  0x0d: 'J',
  0x0e: 'K',
  0x0f: 'L',
  0x10: 'M',
  0x11: 'N',
  0x12: 'O',
  0x13: 'P',
  0x14: 'Q',
  0x15: 'R',
  0x16: 'S',
  0x17: 'T',
  0x18: 'U',
  0x19: 'V',
  0x1a: 'W',
  0x1b: 'X',
  0x1c: 'Y',
  0x1d: 'Z',
  0x1e: '1',
  0x1f: '2',
  0x20: '3',
  0x21: '4',
  0x22: '5',
  0x23: '6',
  0x24: '7',
  0x25: '8',
  0x26: '9',
  0x27: '0',
  0x28: 'Enter',
  0x29: 'Esc',
  0x2a: 'Backspace',
  0x2b: 'Tab',
  0x2c: 'Space',
  0x2d: '-',
  0x2e: '=',
  0x2f: '[',
  0x30: ']',
  0x31: '\\\\',
  0x33: ';',
  0x34: "'",
  0x35: '`',
  0x36: ',',
  0x37: '.',
  0x38: '/',
  0x39: 'Caps Lock',
};

export function describeKeyBinding(record: Uint8Array): KeyBindingDescription {
  const hex = [...record].map((byte) => byte.toString(16).padStart(2, '0')).join(' ');
  if (record.every((byte) => byte === 0)) {
    return { kind: 'unassigned', label: 'No action', detail: 'Nothing is assigned to this key here.', hex };
  }
  if (record[0] === 0 && record[1] === 0 && record[2] === 0) {
    const usage = record[3] ?? 0;
    const name = BASIC_HID[usage];
    return {
      kind: 'hid',
      label: name ?? 'Key press',
      detail: name
        ? `Acts as the ${name} key.`
        : "This key presses something this preview can't name yet.",
      hex,
    };
  }
  if (record[0] === 0x03) {
    const mode = record[1] ?? 0;
    const detail =
      mode === 2
        ? 'Starts or stops the saved macro each time you press the key.'
        : mode === 4
          ? 'Keeps playing the saved macro while you hold the key.'
          : 'Plays the saved macro once each time you press the key.';
    return {
      kind: 'macro',
      label: 'Saved macro',
      detail,
      hex,
    };
  }
  return {
    kind: 'custom',
    label: 'Other action',
    detail: "This key uses an action this preview can't describe yet.",
    hex,
  };
}

/** Maps a decoded key binding to a printable HID usage when it is a basic key. */
export function basicHidUsageLabel(usage: number): string | null {
  return BASIC_HID[usage] ?? null;
}
