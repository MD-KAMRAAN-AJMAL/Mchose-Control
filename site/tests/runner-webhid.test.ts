import { describe, expect, it, vi } from 'vitest';
import {
  HID_FILTERS,
  ReceiverTransport,
  WIRED_IDS,
  RECEIVER_IDS,
  WiredTransport,
  classifySupportedDevice,
  dataviewToBytes,
  describeSupportedDevice,
  getGrantedSupportedDevices,
  openHidDevice,
  requestSupportedDevice,
  supportedDevices,
  type HidCollectionInfo,
  type HidDeviceLike,
  type HidInputReportEvent,
  type HidLike,
} from '../src/lib/webhid';
import {
  RECEIVER_READ_COMMANDS,
  RECEIVER_REPORT_ID,
  buildReceiverKeyLayerReadRequest,
  buildReceiverReadRequest,
  receiverChecksum,
  type ReceiverInputFrame,
} from '../src/lib/protocol/receiver';
import { WIRED_BATTERY_HEADER, WIRED_MACRO_HEADER } from '../src/lib/protocol/wired';
import {
  reportFromRun,
  runReceiverDiagnostics,
  runWiredDiagnostics,
  type RunProgress,
} from '../src/lib/runner';
import { getDefaultModel, resolveWiredProduct } from '../src/lib/models';
import { validateSharedReport } from '../shared/report';
import { bytesEqual } from '../src/lib/hex';

const MODEL = getDefaultModel();

/** Builds a 512-byte macro table with one named macro (privacy test fixture). */
function macroTableWithSecret(name: string): Uint8Array {
  const table = new Uint8Array(512);
  const nameBytes = new TextEncoder().encode(name);
  const body = new Uint8Array(1 + nameBytes.length + 8);
  body[0] = nameBytes.length;
  body.set(nameBytes, 1);
  body.set([0x00, 0x00, 0x32, 0x05, 0x80, 0x00, 0x32, 0x05], 1 + nameBytes.length);
  table[0] = 4;
  table[1] = 0;
  table[2] = body.length & 0xff;
  table[3] = body.length >> 8;
  table.set(body, 4);
  return table;
}

function buildColorBlock(): Uint8Array {
  const colors = new Uint8Array(MODEL.lightLen);
  colors.set([255, 0, 0], 21);
  return colors;
}

function buildPerfBlock(): Uint8Array {
  const perf = new Uint8Array(MODEL.perfLen);
  perf[MODEL.perfPolling!] = 3;
  perf[MODEL.perfLightMode] = 15;
  perf[84] = 9;
  perf[85] = 0x47;
  perf[15] = 1;
  perf[24] = 4;
  perf[MODEL.perfMacSwitch] = 0;
  perf[126] = 0x5a;
  perf[127] = 0xa5;
  return perf;
}

function buildKeyTable(): Uint8Array {
  const table = new Uint8Array(MODEL.keyTableLen);
  table.set([0, 0, 0, 4], 9 * 4);
  return table;
}

function buildRgbBlock(): Uint8Array {
  const rgb = new Uint8Array(MODEL.rgbLen);
  rgb[0] = 255;
  return rgb;
}

class FakeWiredIo {
  sent: Uint8Array[] = [];
  private last: Uint8Array | null = null;
  failFirstByte: number | null = null;

  constructor(private readonly replies: Map<string, Uint8Array>) {}

  static forG75(keyTable: Uint8Array = buildKeyTable()): FakeWiredIo {
    const replies = new Map<string, Uint8Array>();
    replies.set('87', Uint8Array.from([64, 1]));
    replies.set('84', buildPerfBlock());
    replies.set('8a', buildColorBlock());
    replies.set('83:0', keyTable);
    replies.set('83:1', new Uint8Array(MODEL.keyTableLen));
    replies.set('83:2', new Uint8Array(MODEL.keyTableLen));
    replies.set('86', buildRgbBlock());
    replies.set('82', macroTableWithSecret('SecretWiredMacro'));
    return new FakeWiredIo(replies);
  }

  async sendRead(frame: Uint8Array): Promise<void> {
    this.last = frame.slice();
    this.sent.push(frame.slice());
  }

  async receiveFeature(): Promise<Uint8Array> {
    const frame = this.last!;
    if (this.failFirstByte !== null && frame[1] === this.failFirstByte) {
      return new Uint8Array(519);
    }
    const key = frame[1] === 0x83 ? `83:${frame[2]}` : `${frame[1]!.toString(16)}`;
    const data = this.replies.get(key) ?? new Uint8Array(0);
    const body = new Uint8Array(519);
    body.set(frame.subarray(1, 8), 0);
    body.set(data, 7);
    return body;
  }

  async sleep(_ms: number): Promise<void> {}
}

/** Turns a payload into 0x13 reply frames delivered as WebHID-style input frames. */
function receiverFrames(command: number, payload: Uint8Array, layerOrPage = 0): ReceiverInputFrame[] {
  const chunks: Uint8Array[] = [];
  for (let offset = 0; offset < payload.length; offset += 14) {
    chunks.push(payload.subarray(offset, offset + 14));
  }
  const count = chunks.length;
  return chunks.map((chunk, sequence) => {
    const frame = new Uint8Array(20);
    frame[0] = RECEIVER_REPORT_ID;
    frame[1] = command;
    frame[2] = count;
    frame[3] = sequence;
    frame[4] = ((layerOrPage & 0x0f) << 4) | (chunk.length & 0x0f);
    frame.set(chunk, 5);
    frame[19] = receiverChecksum(frame.subarray(0, 19));
    return { reportId: RECEIVER_REPORT_ID, data: frame.slice(1) };
  });
}

class FakeReceiverIo {
  sent: Uint8Array[] = [];
  private queue: ReceiverInputFrame[] = [];
  silent = false;
  silentCommands = new Set<number>();

  constructor(
    private readonly options: {
      signature?: Uint8Array;
      macroTable?: Uint8Array;
    } = {},
  ) {}

  resetInput(): void {
    this.queue = [];
  }

  async sendRequest(frame: Uint8Array): Promise<void> {
    this.sent.push(frame.slice());
    if (this.silent) return;
    const command = frame[1]!;
    if (this.silentCommands.has(command)) return;
    switch (command) {
      case RECEIVER_READ_COMMANDS.signature:
        this.queue.push(
          ...receiverFrames(command, this.options.signature ?? Uint8Array.from([3, 0, 0, 0, 1, 0x15, 1, 0, 0, 0])),
        );
        break;
      case RECEIVER_READ_COMMANDS.battery:
        this.queue.push(...receiverFrames(command, Uint8Array.from([64, 1])));
        break;
      case RECEIVER_READ_COMMANDS.performance:
        this.queue.push(...receiverFrames(command, buildPerfBlock()));
        break;
      case RECEIVER_READ_COMMANDS.lightingColors:
        this.queue.push(...receiverFrames(command, buildColorBlock()));
        break;
      case RECEIVER_READ_COMMANDS.keyLayer:
        this.queue.push(
          ...receiverFrames(command, frame[4] === 0 ? buildKeyTable() : new Uint8Array(MODEL.keyTableLen), frame[4]! >> 4),
        );
        break;
      case RECEIVER_READ_COMMANDS.rgb:
        this.queue.push(...receiverFrames(command, buildRgbBlock()));
        break;
      case RECEIVER_READ_COMMANDS.macro:
        this.queue.push(
          ...receiverFrames(command, this.options.macroTable ?? macroTableWithSecret('SecretReceiverMacro')),
        );
        break;
      default:
        break;
    }
  }

  nextFrame(timeoutMs: number): Promise<ReceiverInputFrame | null> {
    const next = this.queue.shift();
    if (next) return Promise.resolve(next);
    return new Promise((resolve) => {
      setTimeout(() => resolve(null), Math.min(timeoutMs, 8));
    });
  }
}

const FAST_RECEIVER = {
  responseTimeoutMs: 60,
  retryAttempts: 2,
  retryGapMs: 1,
  retryWindowMs: 60,
  retryIdleMs: 4,
  retryTotalMs: 500,
};

describe('wired diagnostics runner', () => {
  it('reads all wired blocks with fixed headers and decodes the snapshot', async () => {
    const io = FakeWiredIo.forG75();
    const progress: RunProgress[] = [];
    const model = resolveWiredProduct('MCHOSE G75 Pro');
    expect(model.detected).toBe(true);

    const result = await runWiredDiagnostics(io, model, { onProgress: (p) => progress.push(p) });
    expect(result.transport).toBe('wired');
    expect(result.model).toBe(model);
    expect(result.probes.map((probe) => probe.id)).toEqual([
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
    for (const probe of result.probes) expect(probe.status).toBe('pass');
    expect(result.probes[0]).toMatchObject({ id: 'signature', command: 'product string', expectedBytes: 0 });
    expect(result.probes[1]).toMatchObject({ id: 'battery', command: 'feature 0x87', expectedBytes: 2, receivedBytes: 2, attempts: 2 });
    expect(result.probes[2]).toMatchObject({ id: 'performance', command: 'feature 0x84', expectedBytes: 128, receivedBytes: 128, attempts: 2 });
    expect(result.probes[3]).toMatchObject({ id: 'lightingColors', command: 'feature 0x8a', expectedBytes: 490 });
    expect(result.probes[4]).toMatchObject({ id: 'keyLayer0', command: 'feature 0x83 L0', expectedBytes: 384, receivedBytes: 384 });
    expect(result.probes[7]).toMatchObject({ id: 'rgb', command: 'feature 0x86', expectedBytes: 378 });
    expect(result.probes[8]).toMatchObject({ id: 'macro', command: 'feature 0x82', expectedBytes: 512, receivedBytes: 512 });

    // Every request was a 520-byte guarded feature frame for the active model report ID.
    expect(io.sent.length).toBe(2 * 8);
    for (const [index, frame] of io.sent.entries()) {
      expect(frame).toHaveLength(520);
      expect(frame[0]).toBe(0x06);
      const headerLen = index >= 14 ? WIRED_MACRO_HEADER.length : 7;
      expect(frame.subarray(1 + headerLen).every((byte) => byte === 0)).toBe(true);
    }
    expect(io.sent[0]!.subarray(1, 8)).toEqual(Uint8Array.from(WIRED_BATTERY_HEADER));
    expect(io.sent.at(-1)!.subarray(1, 8)).toEqual(Uint8Array.from(WIRED_MACRO_HEADER.slice(0, 7)));

    expect(result.snapshot.battery).toMatchObject({ rawPercent: 64, full: true, charging: false });
    expect(result.snapshot.performance).toMatchObject({
      effectName: 'Pinwheel',
      brightness: 9,
      pollingRate: '1000 Hz',
      latency: 'Speed',
      macModeActive: false,
      sleepMinutes: 2,
    });
    expect(result.snapshot.lightingColors[0]).toEqual({ mode: 1, rgb: [255, 0, 0], hex: '#ff0000' });
    expect(result.snapshot.keyLayers[0]).toMatchObject({ layer: 0, populated: 1, aRecordSlots: [9] });
    expect(result.snapshot.keyLayers[1]).toMatchObject({ populated: 0 });
    expect(result.snapshot.rgb).toMatchObject({ nonZeroLeds: 1, ledCount: 126 });
    expect(result.snapshot.macro).toEqual({ entries: 1 });

    const report = reportFromRun(result, '2026-12-25T12:00:00.000Z');
    expect(report.status).toBe('passed');
    expect(validateSharedReport(report).ok).toBe(true);
    expect(JSON.stringify(report)).not.toContain('SecretWiredMacro');

    expect(progress.length).toBeGreaterThan(0);
    expect(progress.at(-1)!.activeProbe).toBeNull();
    expect(progress.some((p) => p.activeProbe === 'performance')).toBe(true);
    expect(progress.at(-1)!.model.detected).toBe(true);
  });

  it('marks a failed wired probe without aborting the remaining read-only probes', async () => {
    const io = FakeWiredIo.forG75();
    io.failFirstByte = 0x87;
    const result = await runWiredDiagnostics(io, resolveWiredProduct('MCHOSE G75 Pro'));
    expect(result.probes[1]).toMatchObject({
      id: 'battery',
      status: 'fail',
      expectedBytes: 2,
      receivedBytes: 519,
      attempts: 6,
    });
    expect(result.probes[1]!.error).toMatch(/no matching stable reply after 6 read attempts/);
    // 6 attempts for battery + 2 for each of the other 7 sections = 20 frames.
    expect(io.sent).toHaveLength(20);
    expect(result.probes.filter((probe) => probe.status === 'pass')).toHaveLength(8);
    expect(result.snapshot.battery).toBeNull();
    const report = reportFromRun(result, '2026-12-25T12:00:00.000Z');
    expect(report.status).toBe('partial');
  });

  it('skips wired model detection when the product string is unmatched', async () => {
    const io = FakeWiredIo.forG75();
    const model = resolveWiredProduct('Generic USB Keyboard');
    expect(model.detected).toBe(false);
    const result = await runWiredDiagnostics(io, model);
    expect(result.probes[0]).toMatchObject({ id: 'signature', command: 'product string', status: 'skipped', attempts: 0 });
    expect(result.probes[0]!.error).toMatch(/did not name a registered model/);
    expect(result.probes.slice(1).every((probe) => probe.status === 'pass')).toBe(true);
    expect(result.model.model.id).toBe('G75_Pro');
    expect(reportFromRun(result).status).toBe('passed');
  });
});

describe('2.4 GHz receiver diagnostics runner', () => {
  it('resolves the model from the 0x05 signature and reads every section with fixed requests', async () => {
    const io = new FakeReceiverIo();
    const progress: RunProgress[] = [];
    const result = await runReceiverDiagnostics(io, {
      onProgress: (p) => progress.push(p),
      receiverTiming: FAST_RECEIVER,
    });

    expect(result.transport).toBe('receiver');
    expect(result.model).toMatchObject({
      detected: true,
      detection: 'wireless-signature',
      signatureHex: '030000000115',
      model: { id: 'G75_Pro', verified: true },
    });
    expect(result.probes.map((probe) => probe.id)).toEqual([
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
    for (const probe of result.probes) expect(probe.status).toBe('pass');
    expect(result.probes[0]).toMatchObject({ command: '0x05', expectedBytes: 6, receivedBytes: 10, packetsExpected: 1, packetsReceived: 1 });
    expect(result.probes[1]).toMatchObject({ command: '0x4a', expectedBytes: 2, receivedBytes: 2 });
    expect(result.probes[2]).toMatchObject({ command: '0x44', expectedBytes: 128, receivedBytes: 128, packetsExpected: 10, packetsReceived: 10 });
    expect(result.probes[3]).toMatchObject({ command: '0x49', expectedBytes: 490, packetsExpected: 35, packetsReceived: 35 });
    expect(result.probes[4]).toMatchObject({ command: '0x41 L0', expectedBytes: 384, packetsExpected: 28 });
    expect(result.probes[5]).toMatchObject({ command: '0x41 L1' });
    expect(result.probes[6]).toMatchObject({ command: '0x41 L2' });
    expect(result.probes[7]).toMatchObject({ command: '0x42', expectedBytes: 378, packetsExpected: 27 });
    expect(result.probes[8]).toMatchObject({ command: '0x43', expectedBytes: 512, packetsExpected: 37 });

    expect(result.snapshot.battery).toMatchObject({ rawPercent: 64, full: true });
    expect(result.snapshot.performance).toMatchObject({ effectName: 'Pinwheel', brightness: 9 });
    expect(result.snapshot.lightingColors[0]).toEqual({ mode: 1, rgb: [255, 0, 0], hex: '#ff0000' });
    expect(result.snapshot.keyLayers[0]).toMatchObject({ layer: 0, populated: 1, aRecordSlots: [9] });
    expect(result.snapshot.keyLayers[1]).toMatchObject({ layer: 1, populated: 0 });
    expect(result.snapshot.keyLayers[2]).toMatchObject({ layer: 2, populated: 0 });
    expect(result.snapshot.rgb).toMatchObject({ nonZeroLeds: 1 });
    expect(result.snapshot.macro).toEqual({ entries: 1 });

    // Every outgoing request is one of the allowlisted 20-byte read frames.
    expect(io.sent.map((frame) => frame[1])).toEqual([
      0x05, 0x4a, 0x44, 0x49, 0x41, 0x41, 0x41, 0x42, 0x43,
    ]);
    expect(io.sent[4]![4]).toBe(0);
    expect(io.sent[5]![4]).toBe(0x10);
    expect(io.sent[6]![4]).toBe(0x20);
    for (const frame of io.sent) {
      expect(frame).toHaveLength(20);
      expect(frame[0]).toBe(RECEIVER_REPORT_ID);
      expect(frame[19]).toBe(receiverChecksum(frame.subarray(0, 19)));
    }

    const report = reportFromRun(result, '2026-12-25T12:00:00.000Z');
    expect(report.status).toBe('passed');
    expect(validateSharedReport(report).ok).toBe(true);
    const serialized = JSON.stringify(report);
    expect(serialized).not.toContain('SecretReceiverMacro');
    expect(serialized).not.toContain('0x00,0x00,0x32');
    expect(report.snapshot.macro).toEqual({ entries: 1 });

    expect(progress.some((p) => p.activeProbe === 'signature')).toBe(true);
    expect(progress.at(-1)!.activeProbe).toBeNull();
    expect(progress.at(-1)!.model.detected).toBe(true);
  });

  it('stops after a silent signature/battery and skips remaining probes with a wake message', async () => {
    const io = new FakeReceiverIo();
    io.silent = true;
    const result = await runReceiverDiagnostics(io, { receiverTiming: FAST_RECEIVER });
    expect(result.model.detected).toBe(false);
    expect(result.model.detection).toBe('fallback');
    expect(result.probes.map((p) => p.status)).toEqual([
      'fail',
      'fail',
      'skipped',
      'skipped',
      'skipped',
      'skipped',
      'skipped',
      'skipped',
      'skipped',
    ]);
    expect(result.probes[0]!.error).toMatch(/No response to receiver model signature read \(0x05\)/);
    expect(result.probes[1]!.error).toMatch(/No response to receiver battery read \(0x4a\)/);
    for (const probe of result.probes.slice(2)) {
      expect(probe.error).toMatch(/no reply from the 2.4 GHz receiver; wake the keyboard/);
    }
    // Only signature and battery were sent; no extra 5-second wake windows.
    expect(io.sent.map((frame) => frame[1])).toEqual([0x05, 0x4a]);
    const report = reportFromRun(result, '2026-12-25T12:00:00.000Z');
    expect(report.status).toBe('failed');
    expect(validateSharedReport(report).ok).toBe(true);
  });

  it('keeps the unverified G75 Pro fallback for an unknown signature and reports it as a failed probe', async () => {
    const io = new FakeReceiverIo({ signature: Uint8Array.from([9, 8, 7, 6, 5, 4]) });
    const result = await runReceiverDiagnostics(io, { receiverTiming: FAST_RECEIVER });
    expect(result.model).toMatchObject({
      detected: false,
      detection: 'fallback',
      signatureHex: '090807060504',
      model: { id: 'G75_Pro', verified: true },
    });
    expect(result.probes[0]).toMatchObject({ id: 'signature', status: 'fail' });
    expect(result.probes[0]!.error).toMatch(/is not in the 18-model registry/);
    expect(result.probes.slice(1).every((probe) => probe.status === 'pass')).toBe(true);
    const report = reportFromRun(result, '2026-12-25T12:00:00.000Z');
    expect(report.status).toBe('partial');
    expect(report.model).toMatchObject({ id: 'G75_Pro', verified: true, detected: false, detection: 'fallback' });
    expect(validateSharedReport(report).ok).toBe(true);
  });

  it('reports a silent RGB probe as failed while still completing later probes', async () => {
    const io = new FakeReceiverIo({ macroTable: new Uint8Array(512) });
    io.silentCommands.add(RECEIVER_READ_COMMANDS.rgb);
    const result = await runReceiverDiagnostics(io, { receiverTiming: FAST_RECEIVER });
    expect(result.probes.find((probe) => probe.id === 'rgb')).toMatchObject({ status: 'fail' });
    expect(result.probes.find((probe) => probe.id === 'rgb')!.error).toMatch(/No response to receiver per-key RGB read \(0x42\)/);
    expect(result.probes.find((probe) => probe.id === 'macro')).toMatchObject({ status: 'pass' });
    expect(result.snapshot.rgb).toBeNull();
    expect(result.snapshot.macro).toEqual({ entries: 0 });
    expect(result.probes[0]!.status).toBe('pass');
    expect(reportFromRun(result, '2026-12-25T12:00:00.000Z').status).toBe('partial');
  });
});

class FakeHidDevice {
  vendorId: number;
  productId: number;
  productName: string;
  opened = false;
  collections?: readonly HidCollectionInfo[];
  sentReports: Array<{ reportId: number; data: Uint8Array }> = [];
  sentFeature: Array<{ reportId: number; data: Uint8Array }> = [];
  featureResponse: Uint8Array = new Uint8Array(0);
  closeCalls = 0;
  openCalls = 0;
  private inputListeners = new Set<(event: HidInputReportEvent) => void>();
  private disconnectListeners = new Set<() => void>();

  constructor(init: {
    vendorId: number;
    productId: number;
    productName?: string;
    collections?: readonly HidCollectionInfo[];
  }) {
    this.vendorId = init.vendorId;
    this.productId = init.productId;
    this.productName = init.productName ?? '';
    this.collections = init.collections;
  }

  async open(): Promise<void> {
    this.openCalls += 1;
    this.opened = true;
  }

  async close(): Promise<void> {
    this.closeCalls += 1;
    this.opened = false;
  }

  async sendReport(reportId: number, data: Uint8Array): Promise<void> {
    this.sentReports.push({ reportId, data: data.slice() });
  }

  async sendFeatureReport(reportId: number, data: Uint8Array): Promise<void> {
    this.sentFeature.push({ reportId, data: data.slice() });
  }

  async receiveFeatureReport(_reportId: number): Promise<DataView> {
    return new DataView(this.featureResponse.buffer, this.featureResponse.byteOffset, this.featureResponse.byteLength);
  }

  addEventListener(
    type: 'inputreport' | 'disconnect',
    listener: ((event: HidInputReportEvent) => void) | (() => void),
  ): void {
    if (type === 'inputreport') this.inputListeners.add(listener as (event: HidInputReportEvent) => void);
    else this.disconnectListeners.add(listener as () => void);
  }

  removeEventListener(
    type: 'inputreport' | 'disconnect',
    listener: ((event: HidInputReportEvent) => void) | (() => void),
  ): void {
    if (type === 'inputreport') this.inputListeners.delete(listener as (event: HidInputReportEvent) => void);
    else this.disconnectListeners.delete(listener as () => void);
  }

  emitInput(reportId: number, bytes: Uint8Array): void {
    const event: HidInputReportEvent = {
      reportId,
      data: new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength),
    };
    for (const listener of this.inputListeners) listener(event);
  }

  emitDisconnect(): void {
    for (const listener of this.disconnectListeners) listener();
  }

  listenerCount(): number {
    return this.inputListeners.size;
  }
}

function asHidDevice(device: FakeHidDevice): HidDeviceLike {
  return device as unknown as HidDeviceLike;
}

describe('WebHID read-only transport guards', () => {
  it('classifies supported receiver/wired devices and keeps wired precedence', () => {
    const receiver = new FakeHidDevice({
      ...RECEIVER_IDS,
      productName: 'Compx / MCHOSE 2.4G Wireless',
      collections: [{ usagePage: 0xff02, usage: 0x0002 }],
    });
    const wired = new FakeHidDevice({
      ...WIRED_IDS,
      productName: 'MCHOSE K99 V2',
      collections: [{ usagePage: 0xff00, usage: 0x0001 }],
    });
    const unrelated = new FakeHidDevice({ vendorId: 0x1234, productId: 0x5678 });
    const wrongReceiverUsage = new FakeHidDevice({
      ...RECEIVER_IDS,
      collections: [{ usagePage: 0xff02, usage: 0x0001 }],
    });
    expect(classifySupportedDevice(receiver)).toBe('receiver');
    expect(classifySupportedDevice(wired)).toBe('wired');
    expect(classifySupportedDevice(unrelated)).toBeNull();
    expect(classifySupportedDevice(wrongReceiverUsage)).toBeNull();
    // Missing collections metadata falls back to VID/PID only.
    expect(classifySupportedDevice(new FakeHidDevice({ ...RECEIVER_IDS }))).toBe('receiver');
    expect(classifySupportedDevice(new FakeHidDevice({ ...WIRED_IDS }))).toBe('wired');

    const devices = supportedDevices([receiver, unrelated, wired, wrongReceiverUsage].map(asHidDevice));
    expect(devices.map((entry) => entry.transport)).toEqual(['wired', 'receiver']);
    expect(devices[0]!.label).toBe('MCHOSE K99 V2 · USB-C wired');
    expect(devices[1]!.label).toBe('Compx / MCHOSE 2.4G Wireless · 2.4 GHz receiver');
    expect(describeSupportedDevice(asHidDevice(new FakeHidDevice({ ...RECEIVER_IDS })), 'receiver')).toBe(
      'MCHOSE 2.4 GHz receiver',
    );
    expect(describeSupportedDevice(asHidDevice(new FakeHidDevice({ ...WIRED_IDS })), 'wired')).toBe(
      'MCHOSE USB-C wired keyboard',
    );
  });

  it('requests only the fixed MCHOSE receiver and wired filters', async () => {
    const receiver = new FakeHidDevice({ ...RECEIVER_IDS, productName: 'MCHOSE 2.4G' });
    const hid: HidLike = {
      requestDevice: vi.fn(async () => [asHidDevice(receiver)]),
      getDevices: vi.fn(async () => [asHidDevice(receiver)]),
    };
    const previousNavigator = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
    Object.defineProperty(globalThis, 'navigator', {
      value: { hid },
      configurable: true,
      writable: true,
    });
    try {
      expect(HID_FILTERS).toEqual([
        { vendorId: 0x41e4, productId: 0x2001, usagePage: 0xff02, usage: 0x0002 },
        { vendorId: 0x258a, productId: 0x010c, usagePage: 0xff00 },
      ]);
      const selected = await requestSupportedDevice();
      expect(selected?.transport).toBe('receiver');
      expect(vi.mocked(hid.requestDevice)).toHaveBeenCalledWith({ filters: [...HID_FILTERS] });
      const granted = await getGrantedSupportedDevices();
      expect(granted).toHaveLength(1);
    } finally {
      if (previousNavigator) Object.defineProperty(globalThis, 'navigator', previousNavigator);
      else delete (globalThis as { navigator?: unknown }).navigator;
    }
  });

  it('ReceiverTransport rejects non-allowlisted frames before sending', async () => {
    const device = new FakeHidDevice({ ...RECEIVER_IDS });
    const transport = new ReceiverTransport(asHidDevice(device));
    await transport.sendRequest(buildReceiverReadRequest(RECEIVER_READ_COMMANDS.signature));
    expect(device.sentReports).toHaveLength(1);
    expect(device.sentReports[0]!.reportId).toBe(0x13);
    expect(device.sentReports[0]!.data).toHaveLength(19);

    const writeLike = new Uint8Array(20);
    writeLike[0] = 0x13;
    writeLike[1] = 0x01;
    writeLike[2] = 0x01;
    writeLike[19] = receiverChecksum(writeLike.subarray(0, 19));
    await expect(transport.sendRequest(writeLike)).rejects.toThrow(/only fixed read commands/);
    await expect(transport.sendRequest(new Uint8Array(19))).rejects.toThrow(/20 bytes/);
    expect(device.sentReports).toHaveLength(1);

    // Key layer requests still pass.
    await transport.sendRequest(buildReceiverKeyLayerReadRequest(2));
    expect(device.sentReports).toHaveLength(2);
    expect(device.sentReports[1]!.data[3]).toBe(0x20);
  });

  it('ReceiverTransport queues vendor input reports and ignores other reports', async () => {
    const device = new FakeHidDevice({ ...RECEIVER_IDS });
    const transport = new ReceiverTransport(asHidDevice(device));
    const vendorFrame = new Uint8Array(19);
    vendorFrame[0] = 0x4a;
    vendorFrame[1] = 0x01;
    vendorFrame[3] = 0x02;
    device.emitInput(0x13, vendorFrame);
    device.emitInput(0x01, Uint8Array.from([0, 0, 0x04, 0, 0, 0, 0, 0])); // keyboard report ignored
    device.emitInput(0x13, new Uint8Array(5)); // vendor report wrong length ignored
    const next = await transport.nextFrame(10);
    expect(next).toEqual({ reportId: 0x13, data: vendorFrame });

    const pending = transport.nextFrame(5);
    const result = await pending;
    expect(result).toBeNull();

    transport.markDisconnected();
    expect(transport.isDisconnected()).toBe(true);
    await expect(transport.sendRequest(buildReceiverReadRequest(RECEIVER_READ_COMMANDS.battery))).rejects.toThrow(
      /disconnected/,
    );
    device.emitInput(0x13, vendorFrame);
    expect(await transport.nextFrame(5)).toBeNull();
    expect(device.listenerCount()).toBe(0);
  });

  it('WiredTransport validates report IDs and payloads before sendFeatureReport', async () => {
    const device = new FakeHidDevice({ ...WIRED_IDS });
    const transport = new WiredTransport(asHidDevice(device));
    const frame = new Uint8Array(520);
    frame[0] = 0x06;
    frame.set(WIRED_BATTERY_HEADER, 1);
    await transport.sendRead(frame);
    expect(device.sentFeature).toHaveLength(1);
    expect(device.sentFeature[0]!.reportId).toBe(0x06);
    expect(device.sentFeature[0]!.data).toHaveLength(519);
    expect(bytesEqual(device.sentFeature[0]!.data.subarray(0, 7), Uint8Array.from(WIRED_BATTERY_HEADER))).toBe(true);

    const wrongId = frame.slice();
    wrongId[0] = 0x07;
    await expect(transport.sendRead(wrongId)).rejects.toThrow(/Unsupported wired report ID/);
    const writeFrame = new Uint8Array(520);
    writeFrame[0] = 0x06;
    writeFrame[1] = 0x04;
    await expect(transport.sendRead(writeFrame)).rejects.toThrow(/unrecognized wired feature request/);
    await expect(transport.sendRead(new Uint8Array(1))).rejects.toThrow(/Invalid wired feature read frame/);
    await expect(transport.sendRead(new Uint8Array(10))).rejects.toThrow(/Unsupported wired report ID/);
    expect(device.sentFeature).toHaveLength(1);

    // Group-B models use report ID 0x09 and receiveFeatureReport reads it back.
    const groupB = frame.slice();
    groupB[0] = 0x09;
    await transport.sendRead(groupB);
    expect(device.sentFeature[1]!.reportId).toBe(0x09);
    device.featureResponse = Uint8Array.from([1, 2, 3]);
    expect([...(await transport.receiveFeature())]).toEqual([1, 2, 3]);

    transport.markDisconnected();
    await expect(transport.sendRead(frame)).rejects.toThrow(/disconnected/);
    await expect(transport.receiveFeature()).rejects.toThrow(/disconnected/);
  });

  it('opens already-open devices once and closes when requested', async () => {
    const device = new FakeHidDevice({ ...RECEIVER_IDS });
    await openHidDevice(asHidDevice(device));
    expect(device.openCalls).toBe(1);
    expect(device.opened).toBe(true);
    await openHidDevice(asHidDevice(device));
    expect(device.openCalls).toBe(1);
    await device.close();
    expect(device.opened).toBe(false);
    expect(device.closeCalls).toBe(1);
    expect([...dataviewToBytes(new DataView(Uint8Array.from([7, 8, 9]).buffer, 1, 2))]).toEqual([8, 9]);
  });
});
