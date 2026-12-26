import { beforeEach, describe, expect, it } from 'vitest';
import {
  applyLightingModeToBlock,
  getDefaultModel,
  getModel,
  validateLightingModeMutation,
  type ModelSpec,
} from '../src/lib/models';
import {
  RECEIVER_PERFORMANCE_PACKETS,
  RECEIVER_PERFORMANCE_WRITE_COMMAND,
  RECEIVER_READ_COMMANDS,
  RECEIVER_REPORT_ID,
  RECEIVER_REPORT_LEN,
  buildReceiverPerformanceWritePackets,
  receiverChecksum,
  validateReceiverPerformanceWritePacket,
  writeReceiverPerformanceBlock,
  type ReceiverInputFrame,
  type ReceiverWriteIo,
} from '../src/lib/protocol/receiver';
import {
  WIRED_FEATURE_DATA_LEN,
  WIRED_FRAME_LEN,
  WIRED_PERFORMANCE_HEADER,
  WIRED_PERFORMANCE_WRITE_HEADER,
  buildWiredPerformanceWriteFrame,
  validateWiredPerformanceWriteRequest,
  type WiredWriteIo,
} from '../src/lib/protocol/wired';
import {
  applyReceiverLightingMode,
  applyWiredLightingMode,
  resetLightingWriteClock,
  restoreReceiverPerformance,
  restoreWiredPerformance,
} from '../src/lib/lightingMode';
import {
  RECEIVER_IDS,
  ReceiverTransport,
  WIRED_IDS,
  WiredTransport,
  type HidDeviceLike,
} from '../src/lib/webhid';
import { bytesEqual } from '../src/lib/hex';

function makePerfBlock(model: ModelSpec, mode: number, lightType = 0): Uint8Array {
  const block = new Uint8Array(model.perfLen);
  if (model.perfPolling !== null) block[model.perfPolling] = 3;
  block[model.perfLatency] = 2;
  block[model.perfLightType] = lightType;
  block[model.perfLightMode] = mode;
  block[model.perfWinLock] = 0;
  block[model.perfSleep] = 4;
  block[model.perfMacSwitch] = 0;
  block[58] = 5;
  block[59] = 0x32;
  block[model.perfLen - 2] = 0x5a;
  block[model.perfLen - 1] = 0xa5;
  return block;
}

function receiverFrames(
  command: number,
  payload: Uint8Array,
  layerOrPage = 0,
): ReceiverInputFrame[] {
  const chunks: Uint8Array[] = [];
  for (let offset = 0; offset < payload.length; offset += 14) {
    chunks.push(payload.subarray(offset, offset + 14));
  }
  const count = chunks.length;
  return chunks.map((chunk, sequence) => {
    const frame = new Uint8Array(RECEIVER_REPORT_LEN + 1);
    frame[0] = RECEIVER_REPORT_ID;
    frame[1] = command;
    frame[2] = count;
    frame[3] = sequence;
    frame[4] = ((layerOrPage & 0x0f) << 4) | (chunk.length & 0x0f);
    frame.set(chunk, 5);
    frame[RECEIVER_REPORT_LEN] = receiverChecksum(frame.subarray(0, RECEIVER_REPORT_LEN));
    return { reportId: RECEIVER_REPORT_ID, data: frame.slice(1) };
  });
}

function receiverAck(command: number, count: number, sequence: number): ReceiverInputFrame {
  const frame = new Uint8Array(RECEIVER_REPORT_LEN + 1);
  frame[0] = RECEIVER_REPORT_ID;
  frame[1] = command;
  frame[2] = count;
  frame[3] = sequence;
  frame[4] = 0;
  frame[RECEIVER_REPORT_LEN] = receiverChecksum(frame.subarray(0, RECEIVER_REPORT_LEN));
  return { reportId: RECEIVER_REPORT_ID, data: frame.slice(1) };
}

class FakeReceiverWriteIo implements ReceiverWriteIo {
  readRequests: Uint8Array[] = [];
  writePackets: Uint8Array[] = [];
  storedPerf: Uint8Array;
  queue: ReceiverInputFrame[] = [];
  ignoreWriteUpdate = false;
  failWriteAtPacket: number | null = null;
  dropAckOnceAt = new Set<number>();
  private droppedAck = new Set<number>();
  private writeChunks: Uint8Array[] = [];

  constructor(initialPerf: Uint8Array) {
    this.storedPerf = initialPerf.slice();
  }

  resetInput(): void {
    this.queue = [];
  }

  async sendRequest(frame: Uint8Array): Promise<void> {
    this.readRequests.push(frame.slice());
    if (frame[1] === RECEIVER_READ_COMMANDS.performance) {
      this.queue.push(...receiverFrames(RECEIVER_READ_COMMANDS.performance, this.storedPerf));
    }
  }

  async sendPerformanceWritePacket(frame: Uint8Array): Promise<void> {
    const error = validateReceiverPerformanceWritePacket(frame);
    if (error) throw new Error(error);
    const seq = frame[3]!;
    if (this.failWriteAtPacket === seq) {
      this.failWriteAtPacket = null;
      throw new Error('simulated send failure');
    }
    this.writePackets.push(frame.slice());
    if (this.dropAckOnceAt.has(seq) && !this.droppedAck.has(seq)) {
      this.droppedAck.add(seq);
      return;
    }
    if (seq === 0) this.writeChunks = [];
    const len = frame[4]!;
    this.writeChunks[seq] = frame.slice(5, 5 + len);
    if (seq === RECEIVER_PERFORMANCE_PACKETS - 1 && !this.ignoreWriteUpdate) {
      const merged = new Uint8Array(128);
      let cursor = 0;
      for (const chunk of this.writeChunks) {
        merged.set(chunk, cursor);
        cursor += chunk.length;
      }
      this.storedPerf = merged;
    }
    this.queue.push(receiverAck(RECEIVER_PERFORMANCE_WRITE_COMMAND, frame[2]!, seq));
  }

  async nextFrame(_timeoutMs: number): Promise<ReceiverInputFrame | null> {
    return this.queue.shift() ?? null;
  }
}

class FakeWiredWriteIo implements WiredWriteIo {
  readFrames: Uint8Array[] = [];
  writeFrames: Uint8Array[] = [];
  storedPerf: Uint8Array;
  private lastRead: Uint8Array | null = null;
  ignoreWriteUpdate = false;
  failWriteOnce = false;

  constructor(initialPerf: Uint8Array) {
    this.storedPerf = initialPerf.slice();
  }

  async sendRead(frame: Uint8Array): Promise<void> {
    this.lastRead = frame.slice();
    this.readFrames.push(frame.slice());
  }

  async receiveFeature(): Promise<Uint8Array> {
    const body = new Uint8Array(WIRED_FEATURE_DATA_LEN);
    body.set(this.lastRead!.subarray(1, 8), 0);
    body.set(this.storedPerf, 7);
    return body;
  }

  async sendPerformanceWrite(frame: Uint8Array): Promise<void> {
    const error = validateWiredPerformanceWriteRequest(frame[0]!, frame.subarray(1));
    if (error) throw new Error(error);
    if (this.failWriteOnce) {
      this.failWriteOnce = false;
      throw new Error('simulated wired write failure');
    }
    this.writeFrames.push(frame.slice());
    if (!this.ignoreWriteUpdate) {
      this.storedPerf = frame.slice(8, 8 + 128);
    }
  }

  async sleep(_ms: number): Promise<void> {}
}

beforeEach(() => {
  resetLightingWriteClock();
});

describe('lighting mode mutation and packet guards', () => {
  it('only alters lightType and lightMode at the active model offsets', () => {
    const g75 = getDefaultModel();
    const original = makePerfBlock(g75, 18, 1); // live G75 Pro custom lighting
    const updated = applyLightingModeToBlock(original, g75, 3);
    expect(updated[g75.perfLightType]).toBe(0);
    expect(updated[g75.perfLightMode]).toBe(3);
    expect(validateLightingModeMutation(original, updated, g75, 3)).toBeNull();

    const tampered = updated.slice();
    tampered[g75.perfSleep] = 60;
    expect(validateLightingModeMutation(original, tampered, g75, 3)).toMatch(/other settings/);

    const groupB = getModel('G87_V2')!;
    const origB = makePerfBlock(groupB, 1, 0);
    const customB = applyLightingModeToBlock(origB, groupB, groupB.customLightMode);
    expect(customB[groupB.perfLightType]).toBe(1);
    expect(customB[groupB.perfLightMode]).toBe(19);
    expect(() => applyLightingModeToBlock(origB, groupB, 21)).toThrow(/not supported/);
  });

  it('builds and validates 10 receiver 0x04 performance packets matching the desktop format', () => {
    const perf = makePerfBlock(getDefaultModel(), 3, 0);
    const packets = buildReceiverPerformanceWritePackets(perf);
    expect(packets).toHaveLength(10);
    for (let i = 0; i < 9; i += 1) {
      expect(packets[i]![4]).toBe(14);
      expect(validateReceiverPerformanceWritePacket(packets[i]!)).toBeNull();
    }
    expect(packets[9]![4]).toBe(2);
    expect(packets[9]![5]).toBe(0x5a);
    expect(packets[9]![6]).toBe(0xa5);
    expect(validateReceiverPerformanceWritePacket(packets[9]!)).toBeNull();

    const wrongCmd = packets[0]!.slice();
    wrongCmd[1] = 0x01;
    wrongCmd[19] = receiverChecksum(wrongCmd.subarray(0, 19));
    expect(validateReceiverPerformanceWritePacket(wrongCmd)).toMatch(/only lighting-mode performance writes/);

    const badTrailer = packets[9]!.slice();
    badTrailer[6] = 0x00;
    badTrailer[19] = receiverChecksum(badTrailer.subarray(0, 19));
    expect(validateReceiverPerformanceWritePacket(badTrailer)).toMatch(/5a a5/);

    const badPad = packets[9]!.slice();
    badPad[10] = 1;
    badPad[19] = receiverChecksum(badPad.subarray(0, 19));
    expect(validateReceiverPerformanceWritePacket(badPad)).toMatch(/non-zero trailing padding/);
  });

  it('builds and validates 520-byte wired 0x04 performance write frames', () => {
    const perf = makePerfBlock(getDefaultModel(), 3, 0);
    const frame = buildWiredPerformanceWriteFrame(0x06, perf);
    expect(frame).toHaveLength(WIRED_FRAME_LEN);
    expect(frame[0]).toBe(0x06);
    expect([...frame.subarray(1, 8)]).toEqual([...WIRED_PERFORMANCE_WRITE_HEADER]);
    expect(validateWiredPerformanceWriteRequest(0x06, frame.subarray(1))).toBeNull();
    expect(validateWiredPerformanceWriteRequest(0x09, frame.subarray(1))).toBeNull();

    const wrongCmd = frame.subarray(1).slice();
    wrongCmd[0] = 0x03;
    expect(validateWiredPerformanceWriteRequest(0x06, wrongCmd)).toMatch(/only lighting-mode performance writes/);

    const badPad = frame.subarray(1).slice();
    badPad[300] = 0xff;
    expect(validateWiredPerformanceWriteRequest(0x06, badPad)).toMatch(/non-zero trailing padding/);
  });

  it('enforces the WebHID transport guards before sending any write report', async () => {
    const sentReports: Array<{ reportId: number; data: Uint8Array }> = [];
    const sentFeature: Array<{ reportId: number; data: Uint8Array }> = [];
    const rxDevice = {
      ...RECEIVER_IDS,
      productName: 'MCHOSE',
      opened: true,
      open: async () => {},
      close: async () => {},
      sendReport: async (reportId: number, data: Uint8Array) => {
        sentReports.push({ reportId, data: data.slice() });
      },
      sendFeatureReport: async () => {},
      receiveFeatureReport: async () => new DataView(new ArrayBuffer(0)),
      addEventListener: () => {},
      removeEventListener: () => {},
    } as unknown as HidDeviceLike;
    const rx = new ReceiverTransport(rxDevice);
    const packets = buildReceiverPerformanceWritePackets(makePerfBlock(getDefaultModel(), 3, 0));
    await rx.sendPerformanceWritePacket(packets[0]!);
    expect(sentReports).toHaveLength(1);
    const badRx = packets[0]!.slice();
    badRx[1] = 0x03;
    badRx[19] = receiverChecksum(badRx.subarray(0, 19));
    await expect(rx.sendPerformanceWritePacket(badRx)).rejects.toThrow(/0x04/);
    expect(sentReports).toHaveLength(1);

    const wiredDevice = {
      ...WIRED_IDS,
      productName: 'MCHOSE',
      opened: true,
      open: async () => {},
      close: async () => {},
      sendReport: async () => {},
      sendFeatureReport: async (reportId: number, data: Uint8Array) => {
        sentFeature.push({ reportId, data: data.slice() });
      },
      receiveFeatureReport: async () => new DataView(new ArrayBuffer(0)),
      addEventListener: () => {},
      removeEventListener: () => {},
    } as unknown as HidDeviceLike;
    const wired = new WiredTransport(wiredDevice);
    const frame = buildWiredPerformanceWriteFrame(0x06, makePerfBlock(getDefaultModel(), 3, 0));
    await wired.sendPerformanceWrite(frame);
    expect(sentFeature).toHaveLength(1);
    const badWired = frame.slice();
    badWired[1] = 0x06;
    await expect(wired.sendPerformanceWrite(badWired)).rejects.toThrow(/0x04/);
    expect(sentFeature).toHaveLength(1);
  });
});

describe('receiver and wired lighting-mode transactions', () => {
  it('retries a missing receiver ACK and switches live custom lighting with readback', async () => {
    let clock = 0;
    const sleeps: number[] = [];
    const model = getDefaultModel();
    const initial = makePerfBlock(model, 18, 1);
    const io = new FakeReceiverWriteIo(initial);
    io.dropAckOnceAt.add(2);

    const result = await applyReceiverLightingMode(io, model, 3, {
      receiverTiming: { responseTimeoutMs: 100, retryWindowMs: 100, retryAttempts: 1, retryIdleMs: 10, retryTotalMs: 500 },
      receiverWriteTiming: { writeGapMs: 1200, settleMs: 250, ackAttempts: 3, ackWindowMs: 100, ackGapMs: 10 },
      now: () => {
        clock += 2;
        return clock;
      },
      sleep: async (ms) => {
        sleeps.push(ms);
        clock += ms;
      },
    });

    expect(result.status).toBe('applied');
    expect(result.fromMode).toBe(18);
    expect(result.fromLightType).toBe(1);
    expect(result.toMode).toBe(3);
    expect(result.toLightType).toBe(0);
    expect(result.readbackMatched).toBe(true);
    expect(result.restored).toBe(false);
    expect(io.writePackets).toHaveLength(11); // 10 packets + 1 retried packet 2
    expect(sleeps).toContain(250);

    // Restoring immediately waits for the remaining 1.2 s write gap and brings back mode 18 / lightType 1.
    const restore = await restoreReceiverPerformance(io, model, result.originalPerf, {
      receiverTiming: { responseTimeoutMs: 100, retryWindowMs: 100, retryAttempts: 1, retryIdleMs: 10, retryTotalMs: 500 },
      receiverWriteTiming: { writeGapMs: 1200, settleMs: 250, ackAttempts: 2, ackWindowMs: 100, ackGapMs: 10 },
      now: () => {
        clock += 2;
        return clock;
      },
      sleep: async (ms) => {
        sleeps.push(ms);
        clock += ms;
      },
    });
    expect(restore.restoreVerified).toBe(true);
    expect(bytesEqual(io.storedPerf, initial)).toBe(true);
    expect(sleeps.some((ms) => ms > 500)).toBe(true);
  });

  it('restores and verifies the original block when receiver readback mismatches', async () => {
    let clock = 0;
    const model = getDefaultModel();
    const initial = makePerfBlock(model, 1, 0);
    const io = new FakeReceiverWriteIo(initial);
    io.ignoreWriteUpdate = true;

    const result = await applyReceiverLightingMode(io, model, 3, {
      receiverTiming: { responseTimeoutMs: 100, retryWindowMs: 100, retryAttempts: 1, retryIdleMs: 10, retryTotalMs: 500 },
      receiverWriteTiming: { writeGapMs: 0, settleMs: 0, ackAttempts: 1, ackWindowMs: 100, ackGapMs: 0 },
      now: () => {
        clock += 1;
        return clock;
      },
      sleep: async () => {},
    });

    expect(result.status).toBe('failed');
    expect(result.readbackMatched).toBe(false);
    expect(result.restored).toBe(true);
    expect(result.restoreVerified).toBe(true);
    expect(result.error).toMatch(/restored and verified/);
  });

  it('reports restored=false when the receiver restore write cannot be confirmed', async () => {
    let clock = 0;
    const model = getDefaultModel();
    const initial = makePerfBlock(model, 1, 0);
    const io = new FakeReceiverWriteIo(initial);
    io.ignoreWriteUpdate = true;
    const originalSend = io.sendPerformanceWritePacket.bind(io);
    let packetCalls = 0;
    io.sendPerformanceWritePacket = async (frame) => {
      packetCalls += 1;
      if (packetCalls > RECEIVER_PERFORMANCE_PACKETS) {
        throw new Error('restore write failed');
      }
      return originalSend(frame);
    };

    const result = await applyReceiverLightingMode(io, model, 3, {
      receiverTiming: { responseTimeoutMs: 100, retryWindowMs: 100, retryAttempts: 1, retryIdleMs: 10, retryTotalMs: 500 },
      receiverWriteTiming: { writeGapMs: 0, settleMs: 0, ackAttempts: 1, ackWindowMs: 100, ackGapMs: 0 },
      now: () => {
        clock += 1;
        return clock;
      },
      sleep: async () => {},
    });

    expect(result.status).toBe('failed');
    expect(result.restored).toBe(false);
    expect(result.restoreVerified).toBe(false);
    expect(result.error).toMatch(/Restore could not be confirmed/);

    const failedRestore = await restoreReceiverPerformance(io, model, initial, {
      receiverTiming: { responseTimeoutMs: 100, retryWindowMs: 100, retryAttempts: 1, retryIdleMs: 10, retryTotalMs: 500 },
      receiverWriteTiming: { writeGapMs: 0, settleMs: 0, ackAttempts: 1, ackWindowMs: 100, ackGapMs: 0 },
      now: () => {
        clock += 1;
        return clock;
      },
      sleep: async () => {},
    });
    expect(failedRestore.restored).toBe(false);
    expect(failedRestore.restoreVerified).toBe(false);
    expect(failedRestore.error).toMatch(/restore write failed/);
  });

  it('reports ACK failure clearly when writing receiver performance packets fails', async () => {
    let clock = 0;
    const io = new FakeReceiverWriteIo(makePerfBlock(getDefaultModel(), 1, 0));
    io.failWriteAtPacket = 0;
    await expect(
      writeReceiverPerformanceBlock(io, makePerfBlock(getDefaultModel(), 3, 0), {
        timing: { ackAttempts: 1, ackWindowMs: 5, ackGapMs: 0 },
        now: () => {
          clock += 10;
          return clock;
        },
        sleep: async () => {},
      }),
    ).rejects.toThrow(/No ACK for receiver 0x04 packet 0/);
  });

  it('switches, restores, and rolls back wired performance writes cleanly', async () => {
    const model = getModel('G87_V2')!;
    const initial = makePerfBlock(model, 1, 0);
    const io = new FakeWiredWriteIo(initial);
    const options = { wiredWriteGapMs: 0, wiredSettleMs: 0, now: () => 0, sleep: async () => {} };

    const applied = await applyWiredLightingMode(io, model, 3, options);
    expect(applied.status).toBe('applied');
    expect(io.writeFrames[0]![0]).toBe(0x09); // group-B report ID
    expect(bytesEqual(io.readFrames[0]!.subarray(1, 8), Uint8Array.from(WIRED_PERFORMANCE_HEADER))).toBe(true);
    expect(io.storedPerf[model.perfLightMode]).toBe(3);

    const unchanged = await applyWiredLightingMode(io, model, 3, options);
    expect(unchanged.status).toBe('unchanged');
    expect(io.writeFrames).toHaveLength(1);

    const restored = await restoreWiredPerformance(io, model, applied.originalPerf, options);
    expect(restored.restoreVerified).toBe(true);
    expect(bytesEqual(io.storedPerf, initial)).toBe(true);

    io.failWriteOnce = true;
    const failed = await applyWiredLightingMode(io, model, 3, options);
    expect(failed.status).toBe('failed');
    expect(failed.readbackMatched).toBe(false);
    expect(failed.restored).toBe(true);
    expect(failed.restoreVerified).toBe(true);
    expect(failed.error).toMatch(/restored and verified/);
  });

  it('reports restored=false when a wired restore write fails', async () => {
    const model = getModel('G87_V2')!;
    const io = new FakeWiredWriteIo(makePerfBlock(model, 1, 0));
    io.ignoreWriteUpdate = true;
    const originalSend = io.sendPerformanceWrite.bind(io);
    let writes = 0;
    io.sendPerformanceWrite = async (frame) => {
      writes += 1;
      if (writes > 1) throw new Error('wired restore failed');
      return originalSend(frame);
    };

    const failed = await applyWiredLightingMode(io, model, 3, {
      wiredWriteGapMs: 0,
      wiredSettleMs: 0,
      now: () => 0,
      sleep: async () => {},
    });
    expect(failed.status).toBe('failed');
    expect(failed.restored).toBe(false);
    expect(failed.restoreVerified).toBe(false);
    expect(failed.error).toMatch(/Restore could not be confirmed: wired restore failed/);
  });
});
