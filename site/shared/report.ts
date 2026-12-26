/**
 * Shared diagnostics report schema.
 *
 * This module is imported by both the static site and the Cloudflare Worker.
 * It contains no secrets, no write helpers, and no protocol payloads — only
 * the minimal structured report that a user may explicitly choose to share.
 */

export const SITE_VERSION = '1.0.0';
export const REPORT_SCHEMA_VERSION = 2;
export const MAX_REPORT_BODY_BYTES = 16 * 1024;

export const PROBE_IDS = [
  'signature',
  'battery',
  'performance',
  'lightingColors',
  'keyLayer0',
  'keyLayer1',
  'keyLayer2',
  'rgb',
  'macro',
] as const;

export type ProbeId = (typeof PROBE_IDS)[number];
export type ProbeStatus = 'pass' | 'fail' | 'skipped';
export type ProbeOutcome = ProbeStatus;
export type TransportKind = 'receiver' | 'wired';
export type ReportStatus = 'passed' | 'partial' | 'failed';
export type DetectionSource = 'wireless-signature' | 'product-string' | 'fallback';

export const BROWSER_FAMILIES = [
  'Chrome',
  'Edge',
  'Opera',
  'Chromium',
  'Other Chromium',
  'Unknown',
] as const;
export type BrowserFamily = (typeof BROWSER_FAMILIES)[number];

export const OS_FAMILIES = [
  'macOS',
  'Windows',
  'Linux',
  'ChromeOS',
  'Android',
  'iOS',
  'Other',
  'Unknown',
] as const;
export type OsFamily = (typeof OS_FAMILIES)[number];

export const TRANSPORTS: readonly TransportKind[] = ['receiver', 'wired'];
export const REPORT_STATUSES: readonly ReportStatus[] = ['passed', 'partial', 'failed'];
export const DETECTION_SOURCES: readonly DetectionSource[] = [
  'wireless-signature',
  'product-string',
  'fallback',
];
export const PROBE_STATUSES: readonly ProbeStatus[] = ['pass', 'fail', 'skipped'];

export interface SharedProbeResult {
  id: ProbeId;
  /** Human-readable read-only command label, for example "0x05" or "feature 0x84". */
  command: string;
  status: ProbeStatus;
  expectedBytes: number;
  receivedBytes: number | null;
  packetsExpected: number | null;
  packetsReceived: number | null;
  attempts: number;
  elapsedMs: number;
  error?: string;
}

export interface SharedBattery {
  rawPercent: number;
  statusRaw: number;
  charging: boolean;
  full: boolean;
}

export const LIGHTING_MODE_ANSWERS = ['yes', 'no', 'error'] as const;
export type LightingModeAnswer = (typeof LIGHTING_MODE_ANSWERS)[number];

export interface SharedLightingModeTest {
  fromMode: number;
  fromLightType: number;
  toMode: number;
  toLightType: number;
  readbackMatched: boolean;
  answer: LightingModeAnswer;
  restored: boolean;
  restoreVerified: boolean;
  elapsedMs: number;
  error?: string;
}

export interface SharedPerformance {
  effectName: string;
  effectMode: number;
  lightType: number;
  isCustom: boolean;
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

export interface SharedColor {
  mode: number;
  hex: string;
}

export interface SharedKeyLayer {
  layer: number;
  populated: number;
  totalRecords: number;
  aRecordSlots: number[];
}

export interface SharedLedColor {
  index: number;
  hex: string;
}

export interface SharedRgb {
  nonZeroLeds: number;
  ledCount: number;
  firstNonZero: SharedLedColor[];
}

export interface SharedSnapshot {
  battery: SharedBattery | null;
  performance: SharedPerformance | null;
  lightingColors: SharedColor[];
  keyLayers: SharedKeyLayer[];
  rgb: SharedRgb | null;
  macro: { entries: number } | null;
}

export interface SharedModelResolution {
  id: string;
  displayName: string;
  verified: boolean;
  detection: DetectionSource;
  detected: boolean;
  /** First six signature bytes as lowercase hex, when a wireless signature was read. */
  signatureHex: string | null;
}

export interface SharedDiagnosticReport {
  schemaVersion: typeof REPORT_SCHEMA_VERSION;
  siteVersion: string;
  generatedAt: string;
  browser: {
    family: BrowserFamily;
    major: string | null;
  };
  os: OsFamily;
  transport: TransportKind;
  status: ReportStatus;
  model: SharedModelResolution;
  probes: SharedProbeResult[];
  snapshot: SharedSnapshot;
  lightingModeTest?: SharedLightingModeTest;
}

export type ValidationResult =
  | { ok: true; report: SharedDiagnosticReport }
  | { ok: false; errors: string[] };

const HEX_COLOR = /^#[0-9a-f]{6}$/;
const HEX12 = /^[0-9a-f]{12}$/;
const PRINTABLE = /^[\x20-\x7E]{1,32}$/;

function isRecord(value: unknown): value is Record<string, unknown> {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return false;
  const proto = Object.getPrototypeOf(value);
  return proto === Object.prototype || proto === null;
}

class Validator {
  readonly errors: string[] = [];

  fail(path: string, message: string): undefined {
    if (this.errors.length < 20) this.errors.push(`${path}: ${message}`);
    return undefined;
  }

  exactKeys(
    value: Record<string, unknown>,
    path: string,
    required: readonly string[],
    optional: readonly string[] = [],
  ): boolean {
    let ok = true;
    for (const key of required) {
      if (!Object.hasOwn(value, key)) {
        this.fail(`${path}.${key}`, 'is required');
        ok = false;
      }
    }
    for (const key of Object.keys(value)) {
      if (!required.includes(key) && !optional.includes(key)) {
        this.fail(`${path}.${key}`, 'is not an allowed field');
        ok = false;
      }
    }
    return ok;
  }

  string(value: unknown, path: string, min: number, max: number): string | undefined {
    if (typeof value !== 'string') return this.fail(path, 'must be a string');
    if (value.length < min || value.length > max) {
      return this.fail(path, `length must be between ${min} and ${max}`);
    }
    return value;
  }

  pattern(value: unknown, path: string, regex: RegExp, hint: string): string | undefined {
    if (typeof value !== 'string' || !regex.test(value)) {
      return this.fail(path, hint);
    }
    return value;
  }

  int(value: unknown, path: string, min: number, max: number): number | undefined {
    if (typeof value !== 'number' || !Number.isInteger(value)) {
      return this.fail(path, 'must be an integer');
    }
    if (value < min || value > max) {
      return this.fail(path, `must be between ${min} and ${max}`);
    }
    return value;
  }

  bool(value: unknown, path: string): boolean | undefined {
    if (typeof value !== 'boolean') return this.fail(path, 'must be a boolean');
    return value;
  }

  oneOf<T extends string>(value: unknown, path: string, allowed: readonly T[]): T | undefined {
    if (typeof value !== 'string' || !allowed.includes(value as T)) {
      return this.fail(path, `must be one of ${allowed.join(', ')}`);
    }
    return value as T;
  }

  array(value: unknown, path: string, max: number): unknown[] | undefined {
    if (!Array.isArray(value)) return this.fail(path, 'must be an array');
    if (value.length > max) return this.fail(path, `must contain at most ${max} items`);
    return value;
  }

  object(value: unknown, path: string): Record<string, unknown> | undefined {
    if (!isRecord(value)) return this.fail(path, 'must be an object');
    return value;
  }
}

function validateProbe(v: Validator, raw: unknown, path: string): SharedProbeResult | undefined {
  const obj = v.object(raw, path);
  if (!obj) return undefined;
  v.exactKeys(obj, path, [
    'id',
    'command',
    'status',
    'expectedBytes',
    'receivedBytes',
    'packetsExpected',
    'packetsReceived',
    'attempts',
    'elapsedMs',
  ], ['error']);

  const id = v.oneOf(obj.id, `${path}.id`, PROBE_IDS);
  const command = v.pattern(obj.command, `${path}.command`, PRINTABLE, 'must be a printable command label (1–32 chars)');
  const status = v.oneOf(obj.status, `${path}.status`, PROBE_STATUSES);
  const expectedBytes = v.int(obj.expectedBytes, `${path}.expectedBytes`, 0, 4096);
  const receivedBytes =
    obj.receivedBytes === null ? null : v.int(obj.receivedBytes, `${path}.receivedBytes`, 0, 4096);
  const packetsExpected =
    obj.packetsExpected === null ? null : v.int(obj.packetsExpected, `${path}.packetsExpected`, 0, 128);
  const packetsReceived =
    obj.packetsReceived === null ? null : v.int(obj.packetsReceived, `${path}.packetsReceived`, 0, 128);
  const attempts = v.int(obj.attempts, `${path}.attempts`, 0, 100);
  const elapsedMs = v.int(obj.elapsedMs, `${path}.elapsedMs`, 0, 600_000);
  let error: string | undefined;
  const hasError = Object.hasOwn(obj, 'error') && obj.error !== undefined;
  if (hasError) {
    error = v.string(obj.error, `${path}.error`, 1, 300);
  }

  if (status === 'fail' && !hasError) {
    v.fail(`${path}.error`, 'is required when status is fail');
  }

  if (
    id === undefined ||
    command === undefined ||
    status === undefined ||
    expectedBytes === undefined ||
    receivedBytes === undefined ||
    packetsExpected === undefined ||
    packetsReceived === undefined ||
    attempts === undefined ||
    elapsedMs === undefined ||
    (status === 'fail' && error === undefined) ||
    (hasError && error === undefined)
  ) {
    return undefined;
  }

  const result: SharedProbeResult = {
    id,
    command,
    status,
    expectedBytes,
    receivedBytes,
    packetsExpected,
    packetsReceived,
    attempts,
    elapsedMs,
  };
  if (error !== undefined) result.error = error;
  return result;
}

function validateSnapshot(v: Validator, raw: unknown): SharedSnapshot | undefined {
  const obj = v.object(raw, 'snapshot');
  if (!obj) return undefined;
  v.exactKeys(obj, 'snapshot', [
    'battery',
    'performance',
    'lightingColors',
    'keyLayers',
    'rgb',
    'macro',
  ]);

  let battery: SharedBattery | null = null;
  if (obj.battery !== null) {
    const b = v.object(obj.battery, 'snapshot.battery');
    if (b) {
      v.exactKeys(b, 'snapshot.battery', ['rawPercent', 'statusRaw', 'charging', 'full']);
      const rawPercent = v.int(b.rawPercent, 'snapshot.battery.rawPercent', 0, 255);
      const statusRaw = v.int(b.statusRaw, 'snapshot.battery.statusRaw', 0, 255);
      const charging = v.bool(b.charging, 'snapshot.battery.charging');
      const full = v.bool(b.full, 'snapshot.battery.full');
      if (rawPercent !== undefined && statusRaw !== undefined && charging !== undefined && full !== undefined) {
        battery = { rawPercent, statusRaw, charging, full };
      }
    }
  }

  let performance: SharedPerformance | null = null;
  if (obj.performance !== null) {
    const p = v.object(obj.performance, 'snapshot.performance');
    if (p) {
      v.exactKeys(p, 'snapshot.performance', [
        'effectName',
        'effectMode',
        'lightType',
        'isCustom',
        'effectSupported',
        'brightness',
        'brightnessLabel',
        'lightingSpeed',
        'lightingMulticolor',
        'pollingRate',
        'latency',
        'latencyMode',
        'winKeyLocked',
        'sleepRaw',
        'sleepMinutes',
        'macMode',
        'macModeActive',
      ]);
      const effectName = v.string(p.effectName, 'snapshot.performance.effectName', 1, 32);
      const effectMode = v.int(p.effectMode, 'snapshot.performance.effectMode', 0, 255);
      const lightType = v.int(p.lightType, 'snapshot.performance.lightType', 0, 255);
      const isCustom = v.bool(p.isCustom, 'snapshot.performance.isCustom');
      const effectSupported = v.bool(p.effectSupported, 'snapshot.performance.effectSupported');
      const brightness = v.int(p.brightness, 'snapshot.performance.brightness', 0, 255);
      const brightnessLabel = v.string(p.brightnessLabel, 'snapshot.performance.brightnessLabel', 1, 16);
      const lightingSpeed = v.int(p.lightingSpeed, 'snapshot.performance.lightingSpeed', 0, 4);
      const lightingMulticolor = v.bool(p.lightingMulticolor, 'snapshot.performance.lightingMulticolor');
      const pollingRate = v.string(p.pollingRate, 'snapshot.performance.pollingRate', 1, 16);
      const latency = v.string(p.latency, 'snapshot.performance.latency', 1, 24);
      const latencyMode = v.int(p.latencyMode, 'snapshot.performance.latencyMode', 0, 2);
      const winKeyLocked =
        p.winKeyLocked === null ? null : v.bool(p.winKeyLocked, 'snapshot.performance.winKeyLocked');
      const sleepRaw = v.int(p.sleepRaw, 'snapshot.performance.sleepRaw', 0, 255);
      const sleepMinutes =
        p.sleepMinutes === null ? null : v.int(p.sleepMinutes, 'snapshot.performance.sleepMinutes', 0, 255);
      const macMode = v.int(p.macMode, 'snapshot.performance.macMode', 0, 255);
      const macModeActive = v.bool(p.macModeActive, 'snapshot.performance.macModeActive');
      if (
        effectName !== undefined &&
        effectMode !== undefined &&
        lightType !== undefined &&
        isCustom !== undefined &&
        effectSupported !== undefined &&
        brightness !== undefined &&
        brightnessLabel !== undefined &&
        lightingSpeed !== undefined &&
        lightingMulticolor !== undefined &&
        pollingRate !== undefined &&
        latency !== undefined &&
        latencyMode !== undefined &&
        winKeyLocked !== undefined &&
        sleepRaw !== undefined &&
        sleepMinutes !== undefined &&
        macMode !== undefined &&
        macModeActive !== undefined
      ) {
        performance = {
          effectName,
          effectMode,
          lightType,
          isCustom,
          effectSupported,
          brightness,
          brightnessLabel,
          lightingSpeed,
          lightingMulticolor,
          pollingRate,
          latency,
          latencyMode,
          winKeyLocked,
          sleepRaw,
          sleepMinutes,
          macMode,
          macModeActive,
        };
      }
    }
  }

  const lightingColors: SharedColor[] = [];
  const rawColors = v.array(obj.lightingColors, 'snapshot.lightingColors', 32);
  if (rawColors) {
    rawColors.forEach((entry, index) => {
      const path = `snapshot.lightingColors[${index}]`;
      const c = v.object(entry, path);
      if (!c) return;
      v.exactKeys(c, path, ['mode', 'hex']);
      const mode = v.int(c.mode, `${path}.mode`, 0, 255);
      const hex = v.pattern(c.hex, `${path}.hex`, HEX_COLOR, 'must be a lowercase #rrggbb value');
      if (mode !== undefined && hex !== undefined) lightingColors.push({ mode, hex });
    });
  }

  const keyLayers: SharedKeyLayer[] = [];
  const rawLayers = v.array(obj.keyLayers, 'snapshot.keyLayers', 3);
  if (rawLayers) {
    const seenLayers = new Set<number>();
    rawLayers.forEach((entry, index) => {
      const path = `snapshot.keyLayers[${index}]`;
      const l = v.object(entry, path);
      if (!l) return;
      v.exactKeys(l, path, ['layer', 'populated', 'totalRecords', 'aRecordSlots']);
      const layer = v.int(l.layer, `${path}.layer`, 0, 2);
      const populated = v.int(l.populated, `${path}.populated`, 0, 128);
      const totalRecords = v.int(l.totalRecords, `${path}.totalRecords`, 1, 128);
      const rawSlots = v.array(l.aRecordSlots, `${path}.aRecordSlots`, 128);
      if (layer !== undefined) {
        if (seenLayers.has(layer)) {
          v.fail(`${path}.layer`, 'duplicates another layer entry');
          return;
        }
        seenLayers.add(layer);
      }
      if (layer === undefined || populated === undefined || totalRecords === undefined || !rawSlots) return;
      if (populated > totalRecords) {
        v.fail(`${path}.populated`, 'cannot exceed totalRecords');
        return;
      }
      const aRecordSlots: number[] = [];
      let slotsOk = true;
      rawSlots.forEach((slot, slotIndex) => {
        const parsed = v.int(slot, `${path}.aRecordSlots[${slotIndex}]`, 0, 127);
        if (parsed === undefined) {
          slotsOk = false;
          return;
        }
        if (parsed >= totalRecords) {
          v.fail(`${path}.aRecordSlots[${slotIndex}]`, 'must be smaller than totalRecords');
          slotsOk = false;
          return;
        }
        aRecordSlots.push(parsed);
      });
      if (slotsOk) keyLayers.push({ layer, populated, totalRecords, aRecordSlots });
    });
  }

  let rgb: SharedRgb | null = null;
  if (obj.rgb !== null) {
    const r = v.object(obj.rgb, 'snapshot.rgb');
    if (r) {
      v.exactKeys(r, 'snapshot.rgb', ['nonZeroLeds', 'ledCount', 'firstNonZero']);
      const nonZeroLeds = v.int(r.nonZeroLeds, 'snapshot.rgb.nonZeroLeds', 0, 256);
      const ledCount = v.int(r.ledCount, 'snapshot.rgb.ledCount', 1, 256);
      const rawFirst = v.array(r.firstNonZero, 'snapshot.rgb.firstNonZero', 16);
      const firstNonZero: SharedLedColor[] = [];
      if (rawFirst) {
        rawFirst.forEach((entry, index) => {
          const path = `snapshot.rgb.firstNonZero[${index}]`;
          const led = v.object(entry, path);
          if (!led) return;
          v.exactKeys(led, path, ['index', 'hex']);
          const ledIndex = v.int(led.index, `${path}.index`, 0, 255);
          const hex = v.pattern(led.hex, `${path}.hex`, HEX_COLOR, 'must be a lowercase #rrggbb value');
          if (ledIndex !== undefined && hex !== undefined) firstNonZero.push({ index: ledIndex, hex });
        });
      }
      if (nonZeroLeds !== undefined && ledCount !== undefined && rawFirst) {
        if (nonZeroLeds > ledCount) {
          v.fail('snapshot.rgb.nonZeroLeds', 'cannot exceed ledCount');
        } else {
          rgb = { nonZeroLeds, ledCount, firstNonZero };
        }
      }
    }
  }

  let macro: { entries: number } | null = null;
  if (obj.macro !== null) {
    const m = v.object(obj.macro, 'snapshot.macro');
    if (m) {
      v.exactKeys(m, 'snapshot.macro', ['entries']);
      const entries = v.int(m.entries, 'snapshot.macro.entries', 0, 128);
      if (entries !== undefined) macro = { entries };
    }
  }

  if (
    (obj.battery !== null && !battery) ||
    (obj.performance !== null && !performance) ||
    !rawColors ||
    !rawLayers ||
    (obj.rgb !== null && !rgb) ||
    (obj.macro !== null && !macro)
  ) {
    return undefined;
  }

  return { battery, performance, lightingColors, keyLayers, rgb, macro };
}

function validateLightingModeTest(
  v: Validator,
  raw: unknown,
): SharedLightingModeTest | undefined {
  const path = 'lightingModeTest';
  const obj = v.object(raw, path);
  if (!obj) return undefined;
  v.exactKeys(
    obj,
    path,
    [
      'fromMode',
      'fromLightType',
      'toMode',
      'toLightType',
      'readbackMatched',
      'answer',
      'restored',
      'restoreVerified',
      'elapsedMs',
    ],
    ['error'],
  );

  const fromMode = v.int(obj.fromMode, `${path}.fromMode`, 0, 255);
  const fromLightType = v.int(obj.fromLightType, `${path}.fromLightType`, 0, 255);
  const toMode = v.int(obj.toMode, `${path}.toMode`, 0, 255);
  const toLightType = v.int(obj.toLightType, `${path}.toLightType`, 0, 1);
  const readbackMatched = v.bool(obj.readbackMatched, `${path}.readbackMatched`);
  const answer = v.oneOf(obj.answer, `${path}.answer`, LIGHTING_MODE_ANSWERS);
  const restored = v.bool(obj.restored, `${path}.restored`);
  const restoreVerified = v.bool(obj.restoreVerified, `${path}.restoreVerified`);
  const elapsedMs = v.int(obj.elapsedMs, `${path}.elapsedMs`, 0, 600_000);
  let error: string | undefined;
  const hasError = Object.hasOwn(obj, 'error') && obj.error !== undefined;
  if (hasError) {
    error = v.string(obj.error, `${path}.error`, 1, 300);
  }
  if (answer === 'error' && !hasError) {
    v.fail(`${path}.error`, 'is required when answer is error');
  }
  if (restoreVerified === true && restored === false) {
    v.fail(`${path}.restoreVerified`, 'cannot be true when restored is false');
  }
  if (
    fromMode === undefined ||
    fromLightType === undefined ||
    toMode === undefined ||
    toLightType === undefined ||
    readbackMatched === undefined ||
    answer === undefined ||
    restored === undefined ||
    restoreVerified === undefined ||
    elapsedMs === undefined ||
    (answer === 'error' && error === undefined) ||
    (hasError && error === undefined)
  ) {
    return undefined;
  }
  const result: SharedLightingModeTest = {
    fromMode,
    fromLightType,
    toMode,
    toLightType,
    readbackMatched,
    answer,
    restored,
    restoreVerified,
    elapsedMs,
  };
  if (error !== undefined) result.error = error;
  return result;
}

/**
 * Validate and normalize a candidate shared diagnostics report.
 * Unknown fields are rejected so the collector never stores more than the
 * documented schema.
 */
export function validateSharedReport(raw: unknown): ValidationResult {
  const v = new Validator();
  const obj = v.object(raw, 'report');
  if (!obj) return { ok: false, errors: v.errors };

  v.exactKeys(
    obj,
    'report',
    [
      'schemaVersion',
      'siteVersion',
      'generatedAt',
      'browser',
      'os',
      'transport',
      'status',
      'model',
      'probes',
      'snapshot',
    ],
    ['lightingModeTest'],
  );

  if (obj.schemaVersion !== REPORT_SCHEMA_VERSION) {
    v.fail('schemaVersion', `must equal ${REPORT_SCHEMA_VERSION}`);
  }
  const siteVersion = v.pattern(obj.siteVersion, 'siteVersion', /^[0-9A-Za-z.+-]{1,20}$/, 'must be 1–20 version characters');
  let generatedAt: string | undefined;
  if (typeof obj.generatedAt !== 'string' || obj.generatedAt.length > 32) {
    v.fail('generatedAt', 'must be an ISO-8601 timestamp');
  } else {
    const time = Date.parse(obj.generatedAt);
    if (!Number.isFinite(time) || new Date(time).toISOString() !== obj.generatedAt) {
      v.fail('generatedAt', 'must be a canonical ISO-8601 timestamp');
    } else {
      generatedAt = obj.generatedAt;
    }
  }

  let browser: SharedDiagnosticReport['browser'] | undefined;
  const rawBrowser = v.object(obj.browser, 'browser');
  if (rawBrowser) {
    v.exactKeys(rawBrowser, 'browser', ['family', 'major']);
    const family = v.oneOf(rawBrowser.family, 'browser.family', BROWSER_FAMILIES);
    let major: string | null = null;
    let majorOk = rawBrowser.major === null;
    if (rawBrowser.major !== null) {
      const parsedMajor = v.pattern(
        rawBrowser.major,
        'browser.major',
        /^[0-9]{1,3}$/,
        'must be a major version or null',
      );
      if (parsedMajor !== undefined) {
        major = parsedMajor;
        majorOk = true;
      }
    }
    if (family !== undefined && majorOk) {
      browser = { family, major };
    }
  }

  const os = v.oneOf(obj.os, 'os', OS_FAMILIES);
  const transport = v.oneOf(obj.transport, 'transport', TRANSPORTS);
  const status = v.oneOf(obj.status, 'status', REPORT_STATUSES);

  let model: SharedModelResolution | undefined;
  const rawModel = v.object(obj.model, 'model');
  if (rawModel) {
    v.exactKeys(rawModel, 'model', [
      'id',
      'displayName',
      'verified',
      'detection',
      'detected',
      'signatureHex',
    ]);
    const id = v.pattern(rawModel.id, 'model.id', /^[A-Za-z0-9_]{1,32}$/, 'must be a model registry id');
    const displayName = v.string(rawModel.displayName, 'model.displayName', 1, 48);
    const verified = v.bool(rawModel.verified, 'model.verified');
    const detection = v.oneOf(rawModel.detection, 'model.detection', DETECTION_SOURCES);
    const detected = v.bool(rawModel.detected, 'model.detected');
    let signatureHex: string | null = null;
    let signatureOk = rawModel.signatureHex === null;
    if (rawModel.signatureHex !== null) {
      const parsedSignature = v.pattern(
        rawModel.signatureHex,
        'model.signatureHex',
        HEX12,
        'must be 12 lowercase hex characters or null',
      );
      if (parsedSignature !== undefined) {
        signatureHex = parsedSignature;
        signatureOk = true;
      }
    }
    if (
      id !== undefined &&
      displayName !== undefined &&
      verified !== undefined &&
      detection !== undefined &&
      detected !== undefined &&
      signatureOk
    ) {
      if (detection === 'wireless-signature' && !detected) {
        v.fail('model.detected', 'must be true when detection is wireless-signature');
      } else if (detection === 'fallback' && detected) {
        v.fail('model.detected', 'must be false when detection is fallback');
      } else if (detection === 'wireless-signature' && signatureHex === null) {
        v.fail('model.signatureHex', 'is required for wireless-signature detection');
      } else {
        model = { id, displayName, verified, detection, detected, signatureHex };
      }
    }
  }

  const probes: SharedProbeResult[] = [];
  let probesValid = true;
  const rawProbes = v.array(obj.probes, 'probes', 16);
  if (rawProbes) {
    if (rawProbes.length === 0) v.fail('probes', 'must contain at least one probe');
    const seen = new Set<string>();
    rawProbes.forEach((entry, index) => {
      const probe = validateProbe(v, entry, `probes[${index}]`);
      if (!probe) {
        probesValid = false;
        return;
      }
      if (seen.has(probe.id)) {
        v.fail(`probes[${index}].id`, 'duplicates another probe id');
        probesValid = false;
        return;
      }
      seen.add(probe.id);
      probes.push(probe);
    });
    if (rawProbes.length === 0) probesValid = false;
  }

  const snapshot = validateSnapshot(v, obj.snapshot);
  const hasLightingModeTest =
    Object.hasOwn(obj, 'lightingModeTest') && obj.lightingModeTest !== undefined;
  const lightingModeTest = hasLightingModeTest
    ? validateLightingModeTest(v, obj.lightingModeTest)
    : undefined;

  if (
    v.errors.length > 0 ||
    siteVersion === undefined ||
    generatedAt === undefined ||
    !browser ||
    os === undefined ||
    transport === undefined ||
    status === undefined ||
    !model ||
    !probesValid ||
    probes.length === 0 ||
    !snapshot ||
    (hasLightingModeTest && !lightingModeTest)
  ) {
    return { ok: false, errors: v.errors.length > 0 ? v.errors : ['report is invalid'] };
  }

  const report: SharedDiagnosticReport = {
    schemaVersion: REPORT_SCHEMA_VERSION,
    siteVersion,
    generatedAt,
    browser,
    os,
    transport,
    status,
    model,
    probes,
    snapshot,
  };
  if (lightingModeTest !== undefined) report.lightingModeTest = lightingModeTest;

  return {
    ok: true,
    report,
  };
}

export function isProbeId(value: string): value is ProbeId {
  return (PROBE_IDS as readonly string[]).includes(value);
}
