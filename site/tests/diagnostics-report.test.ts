import { describe, expect, it } from 'vitest';
import {
  MAX_REPORT_BODY_BYTES,
  REPORT_SCHEMA_VERSION,
  validateSharedReport,
  type SharedDiagnosticReport,
  type SharedProbeResult,
} from '../shared/report';
import {
  buildSharedReport,
  deriveReportStatus,
  emptySnapshot,
  isSharedReportTooLarge,
  makeProbe,
  serializeSharedReport,
  sharedReportByteLength,
  type DiagnosticsSnapshot,
} from '../src/lib/diagnostics';
import {
  decodeBattery,
  decodeEffectColors,
  decodeKeyLayer,
  decodePerformance,
  getDefaultModel,
  resolveWirelessSignature,
  summarizeRgb,
} from '../src/lib/models';
import { summarizeMacroTable } from '../src/lib/protocol/macroTable';

const MODEL = getDefaultModel();
const RESOLVED = resolveWirelessSignature(MODEL.wirelessSignature);

function baseProbe(): SharedProbeResult {
  return {
    id: 'signature',
    command: '0x05',
    status: 'pass',
    expectedBytes: 6,
    receivedBytes: 10,
    packetsExpected: 1,
    packetsReceived: 1,
    attempts: 1,
    elapsedMs: 12,
  };
}

function baseReport(): SharedDiagnosticReport {
  return {
    schemaVersion: REPORT_SCHEMA_VERSION,
    siteVersion: '1.0.0',
    generatedAt: '2026-12-25T12:00:00.000Z',
    browser: { family: 'Chrome', major: '143' },
    os: 'macOS',
    transport: 'receiver',
    status: 'passed',
    model: {
      id: 'G75_Pro',
      displayName: 'G75 Pro',
      verified: true,
      detection: 'wireless-signature',
      detected: true,
      signatureHex: '030000000115',
    },
    probes: [baseProbe()],
    snapshot: {
      battery: null,
      performance: null,
      lightingColors: [],
      keyLayers: [],
      rgb: null,
      macro: null,
    },
  };
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function expectReject(mutate: (report: Record<string, any>) => void, pattern: RegExp): void {
  const report = clone(baseReport()) as unknown as Record<string, any>;
  mutate(report);
  const result = validateSharedReport(report);
  expect(result.ok).toBe(false);
  if (!result.ok) {
    expect(result.errors.join(' | ')).toMatch(pattern);
  }
}

describe('shared report schema validation', () => {
  it('accepts a canonical minimal report', () => {
    const result = validateSharedReport(baseReport());
    expect(result.ok).toBe(true);
    if (result.ok) expect(result.report).toEqual(baseReport());
  });

  it('accepts populated snapshot sections and group-B/wired variants', () => {
    const report = baseReport();
    report.transport = 'wired';
    report.browser = { family: 'Edge', major: null };
    report.os = 'Windows';
    report.model = {
      id: 'K99_V2',
      displayName: 'K99 V2',
      verified: false,
      detection: 'product-string',
      detected: true,
      signatureHex: null,
    };
    report.status = 'partial';
    report.probes = [
      { ...baseProbe(), status: 'fail', error: 'No response to receiver signature read (0x05).' },
      {
        id: 'keyLayer0',
        command: '0x41 L0',
        status: 'pass',
        expectedBytes: 384,
        receivedBytes: 504,
        packetsExpected: 36,
        packetsReceived: 36,
        attempts: 2,
        elapsedMs: 400,
      },
    ];
    report.snapshot = {
      battery: { rawPercent: 64, statusRaw: 1, charging: false, full: true },
      performance: {
        effectName: 'Off',
        effectMode: 0,
        lightType: 0,
        isCustom: false,
        effectSupported: true,
        brightness: 0,
        brightnessLabel: '0%',
        lightingSpeed: 0,
        lightingMulticolor: false,
        pollingRate: 'Auto',
        latency: 'Standard',
        latencyMode: 2,
        winKeyLocked: null,
        sleepRaw: 0,
        sleepMinutes: null,
        macMode: 0,
        macModeActive: false,
      },
      lightingColors: [
        { mode: 1, hex: '#ff0000' },
        { mode: 2, hex: '#00ff80' },
      ],
      keyLayers: [{ layer: 0, populated: 83, totalRecords: 96, aRecordSlots: [9, 34] }],
      rgb: { nonZeroLeds: 1, ledCount: 126, firstNonZero: [{ index: 0, hex: '#ff0000' }] },
      macro: { entries: 2 },
    };
    const result = validateSharedReport(report);
    expect(result.ok).toBe(true);
    if (result.ok) expect(result.report.snapshot.macro).toEqual({ entries: 2 });
  });

  it('rejects non-objects and unknown or missing top-level fields', () => {
    for (const value of [null, [], 'report', 42, true]) {
      expect(validateSharedReport(value).ok).toBe(false);
    }
    expectReject((r) => delete r.siteVersion, /report\.siteVersion.*required/);
    expectReject((r) => (r.extra = true), /report\.extra.*not an allowed field/);
    expectReject((r) => (r.schemaVersion = 1), /schemaVersion/);
    expectReject((r) => (r.siteVersion = '1.0 beta'), /siteVersion/);
    expectReject((r) => (r.siteVersion = 'x'.repeat(21)), /siteVersion/);

    const withProtoKey = JSON.parse(JSON.stringify(baseReport())) as Record<string, any>;
    Object.defineProperty(withProtoKey, '__proto__', {
      value: { status: 'passed' },
      enumerable: true,
      configurable: true,
      writable: true,
    });
    expect(validateSharedReport(withProtoKey).ok).toBe(false);

    const inherited = Object.create(baseReport()) as Record<string, unknown>;
    expect(validateSharedReport(inherited).ok).toBe(false);
  });

  it('requires canonical ISO-8601 timestamps only', () => {
    expectReject((r) => (r.generatedAt = '2026-12-25'), /canonical ISO-8601/);
    expectReject((r) => (r.generatedAt = '2026-12-25T12:00:00+00:00'), /canonical ISO-8601/);
    expectReject((r) => (r.generatedAt = '2026-13-40T99:00:00.000Z'), /canonical ISO-8601/);
    expectReject((r) => (r.generatedAt = 1234), /ISO-8601/);
    expectReject((r) => (r.generatedAt = `2026-12-25T12:00:00.000Z${' '.repeat(10)}`), /length|ISO/);
  });

  it('validates environment, transport and status enums', () => {
    expectReject((r) => (r.browser.family = 'Firefox'), /browser\.family/);
    expectReject((r) => (r.browser.major = '12a'), /browser\.major/);
    expectReject((r) => (r.browser.major = '1234'), /browser\.major/);
    expectReject((r) => (r.browser.extra = 'x'), /browser\.extra/);
    expectReject((r) => (r.os = 'BeOS'), /^os: must be one of/);
    expectReject((r) => (r.transport = 'bluetooth'), /^transport: must be one of/);
    expectReject((r) => (r.status = 'ok'), /^status: must be one of/);
    expectReject((r) => delete r.browser, /browser/);
  });

  it('validates model resolution consistency and signature format', () => {
    expectReject((r) => (r.model.id = 'bad id!'), /model\.id/);
    expectReject((r) => (r.model.verified = 'yes'), /model\.verified/);
    expectReject((r) => (r.model.detection = 'bluetooth'), /model\.detection/);
    expectReject((r) => (r.model.detected = false), /must be true when detection is wireless-signature/);
    expectReject((r) => (r.model.signatureHex = null), /signatureHex.*required/);
    expectReject((r) => (r.model.signatureHex = '030000000115AA'), /12 lowercase hex/);
    expectReject((r) => (r.model.signatureHex = '03000000011Z'), /12 lowercase hex/);
    expectReject((r) => (r.model.signatureHex = '03000000021C'), /12 lowercase hex/);
    const lowercaseSignature = clone(baseReport());
    lowercaseSignature.model.signatureHex = '03000000021c';
    expect(validateSharedReport(lowercaseSignature).ok).toBe(true);
    expectReject((r) => (r.model.extra = true), /model\.extra/);
    expectReject((r) => {
      r.model.detection = 'fallback';
      r.model.detected = true;
      r.model.signatureHex = null;
    }, /must be false when detection is fallback/);
    const productDetected = clone(baseReport());
    productDetected.model = {
      id: 'G75_Pro',
      displayName: 'G75 Pro',
      verified: true,
      detection: 'product-string',
      detected: true,
      signatureHex: null,
    };
    expect(validateSharedReport(productDetected).ok).toBe(true);
  });

  it('validates probe list uniqueness, ids, statuses and numeric bounds', () => {
    expectReject((r) => (r.probes = []), /at least one probe/);
    expectReject((r) => r.probes.push(clone(r.probes[0])), /duplicates another probe id/);
    expectReject((r) => (r.probes[0].id = 'unknown'), /probes\[0\]\.id/);
    expectReject((r) => (r.probes[0].command = ''), /probes\[0\]\.command/);
    expectReject((r) => (r.probes[0].command = 'line\nbreak'), /printable command/);
    expectReject((r) => (r.probes[0].command = 'x'.repeat(33)), /printable command/);
    expectReject((r) => (r.probes[0].status = 'ok'), /probes\[0\]\.status/);
    expectReject((r) => {
      r.probes[0].status = 'fail';
    }, /probes\[0\]\.error|is required/);
    expectReject((r) => {
      r.probes[0].error = '';
    }, /probes\[0\]\.error/);
    expectReject((r) => {
      r.probes[0].status = 'fail';
      r.probes[0].error = 'x'.repeat(301);
    }, /probes\[0\]\.error/);
    expectReject((r) => (r.probes[0].expectedBytes = 4097), /expectedBytes/);
    expectReject((r) => (r.probes[0].expectedBytes = -1), /expectedBytes/);
    expectReject((r) => (r.probes[0].receivedBytes = -1), /receivedBytes/);
    expectReject((r) => (r.probes[0].receivedBytes = 4097), /receivedBytes/);
    expectReject((r) => (r.probes[0].packetsExpected = 129), /packetsExpected/);
    expectReject((r) => (r.probes[0].packetsReceived = -2), /packetsReceived/);
    expectReject((r) => (r.probes[0].attempts = 101), /attempts/);
    expectReject((r) => (r.probes[0].elapsedMs = 600_001), /elapsedMs/);
    expectReject((r) => (r.probes[0].attempts = 1.5), /integer/);
    expectReject((r) => (r.probes[0].extra = 'nope'), /probes\[0\]\.extra/);
    expectReject((r) => r.probes.push(...Array(20).fill(null).map((_, i) => ({ ...baseProbe(), id: `p${i}` }))), /at most 16/);
  });

  it('validates snapshot structure, ranges and invariants', () => {
    expectReject((r) => (r.snapshot.extra = true), /snapshot\.extra/);
    expectReject((r) => (r.snapshot.battery = {}), /snapshot\.battery/);
    expectReject((r) => {
      r.snapshot.battery = { rawPercent: 256, statusRaw: 1, charging: false, full: true };
    }, /rawPercent/);
    expectReject((r) => {
      r.snapshot.macro = { entries: -1 };
    }, /snapshot\.macro\.entries/);
    expectReject((r) => {
      r.snapshot.macro = { entries: 129 };
    }, /snapshot\.macro\.entries/);
    expectReject((r) => {
      r.snapshot.macro = { entries: 1, names: ['leak'] };
    }, /snapshot\.macro\.names/);
    expectReject((r) => {
      r.snapshot.keyLayers = [
        { layer: 0, populated: 1, totalRecords: 4, aRecordSlots: [0] },
        { layer: 0, populated: 0, totalRecords: 4, aRecordSlots: [] },
      ];
    }, /duplicates another layer entry/);
    expectReject((r) => {
      r.snapshot.keyLayers = [{ layer: 0, populated: 5, totalRecords: 4, aRecordSlots: [] }];
    }, /cannot exceed totalRecords/);
    expectReject((r) => {
      r.snapshot.keyLayers = [{ layer: 0, populated: 1, totalRecords: 4, aRecordSlots: [4] }];
    }, /must be smaller than totalRecords/);
    expectReject((r) => {
      r.snapshot.keyLayers = [{ layer: 0, populated: 0, totalRecords: 0, aRecordSlots: [] }];
    }, /totalRecords/);
    expectReject((r) => {
      r.snapshot.keyLayers = [{ layer: 3, populated: 0, totalRecords: 4, aRecordSlots: [] }];
    }, /layer/);
    expectReject((r) => {
      r.snapshot.lightingColors = [{ mode: 1, hex: '#FF0000' }];
    }, /lowercase #rrggbb/);
    expectReject((r) => {
      r.snapshot.lightingColors = Array.from({ length: 33 }, () => ({ mode: 1, hex: '#ff0000' }));
    }, /at most 32/);
    expectReject((r) => {
      r.snapshot.rgb = { nonZeroLeds: 3, ledCount: 2, firstNonZero: [] };
    }, /cannot exceed ledCount/);
    expectReject((r) => {
      r.snapshot.rgb = { nonZeroLeds: 1, ledCount: 126, firstNonZero: [{ index: 0, hex: '#abc' }] };
    }, /lowercase #rrggbb/);
    expectReject((r) => {
      r.snapshot.rgb = {
        nonZeroLeds: 1,
        ledCount: 126,
        firstNonZero: Array.from({ length: 17 }, (_, index) => ({ index, hex: '#ff0000' })),
      };
    }, /at most 16/);
    expectReject((r) => {
      r.snapshot.performance = {
        effectName: 'Pinwheel',
        effectMode: 15,
        lightType: 0,
        isCustom: false,
        effectSupported: true,
        brightness: 9,
        brightnessLabel: '9 / 9',
        lightingSpeed: 5,
        lightingMulticolor: false,
        pollingRate: '1000 Hz',
        latency: 'Standard',
        latencyMode: 2,
        winKeyLocked: null,
        sleepRaw: 4,
        sleepMinutes: 2,
        macMode: 2,
        macModeActive: true,
      };
    }, /lightingSpeed/);
    expectReject((r) => {
      r.snapshot.performance = {
        effectName: '',
        effectMode: 15,
        lightType: 0,
        isCustom: false,
        effectSupported: true,
        brightness: 9,
        brightnessLabel: '9 / 9',
        lightingSpeed: 4,
        lightingMulticolor: true,
        pollingRate: '1000 Hz',
        latency: 'Standard',
        latencyMode: 2,
        winKeyLocked: null,
        sleepRaw: 4,
        sleepMinutes: 2,
        macMode: 2,
        macModeActive: true,
      };
    }, /effectName/);
    expectReject((r) => {
      r.snapshot.performance = {
        effectName: 'Pinwheel',
        effectMode: 15,
        lightType: 0,
        isCustom: false,
        effectSupported: true,
        brightness: 9,
        brightnessLabel: '9 / 9',
        lightingSpeed: 4,
        lightingMulticolor: 'yes',
        pollingRate: '1000 Hz',
        latency: 'Standard',
        latencyMode: 2,
        winKeyLocked: null,
        sleepRaw: 4,
        sleepMinutes: 2,
        macMode: 2,
        macModeActive: true,
      };
    }, /lightingMulticolor/);
    expectReject((r) => {
      r.snapshot.performance = {
        effectName: 'Custom',
        effectMode: 18,
        lightType: 256,
        isCustom: true,
        effectSupported: false,
        brightness: 5,
        brightnessLabel: '5 / 9',
        lightingSpeed: 2,
        lightingMulticolor: false,
        pollingRate: '1000 Hz',
        latency: 'Standard',
        latencyMode: 2,
        winKeyLocked: false,
        sleepRaw: 4,
        sleepMinutes: 2,
        macMode: 2,
        macModeActive: true,
      };
    }, /lightType/);
  });

  it('validates optional lightingModeTest results', () => {
    const yes = clone(baseReport());
    yes.lightingModeTest = {
      fromMode: 18,
      fromLightType: 1,
      toMode: 3,
      toLightType: 0,
      readbackMatched: true,
      answer: 'yes',
      restored: false,
      restoreVerified: false,
      elapsedMs: 420,
    };
    expect(validateSharedReport(yes).ok).toBe(true);

    const no = clone(baseReport());
    no.lightingModeTest = {
      fromMode: 1,
      fromLightType: 0,
      toMode: 3,
      toLightType: 0,
      readbackMatched: true,
      answer: 'no',
      restored: true,
      restoreVerified: true,
      elapsedMs: 1850,
    };
    expect(validateSharedReport(no).ok).toBe(true);

    const failed = clone(baseReport());
    failed.lightingModeTest = {
      fromMode: 1,
      fromLightType: 0,
      toMode: 3,
      toLightType: 0,
      readbackMatched: false,
      answer: 'error',
      restored: true,
      restoreVerified: true,
      elapsedMs: 900,
      error: 'Readback differed.',
    };
    expect(validateSharedReport(failed).ok).toBe(true);

    expectReject((r) => {
      r.lightingModeTest = {
        fromMode: 1,
        fromLightType: 0,
        toMode: 3,
        toLightType: 0,
        readbackMatched: false,
        answer: 'error',
        restored: true,
        restoreVerified: true,
        elapsedMs: 10,
      };
    }, /lightingModeTest\.error.*required/);
    expectReject((r) => {
      r.lightingModeTest = {
        fromMode: 1,
        fromLightType: 0,
        toMode: 3,
        toLightType: 0,
        readbackMatched: true,
        answer: 'no',
        restored: false,
        restoreVerified: true,
        elapsedMs: 10,
      };
    }, /restoreVerified.*cannot be true/);
    expectReject((r) => {
      r.lightingModeTest = {
        fromMode: 1,
        fromLightType: 0,
        toMode: 3,
        toLightType: 2,
        readbackMatched: true,
        answer: 'yes',
        restored: false,
        restoreVerified: false,
        elapsedMs: 10,
      };
    }, /toLightType/);
    expectReject((r) => {
      r.lightingModeTest = {
        fromMode: 1,
        fromLightType: 0,
        toMode: 3,
        toLightType: 0,
        readbackMatched: true,
        answer: 'maybe',
        restored: false,
        restoreVerified: false,
        elapsedMs: 10,
      };
    }, /lightingModeTest\.answer/);
    expectReject((r) => {
      r.lightingModeTest = {
        fromMode: 1,
        fromLightType: 0,
        toMode: 3,
        toLightType: 0,
        readbackMatched: true,
        answer: 'yes',
        restored: false,
        restoreVerified: false,
        elapsedMs: 10,
        extra: true,
      };
    }, /lightingModeTest\.extra/);
  });
});

describe('building reports from decoded snapshots', () => {
  function sampleSnapshot(): DiagnosticsSnapshot {
    const perf = new Uint8Array(128);
    perf[MODEL.perfPolling!] = 3;
    perf[MODEL.perfLightMode] = 15;
    perf[84] = 9;
    perf[85] = 0x47;
    perf[15] = 1;
    perf[24] = 4;
    perf[MODEL.perfMacSwitch] = 0;
    perf[126] = 0x5a;
    perf[127] = 0xa5;

    const colors = new Uint8Array(MODEL.lightLen);
    colors.set([255, 128, 0], 21);

    const layer = new Uint8Array(MODEL.keyTableLen);
    layer.set([0, 0, 0, 4], 9 * 4);
    layer.set([3, 2, 1, 7], 34 * 4);

    const rgb = new Uint8Array(MODEL.rgbLen);
    rgb[0] = 255;

    return {
      battery: decodeBattery(Uint8Array.from([64, 1])),
      performance: decodePerformance(perf, MODEL),
      lightingColors: decodeEffectColors(colors, MODEL),
      keyLayers: [decodeKeyLayer(layer, 0, MODEL), null, decodeKeyLayer(layer, 2, MODEL)],
      rgb: summarizeRgb(rgb, MODEL),
      macro: summarizeMacroTable(new Uint8Array(512)),
    };
  }

  const probes: SharedProbeResult[] = [
    makeProbe('signature', '0x05', 'pass', 6, { receivedBytes: 10, packetsExpected: 1, packetsReceived: 1, attempts: 1, elapsedMs: 10 }),
    makeProbe('battery', '0x4a', 'pass', 2, { receivedBytes: 2, packetsExpected: 1, packetsReceived: 1, attempts: 1, elapsedMs: 4 }),
    makeProbe('performance', '0x44', 'pass', 128, { receivedBytes: 128, packetsExpected: 10, packetsReceived: 10, attempts: 1, elapsedMs: 30 }),
    makeProbe('lightingColors', '0x49', 'pass', 490, { receivedBytes: 490, packetsExpected: 35, packetsReceived: 35, attempts: 1, elapsedMs: 60 }),
    makeProbe('keyLayer0', '0x41 L0', 'pass', 384, { receivedBytes: 504, packetsExpected: 36, packetsReceived: 36, attempts: 1, elapsedMs: 60 }),
    makeProbe('keyLayer1', '0x41 L1', 'skipped', 384, { error: 'Skipped: test' }),
    makeProbe('keyLayer2', '0x41 L2', 'pass', 384, { receivedBytes: 504, packetsExpected: 36, packetsReceived: 36, attempts: 1, elapsedMs: 60 }),
    makeProbe('rgb', '0x42', 'pass', 378, { receivedBytes: 378, packetsExpected: 27, packetsReceived: 27, attempts: 1, elapsedMs: 40 }),
    makeProbe('macro', '0x43', 'pass', 512, { receivedBytes: 512, packetsExpected: 37, packetsReceived: 37, attempts: 1, elapsedMs: 70 }),
  ];

  it('derives overall report status from applicable probes', () => {
    expect(deriveReportStatus(probes)).toBe('passed');
    expect(
      deriveReportStatus([...probes, makeProbe('rgb', '0x42', 'fail', 378, { error: 'failed' })]),
    ).toBe('partial');
    expect(deriveReportStatus([makeProbe('rgb', '0x42', 'fail', 378, { error: 'failed' })])).toBe('failed');
    expect(deriveReportStatus([makeProbe('rgb', '0x42', 'skipped', 378, { error: 'skip' })])).toBe('failed');
    expect(deriveReportStatus([])).toBe('failed');
  });

  it('builds a schema-valid compact report ordered by probe id with no raw protocol data', () => {
    const report = buildSharedReport({
      transport: 'receiver',
      model: RESOLVED,
      probes: [...probes].reverse(),
      snapshot: sampleSnapshot(),
      generatedAt: '2026-12-25T12:00:00.000Z',
      browser: { family: 'Chrome', major: '143' },
      os: 'macOS',
    });
    expect(report.schemaVersion).toBe(REPORT_SCHEMA_VERSION);
    expect(report.status).toBe('passed');
    expect(report.model).toEqual({
      id: 'G75_Pro',
      displayName: 'G75 Pro',
      verified: true,
      detection: 'wireless-signature',
      detected: true,
      signatureHex: '030000000115',
    });
    expect(report.probes.map((probe) => probe.id)).toEqual([
      'signature',
      'battery',
      'performance',
      'lightingColors',
      'keyLayer0',
      'keyLayer1',
      'keyLayer2',
      'rgb',
      'macro',
    ]);
    expect(report.snapshot.battery).toEqual({ rawPercent: 64, statusRaw: 1, charging: false, full: true });
    expect(report.snapshot.performance).toMatchObject({
      effectName: 'Pinwheel',
      effectMode: 15,
      lightType: 0,
      isCustom: false,
      effectSupported: true,
      brightness: 9,
      brightnessLabel: '9 / 9',
      pollingRate: '1000 Hz',
      latency: 'Speed',
      macModeActive: false,
      sleepMinutes: 2,
    });
    expect(report.snapshot.lightingColors.length).toBe(MODEL.colorSlots.length);
    expect(report.snapshot.lightingColors[0]).toEqual({ mode: 1, hex: '#ff8000' });
    expect(report.snapshot.keyLayers).toEqual([
      { layer: 0, populated: 2, totalRecords: 96, aRecordSlots: [9] },
      { layer: 2, populated: 2, totalRecords: 96, aRecordSlots: [9] },
    ]);
    expect(report.snapshot.rgb).toEqual({
      nonZeroLeds: 1,
      ledCount: 126,
      firstNonZero: [{ index: 0, hex: '#ff0000' }],
    });
    expect(report.snapshot.macro).toEqual({ entries: 0 });
    expect(validateSharedReport(report).ok).toBe(true);

    const serialized = serializeSharedReport(report);
    expect(sharedReportByteLength(report)).toBeLessThan(MAX_REPORT_BODY_BYTES);
    expect(sharedReportByteLength(report)).toBe(Buffer.byteLength(serialized, 'utf8'));
    expect(isSharedReportTooLarge(report)).toBe(false);
    // No raw payloads or macro names/events in the serialized report.
    expect(serialized).not.toMatch(/Macro index|Playback trigger/);
    expect(serialized).not.toContain('4,4');
  });

  it('refuses to build reports without any probes', () => {
    expect(() =>
      buildSharedReport({
        transport: 'wired',
        model: RESOLVED,
        probes: [],
        snapshot: emptySnapshot(),
        generatedAt: '2026-12-25T12:00:00.000Z',
        browser: { family: 'Chrome', major: null },
        os: 'macOS',
      }),
    ).toThrow(/Read your keyboard before creating a report/);
  });

  it('validates browser environment detection against a stubbed navigator', () => {
    const original = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
    const stub = (value: unknown) => {
      Object.defineProperty(globalThis, 'navigator', { value, configurable: true, writable: true });
    };
    try {
      stub({
        userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 Chrome/143.0.0.0 Safari/537.36',
        platform: 'MacIntel',
      });
      const report = buildSharedReport({
        transport: 'receiver',
        model: RESOLVED,
        probes,
        snapshot: sampleSnapshot(),
        generatedAt: '2026-12-25T12:00:00.000Z',
      });
      expect(report.browser).toEqual({ family: 'Chrome', major: '143' });
      expect(report.os).toBe('macOS');

      stub({
        userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0',
        platform: 'Win32',
      });
      const edge = buildSnapshotReport(probes);
      expect(edge.browser.family).toBe('Edge');
      expect(edge.os).toBe('Windows');

      stub({
        userAgent: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/120.0.0.0 Safari/537.36 OPR/106.0.0.0',
        platform: 'Linux x86_64',
      });
      const opera = buildSnapshotReport(probes);
      expect(opera.browser.family).toBe('Opera');
      expect(opera.os).toBe('Linux');

      stub({
        userAgent: 'Mozilla/5.0 (X11; CrOS x86_64 14541.0.0) AppleWebKit/537.36 HeadlessChrome/119.0.0.0 Safari/537.36',
        platform: 'Linux x86_64',
      });
      const other = buildSnapshotReport(probes);
      expect(other.browser.family).toBe('Other Chromium');
      expect(other.os).toBe('ChromeOS');

      stub({ userAgent: 'Mozilla/5.0 (iPad; CPU OS 17_0 like Mac OS X)', platform: 'iPad' });
      expect(buildSnapshotReport(probes).os).toBe('iOS');

      stub({ userAgent: 'Mozilla/5.0 (Linux; Android 14) Mobile', platform: 'Linux armv8l' });
      expect(buildSnapshotReport(probes).os).toBe('Android');

      stub({ userAgent: 'unknown-agent', platform: '' });
      expect(buildSnapshotReport(probes).browser).toEqual({ family: 'Unknown', major: null });
    } finally {
      if (original) Object.defineProperty(globalThis, 'navigator', original);
      else delete (globalThis as { navigator?: unknown }).navigator;
    }
  });
});

function buildSnapshotReport(probes: SharedProbeResult[]): SharedDiagnosticReport {
  return buildSharedReport({
    transport: 'receiver',
    model: RESOLVED,
    probes,
    snapshot: emptySnapshot(),
    generatedAt: '2026-12-25T12:00:00.000Z',
  });
}
