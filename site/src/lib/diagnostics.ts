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
    result.error = 'Probe failed without a diagnostic message.';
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
    throw new Error('Run a read-only keyboard sync before creating a report.');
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
  };
  const validated = validateSharedReport(report);
  if (!validated.ok) {
    throw new Error(`Generated report failed schema validation: ${validated.errors[0] ?? 'invalid'}`);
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
    group: 'Environment',
    fields: [
      'schema version, site version, generated timestamp',
      'browser family (Chrome, Edge, Opera, Chromium, other, unknown) and major version',
      'operating system family (macOS, Windows, Linux, ChromeOS, Android, iOS, other, unknown)',
    ],
  },
  {
    group: 'Connection & model',
    fields: [
      'transport (2.4 GHz receiver or USB-C wired) and overall report status',
      'registered model id, display name, verified flag, detection source, detected flag',
      'first six signature bytes as hex when a wireless signature was read',
    ],
  },
  {
    group: 'Probe results (no raw payloads)',
    fields: [
      'probe id and command label (for example "0x44" or "feature 0x84")',
      'pass / fail / skipped status, expected and received byte counts',
      'expected and received packet counts, attempts, elapsed milliseconds',
      'short error message when a probe failed',
    ],
  },
  {
    group: 'Decoded snapshot',
    fields: [
      'battery: raw percent value, raw status byte, charging and full booleans',
      'performance: effect name/mode, brightness raw value and label, lighting speed, multicolor, polling rate, latency, Win lock, sleep raw value/minutes, Mac mode raw value/active',
      'lighting colors: mode and #rrggbb color for color-capable effect slots',
      'key layers: layer number, populated record count, total records, slot indices containing the default HID A record',
      'per-key RGB: non-zero LED count, LED count, first 16 non-zero LED indices and #rrggbb colors',
      'macro table: entry count only',
    ],
  },
];

export const REPORT_NOT_COLLECTED: readonly string[] = [
  'Device serial numbers, USB paths, or unique hardware identifiers',
  'Keystrokes, typed text, or keyboard input reports',
  'Macro names, event contents, timings, or raw macro table bytes',
  'Full raw protocol dumps, configuration backups, or write-capable payloads',
  'Cookies, advertising identifiers, or cross-site tracking data',
];
