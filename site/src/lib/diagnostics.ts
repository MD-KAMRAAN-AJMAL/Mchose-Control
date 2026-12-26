/**
 * Diagnostics state, shared-report construction and environment detection.
 *
 * Everything here is read-only. The report is intentionally small and omits
 * raw macro table contents/names and raw protocol dumps from the shared JSON.
 */

import {
  MAX_REPORT_BODY_BYTES,
  REPORT_SCHEMA_VERSION,
  SITE_VERSION,
  PROBE_IDS,
  type BrowserFamily,
  type OsFamily,
  type ProbeId,
  type ProbeStatus,
  type ReportStatus,
  type SharedBattery,
  type SharedColor,
  type SharedDiagnosticReport,
  type SharedKeyLayer,
  type SharedLightingModeTest,
  type SharedPerformance,
  type SharedProbeResult,
  type SharedRgb,
  type SharedSnapshot,
  type TransportKind,
  validateSharedReport,
} from '../../shared/report';
import type {
  BatteryInfo,
  EffectColor,
  KeyLayerInfo,
  PerformanceInfo,
  RgbSummary,
  ResolvedModel,
} from './models';
import type { MacroTableSummary } from './protocol/macroTable';
import { truncateError } from './hex';

export interface ProbeResult extends SharedProbeResult {}

export interface DiagnosticsSnapshot {
  battery: BatteryInfo | null;
  performance: PerformanceInfo | null;
  lightingColors: EffectColor[];
  /** Indexed by layer 0, 1, 2 (null until that layer has been read). */
  keyLayers: Array<KeyLayerInfo | null>;
  rgb: RgbSummary | null;
  macro: MacroTableSummary | null;
}

export interface DiagnosticsInput {
  transport: TransportKind;
  model: ResolvedModel;
  probes: SharedProbeResult[];
  snapshot: DiagnosticsSnapshot;
  lightingModeTest?: SharedLightingModeTest;
  generatedAt?: string;
  browser?: { family: BrowserFamily; major: string | null };
  os?: OsFamily;
}

export function emptySnapshot(): DiagnosticsSnapshot {
  return {
    battery: null,
    performance: null,
    lightingColors: [],
    keyLayers: [null, null, null],
    rgb: null,
    macro: null,
  };
}

export function probeCommandLabel(
  transport: TransportKind,
  id: ProbeId,
  model: ResolvedModel,
): string {
  if (transport === 'wired') {
    switch (id) {
      case 'signature':
        return 'product string';
      case 'battery':
        return 'feature 0x87';
      case 'performance':
        return 'feature 0x84';
      case 'lightingColors':
        return 'feature 0x8a';
      case 'keyLayer0':
        return 'feature 0x83 L0';
      case 'keyLayer1':
        return 'feature 0x83 L1';
      case 'keyLayer2':
        return 'feature 0x83 L2';
      case 'rgb':
        return 'feature 0x86';
      case 'macro':
        return 'feature 0x82';
    }
  }
  switch (id) {
    case 'signature':
      return '0x05';
    case 'battery':
      return '0x4a';
    case 'performance':
      return '0x44';
    case 'lightingColors':
      return '0x49';
    case 'keyLayer0':
      return '0x41 L0';
    case 'keyLayer1':
      return '0x41 L1';
    case 'keyLayer2':
      return '0x41 L2';
    case 'rgb':
      return '0x42';
    case 'macro':
      return '0x43';
  }
  // Keep the model parameter meaningful for future model-specific labels.
  void model;
}

export function makeProbe(
  id: ProbeId,
  command: string,
  status: ProbeStatus,
  expectedBytes: number,
  fields: {
    receivedBytes?: number | null;
    packetsExpected?: number | null;
    packetsReceived?: number | null;
    attempts?: number;
    elapsedMs?: number;
    error?: string;
  } = {},
): ProbeResult {
  const result: ProbeResult = {
    id,
    command,
    status,
    expectedBytes,
    receivedBytes: fields.receivedBytes ?? null,
    packetsExpected: fields.packetsExpected ?? null,
    packetsReceived: fields.packetsReceived ?? null,
    attempts: fields.attempts ?? 0,
    elapsedMs: fields.elapsedMs ?? 0,
  };
  if (fields.error !== undefined && fields.error.length > 0) {
    result.error = truncateError(fields.error, 300);
  }
  if (result.status === 'fail' && !result.error) {
    result.error = 'This check could not be completed.';
  }
  return result;
}

export function deriveReportStatus(probes: readonly SharedProbeResult[]): ReportStatus {
  const applicable = probes.filter((probe) => probe.status !== 'skipped');
  const passed = applicable.filter((probe) => probe.status === 'pass').length;
  if (applicable.length > 0 && passed === applicable.length) return 'passed';
  if (passed > 0) return 'partial';
  return 'failed';
}

export function browserEnvironment(): {
  browser: { family: BrowserFamily; major: string | null };
  os: OsFamily;
} {
  const nav = typeof navigator !== 'undefined' ? navigator : undefined;
  const ua = nav?.userAgent ?? '';
  let family: BrowserFamily = 'Unknown';
  let major: string | null = null;
  const pick = (regex: RegExp): string | null => {
    const match = regex.exec(ua);
    return match?.[1] ?? null;
  };
  if (ua.includes('Edg/')) {
    family = 'Edge';
    major = pick(/Edg\/(\d+)/);
  } else if (ua.includes('OPR/')) {
    family = 'Opera';
    major = pick(/OPR\/(\d+)/);
  } else if (/HeadlessChrome\//.test(ua)) {
    family = 'Other Chromium';
    major = pick(/HeadlessChrome\/(\d+)/);
  } else if (ua.includes('Chrome/')) {
    family = 'Chrome';
    major = pick(/Chrome\/(\d+)/);
  } else if (ua.includes('Chromium/')) {
    family = 'Chromium';
    major = pick(/Chromium\/(\d+)/);
  } else if (ua === '') {
    family = 'Unknown';
  }

  let os: OsFamily = 'Unknown';
  const platform =
    (nav as unknown as { userAgentData?: { platform?: string } } | undefined)?.userAgentData
      ?.platform ?? '';
  const hint = `${platform} ${nav?.platform ?? ''} ${ua}`.toLowerCase();
  if (/iphone|ipad|ipod/.test(hint)) os = 'iOS';
  else if (/android/.test(hint)) os = 'Android';
  else if (/cros/.test(hint)) os = 'ChromeOS';
  else if (/mac/.test(hint)) os = 'macOS';
  else if (/win/.test(hint)) os = 'Windows';
  else if (/linux/.test(hint)) os = 'Linux';
  else if (ua !== '') os = 'Other';
  return { browser: { family, major }, os };
}

function toSharedSnapshot(snapshot: DiagnosticsSnapshot): SharedSnapshot {
  const battery: SharedBattery | null = snapshot.battery
    ? {
        rawPercent: snapshot.battery.rawPercent,
        statusRaw: snapshot.battery.statusRaw,
        charging: snapshot.battery.charging,
        full: snapshot.battery.full,
      }
    : null;

  const performance: SharedPerformance | null = snapshot.performance
    ? {
        effectName: snapshot.performance.effectName,
        effectMode: snapshot.performance.effectMode,
        lightType: snapshot.performance.lightType,
        isCustom: snapshot.performance.isCustom,
        effectSupported: snapshot.performance.effectSupported,
        brightness: snapshot.performance.brightness,
        brightnessLabel: snapshot.performance.brightnessLabel,
        lightingSpeed: snapshot.performance.lightingSpeed,
        lightingMulticolor: snapshot.performance.lightingMulticolor,
        pollingRate: snapshot.performance.pollingRate,
        latency: snapshot.performance.latency,
        latencyMode: snapshot.performance.latencyMode,
        winKeyLocked: snapshot.performance.winKeyLocked,
        sleepRaw: snapshot.performance.sleepRaw,
        sleepMinutes: snapshot.performance.sleepMinutes,
        macMode: snapshot.performance.macMode,
        macModeActive: snapshot.performance.macModeActive,
      }
    : null;

  const lightingColors: SharedColor[] = snapshot.lightingColors.map((color) => ({
    mode: color.mode,
    hex: color.hex,
  }));

  const keyLayers: SharedKeyLayer[] = snapshot.keyLayers
    .filter((layer): layer is KeyLayerInfo => layer !== null)
    .map((layer) => ({
      layer: layer.layer,
      populated: layer.populated,
      totalRecords: layer.totalRecords,
      aRecordSlots: layer.aRecordSlots.slice(0, 128),
    }));

  const rgb: SharedRgb | null = snapshot.rgb
    ? {
        nonZeroLeds: snapshot.rgb.nonZeroLeds,
        ledCount: snapshot.rgb.ledCount,
        firstNonZero: snapshot.rgb.firstNonZero.slice(0, 16).map((led) => ({
          index: led.index,
          hex: led.hex,
        })),
      }
    : null;

  const macro = snapshot.macro ? { entries: snapshot.macro.entries } : null;

  return { battery, performance, lightingColors, keyLayers, rgb, macro };
}

export function buildSharedReport(input: DiagnosticsInput): SharedDiagnosticReport {
  const env = browserEnvironment();
  const probes = PROBE_IDS.flatMap((id) => {
    const found = input.probes.find((probe) => probe.id === id);
    return found ? [found] : [];
  });
  if (probes.length === 0) {
    throw new Error('Read your keyboard before creating a report.');
  }
  const report: SharedDiagnosticReport = {
    schemaVersion: REPORT_SCHEMA_VERSION,
    siteVersion: SITE_VERSION,
    generatedAt: input.generatedAt ?? new Date().toISOString(),
    browser: input.browser ?? env.browser,
    os: input.os ?? env.os,
    transport: input.transport,
    status: deriveReportStatus(probes),
    model: {
      id: input.model.model.id,
      displayName: input.model.model.displayName,
      verified: input.model.model.verified,
      detection: input.model.detection,
      detected: input.model.detected,
      signatureHex: input.model.signatureHex,
    },
    probes,
    snapshot: toSharedSnapshot(input.snapshot),
    ...(input.lightingModeTest ? { lightingModeTest: input.lightingModeTest } : {}),
  };
  const validated = validateSharedReport(report);
  if (!validated.ok) {
    throw new Error(
      `The report could not be created because some information was missing${
        validated.errors[0] ? `: ${validated.errors[0]}` : '.'
      }`,
    );
  }
  return validated.report;
}

export function serializeSharedReport(report: SharedDiagnosticReport): string {
  return JSON.stringify(report);
}

export function sharedReportByteLength(report: SharedDiagnosticReport): number {
  return new TextEncoder().encode(serializeSharedReport(report)).length;
}

export function isSharedReportTooLarge(report: SharedDiagnosticReport): boolean {
  return sharedReportByteLength(report) > MAX_REPORT_BODY_BYTES;
}

/** Human-readable disclosure used by the visible consent panel. */
export const REPORT_COLLECTED_FIELDS: ReadonlyArray<{ group: string; fields: string[] }> = [
  {
    group: 'App and browser',
    fields: [
      'when the report was made and which version of this page made it',
      'browser name (Chrome, Edge, Opera, Chromium, other, or unknown) and major version',
      'operating system type (macOS, Windows, Linux, ChromeOS, Android, iOS, other, or unknown)',
    ],
  },
  {
    group: 'Connection and keyboard model',
    fields: [
      'how the keyboard is connected (2.4 GHz receiver or USB-C) and whether the checks worked',
      'the keyboard model name, whether it is officially tested, and how the page identified it',
      'a short wireless code that identifies the keyboard model',
    ],
  },
  {
    group: 'Check results (no full copies of keyboard data)',
    fields: [
      'which check ran and a short label for it',
      'whether each check worked and how long it took',
      'how much of the reply arrived, how many parts it came in, and how many tries it took',
      'a short error message when a check failed',
    ],
  },
  {
    group: 'Summary of what was read',
    fields: [
      'battery: percentage, charging status, and whether it is full',
      'settings: lighting effect, lighting type, custom/recognized flags, brightness, speed, colors, polling rate, response speed, Windows key lock, sleep time, and Mac or Windows mode',
      'lighting colors: effect names and color values',
      'key actions: how many keys do something in each key group (Default, Fn, and Fn2) and which keys currently act as A',
      'key light colors: how many lights are on and a few of their colors',
      'macros: how many are saved (names and key sequences are never included)',
      'lighting effect check (only if you try switching effects): previous and new effect numbers, lighting-type flags, whether the keyboard readback matched, your Yes or No answer, whether the previous effect was restored, timing, and a short error message if it failed',
    ],
  },
];

export const REPORT_NOT_COLLECTED: readonly string[] = [
  'Device serial numbers, USB connection paths, or unique hardware IDs',
  'What you type or any keyboard input',
  'Macro names, steps, timing, or full copies of macro data',
  'Full copies of keyboard data or settings changes beyond the lighting effect check',
  'Cookies, advertising IDs, or tracking across other sites',
];
