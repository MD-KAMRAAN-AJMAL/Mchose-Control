import { describe, expect, it } from 'vitest';
import {
  RECEIVER_CHUNK_LEN,
  RECEIVER_READ_COMMANDS,
  RECEIVER_REPORT_ID,
  RECEIVER_REPORT_LEN,
  RECEIVER_TIMING,
  assembleReceiverPayload,
  buildReceiverKeyLayerReadRequest,
  buildReceiverReadRequest,
  parseReceiverPacket,
  readReceiverPayload,
  receiverChecksum,
  validateReceiverReadRequest,
  type ReceiverInputFrame,
  type ReceiverIo,
  type ReceiverTiming,
} from '../src/lib/protocol/receiver';
import { bytesEqual } from '../src/lib/hex';
import { resolveWirelessSignature } from '../src/lib/models';

/** Builds a valid 20-byte receiver reply frame with the leading report ID. */
function replyFrame(
  command: number,
  count: number,
  sequence: number,
  payload: number[],
  layerOrPage = 0,
): Uint8Array {
  const frame = new Uint8Array(RECEIVER_REPORT_LEN + 1);
  frame[0] = RECEIVER_REPORT_ID;
  frame[1] = command;
  frame[2] = count;
  frame[3] = sequence;
  frame[4] = ((layerOrPage & 0x0f) << 4) | (payload.length & 0x0f);
  frame.set(payload, 5);
  frame[RECEIVER_REPORT_LEN] = receiverChecksum(frame.subarray(0, RECEIVER_REPORT_LEN));
  return frame;
}

const FAST_TIMING: Partial<ReceiverTiming> = {
  responseTimeoutMs: 300,
  retryWindowMs: 300,
  retryGapMs: 100,
  retryIdleMs: 180,
  retryTotalMs: 3000,
  retryAttempts: 5,
};

interface Harness {
  io: ReceiverIo;
  sent: Uint8Array[];
  sleeps: number[];
  now: () => number;
}

/**
 * Scripted receiver IO. Each `sendRequest` consumes one entry from `attempts`;
 * the entry is the list of input reports delivered for that attempt. `null`
 * simulates silence for the entire attempt window.
 */
function scriptedIo(
  attempts: Array<Array<{ reportId?: number; data: Uint8Array }> | null>,
  stepMs = 40,
): Harness {
  let clock = 0;
  const sent: Uint8Array[] = [];
  const sleeps: number[] = [];
  let attemptIndex = 0;
  let pending: Array<{ reportId?: number; data: Uint8Array }> = [];

  const io: ReceiverIo = {
    resetInput() {
      pending = [];
    },
    async sendRequest(frame: Uint8Array) {
      sent.push(frame.slice());
      const script = attempts[attemptIndex] ?? null;
      attemptIndex += 1;
      pending = script ? [...script] : [];
    },
    async nextFrame(timeoutMs: number): Promise<ReceiverInputFrame | null> {
      const next = pending.shift();
      if (next) {
        clock += stepMs;
        const data = next.data;
        return {
          reportId: next.reportId ?? RECEIVER_REPORT_ID,
          data: data.length === 20 && next.reportId === RECEIVER_REPORT_ID ? data.slice(1) : data,
        } as ReceiverInputFrame;
      }
      clock += timeoutMs;
      return null;
    },
  };
  return { io, sent, sleeps, now: () => clock };
}

/** Converts a 20-byte frame into the inputreport shape WebHID delivers (data excludes report ID). */
function report(frame: Uint8Array): { reportId: number; data: Uint8Array } {
  return { reportId: RECEIVER_REPORT_ID, data: frame.slice(1) };
}

describe('receiver checksum and request framing', () => {
  it('mirrors the current Rust dongle response and retry windows', () => {
    expect(RECEIVER_TIMING.responseTimeoutMs).toBe(1000);
    expect(RECEIVER_TIMING.retryWindowMs).toBe(1000);
  });

  it('builds 20-byte fixed read requests with the report ID included in the checksum', () => {
    const signature = buildReceiverReadRequest(RECEIVER_READ_COMMANDS.signature);
    expect(signature).toHaveLength(RECEIVER_REPORT_LEN + 1);
    expect([...signature]).toEqual([
      0x13, 0x05, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x19,
    ]);
    expect(signature[19]).toBe((0x13 + 0x05 + 0x01) & 0xff);

    const perf = buildReceiverReadRequest(RECEIVER_READ_COMMANDS.performance);
    expect(perf[1]).toBe(0x44);
    expect(perf[19]).toBe((0x13 + 0x44 + 0x01) & 0xff);
  });

  it('encodes the key layer selector in byte 4 and recomputes the checksum', () => {
    for (const layer of [0, 1, 2]) {
      const frame = buildReceiverKeyLayerReadRequest(layer);
      expect(frame[1]).toBe(0x41);
      expect(frame[4]).toBe(layer << 4);
      expect(validateReceiverReadRequest(frame)).toBeNull();
    }
    expect(() => buildReceiverKeyLayerReadRequest(3)).toThrow();
    expect(() => buildReceiverKeyLayerReadRequest(-1)).toThrow();
  });

  it('allowlists every fixed read request and rejects writes or malformed frames', () => {
    for (const command of Object.values(RECEIVER_READ_COMMANDS)) {
      expect(validateReceiverReadRequest(buildReceiverReadRequest(command))).toBeNull();
    }
    // A non-allowlisted command with an otherwise valid checksum is rejected.
    const writeLike = new Uint8Array(RECEIVER_REPORT_LEN + 1);
    writeLike[0] = 0x13;
    writeLike[1] = 0x01;
    writeLike[2] = 0x01;
    writeLike[RECEIVER_REPORT_LEN] = receiverChecksum(writeLike.subarray(0, RECEIVER_REPORT_LEN));
    expect(validateReceiverReadRequest(writeLike)).toMatch(/only fixed read commands/i);

    const badChecksum = buildReceiverReadRequest(RECEIVER_READ_COMMANDS.battery);
    badChecksum[19] = (badChecksum[19]! + 1) & 0xff;
    expect(validateReceiverReadRequest(badChecksum)).toMatch(/checksum/i);

    const nonZeroPayload = buildReceiverReadRequest(RECEIVER_READ_COMMANDS.rgb);
    nonZeroPayload[8] = 0x01;
    nonZeroPayload[19] = receiverChecksum(nonZeroPayload.subarray(0, RECEIVER_REPORT_LEN));
    expect(validateReceiverReadRequest(nonZeroPayload)).toMatch(/non-zero payload/i);

    const badLayer = buildReceiverKeyLayerReadRequest(1);
    badLayer[4] = 0x30;
    badLayer[19] = receiverChecksum(badLayer.subarray(0, RECEIVER_REPORT_LEN));
    expect(validateReceiverReadRequest(badLayer)).toMatch(/unsupported layer selector/i);

    const short = buildReceiverReadRequest(RECEIVER_READ_COMMANDS.signature).slice(0, 19);
    expect(validateReceiverReadRequest(short)).toMatch(/20 bytes/);
  });
});

describe('receiver packet parser', () => {
  it('parses full 20-byte frames and bare 19-byte frames', () => {
    const frame = replyFrame(0x05, 1, 0, [3, 0, 0, 0, 1, 0x15, 1, 0, 0, 0]);
    const full = parseReceiverPacket(frame, 0x05);
    expect(full.command).toBe(0x05);
    expect(full.count).toBe(1);
    expect(full.sequence).toBe(0);
    expect(full.payload).toHaveLength(10);
    expect(full.raw).toHaveLength(19);

    const bare = parseReceiverPacket(frame.slice(1), 0x05);
    expect([...bare.payload]).toEqual([...full.payload]);
    expect(bytesEqual(bare.raw, full.raw)).toBe(true);
  });

  it('decodes layer/page metadata and payload length from YY', () => {
    const frame = replyFrame(0x41, 1, 0, [1, 2, 3, 4, 5], 2);
    const packet = parseReceiverPacket(frame, 0x41);
    expect(packet.layerOrPage).toBe(2);
    expect(packet.payload).toHaveLength(5);
    expect([...packet.payload]).toEqual([1, 2, 3, 4, 5]);
  });

  it('rejects checksum errors, wrong commands, oversized lengths and invalid headers', () => {
    const good = replyFrame(0x44, 1, 0, [1, 2]);
    const badChecksum = good.slice();
    badChecksum[19] = (badChecksum[19]! ^ 0xff) & 0xff;
    expect(() => parseReceiverPacket(badChecksum)).toThrow(/checksum mismatch/i);

    expect(() => parseReceiverPacket(good, 0x45)).toThrow(/command mismatch/i);
    expect(() => parseReceiverPacket(good.slice(0, 10))).toThrow(/short/i);

    const oversized = replyFrame(0x44, 1, 0, []);
    oversized[4] = (oversized[4]! & 0xf0) | 15;
    oversized[19] = receiverChecksum(oversized.subarray(0, 19));
    expect(() => parseReceiverPacket(oversized)).toThrow(/header is invalid/i);

    const sequenceOutOfRange = replyFrame(0x44, 2, 2, [1]);
    expect(() => parseReceiverPacket(sequenceOutOfRange)).toThrow(/header is invalid/i);
  });
});

describe('receiver read assembly and retries', () => {
  it('assembles multi-packet replies, concatenates payload chunks and trims to expected length', async () => {
    const packets = [
      report(replyFrame(0x49, 2, 0, Array.from({ length: 14 }, (_, i) => i + 1))),
      report(replyFrame(0x49, 2, 1, [15, 16, 17])),
    ];
    const harness = scriptedIo([packets]);
    const result = await readReceiverPayload(
      harness.io,
      buildReceiverReadRequest(RECEIVER_READ_COMMANDS.lightingColors),
      { timing: FAST_TIMING, now: harness.now, sleep: async () => {} },
    );
    expect(result.count).toBe(2);
    expect(result.packets.size).toBe(2);
    expect(result.attempts).toBe(1);
    expect(result.sawAnyReply).toBe(true);
    const assembled = assembleReceiverPayload(result, 16, 'lighting colors', 0x49);
    expect([...assembled.data]).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);
    expect(assembled.full).toHaveLength(17);
    expect(harness.sent).toHaveLength(1);
  });

  it('retries when a partial reply was seen and completes on a later attempt', async () => {
    const firstPacket = report(replyFrame(0x43, 2, 0, Array.from({ length: 14 }, (_, i) => i + 1)));
    const secondPacket = report(replyFrame(0x43, 2, 1, [15, 16, 17, 18]));
    const harness = scriptedIo([[firstPacket], [firstPacket, secondPacket]]);
    const result = await readReceiverPayload(
      harness.io,
      buildReceiverReadRequest(RECEIVER_READ_COMMANDS.macro),
      { timing: FAST_TIMING, expectedLayerOrPage: 0, now: harness.now, sleep: async () => {} },
    );
    expect(result.attempts).toBe(2);
    expect(result.count).toBe(2);
    expect(result.packets.size).toBe(2);
    expect(result.sawAnyReply).toBe(true);
    expect(harness.sent).toHaveLength(2);
    const assembled = assembleReceiverPayload(result, 18, 'macro table', 0x43);
    expect(assembled.full).toHaveLength(18);
    expect([...assembled.data]).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18]);
  });

  it('rejects duplicate sequence packets whose payload changes during one read', async () => {
    const first = report(replyFrame(0x41, 2, 0, [1, 2, 3]));
    const conflicting = report(replyFrame(0x41, 2, 0, [9, 9, 9]));
    const harness = scriptedIo([[first, conflicting]]);
    await expect(
      readReceiverPayload(harness.io, buildReceiverKeyLayerReadRequest(0), {
        timing: FAST_TIMING,
        expectedLayerOrPage: 0,
        now: harness.now,
        sleep: async () => {},
      }),
    ).rejects.toThrow(/changed during the same read/i);
  });

  it('rejects a packet count that changes mid-read', async () => {
    const a = report(replyFrame(0x41, 2, 0, [1, 2, 3]));
    const b = report(replyFrame(0x41, 3, 1, [4, 5, 6]));
    const harness = scriptedIo([[a, b]]);
    await expect(
      readReceiverPayload(harness.io, buildReceiverKeyLayerReadRequest(0), {
        timing: FAST_TIMING,
        expectedLayerOrPage: 0,
        now: harness.now,
        sleep: async () => {},
      }),
    ).rejects.toThrow(/changed packet count/i);
  });

  it('ignores packets for other commands and other layer/page metadata', async () => {
    const wrongLayer = report(replyFrame(0x41, 1, 0, [7, 7, 7], 1));
    const rightLayer = report(replyFrame(0x41, 1, 0, [1, 2, 3, 4], 2));
    const wrongCommand = report(replyFrame(0x44, 1, 0, [5, 5], 2));
    const harness = scriptedIo([[wrongCommand, wrongLayer, rightLayer]]);
    const result = await readReceiverPayload(harness.io, buildReceiverKeyLayerReadRequest(2), {
      timing: FAST_TIMING,
      expectedLayerOrPage: 2,
      now: harness.now,
      sleep: async () => {},
    });
    expect(result.count).toBe(1);
    expect([...result.packets.get(0)!]).toEqual([1, 2, 3, 4]);
  });

  it('fails with incomplete response when a multi-packet reply never completes', async () => {
    // Only sequence 0 arrives on every attempt; sequence 1 never shows up.
    const onlyFirst = report(replyFrame(0x43, 2, 0, [1, 2, 3]));
    const harness = scriptedIo([[onlyFirst], [onlyFirst], [onlyFirst], [onlyFirst], [onlyFirst]]);
    const result = await readReceiverPayload(
      harness.io,
      buildReceiverReadRequest(RECEIVER_READ_COMMANDS.macro),
      {
        timing: { ...FAST_TIMING, retryAttempts: 2 },
        expectedLayerOrPage: 0,
        now: harness.now,
        sleep: async () => {},
      },
    );
    expect(result.count).toBe(2);
    expect(result.packets.size).toBe(1);
    expect(() => assembleReceiverPayload(result, 512, 'macro table', 0x43)).toThrow(/Incomplete/i);
  });

  it('stops after a silent first attempt instead of spending the retry budget', async () => {
    const harness = scriptedIo([null, null, null, null, null]);
    const result = await readReceiverPayload(
      harness.io,
      buildReceiverReadRequest(RECEIVER_READ_COMMANDS.signature),
      {
        timing: { ...FAST_TIMING, retryAttempts: 5 },
        now: harness.now,
        sleep: async () => {},
      },
    );
    expect(result.sawAnyReply).toBe(false);
    expect(result.count).toBeNull();
    expect(result.attempts).toBe(1);
    expect(harness.sent).toHaveLength(1);
    expect(() =>
      assembleReceiverPayload(result, 6, 'model signature', RECEIVER_READ_COMMANDS.signature),
    ).toThrow(/No response/i);
  });

  it('stops retrying once the configured attempt budget is exhausted after a partial reply', async () => {
    const onlyFirst = report(replyFrame(0x43, 2, 0, [1, 2, 3]));
    const harness = scriptedIo([[onlyFirst], [onlyFirst], [onlyFirst], [onlyFirst]]);
    const result = await readReceiverPayload(
      harness.io,
      buildReceiverReadRequest(RECEIVER_READ_COMMANDS.macro),
      {
        timing: { ...FAST_TIMING, retryAttempts: 2 },
        expectedLayerOrPage: 0,
        now: harness.now,
        sleep: async () => {},
      },
    );
    expect(result.attempts).toBe(2);
    expect(result.sawAnyReply).toBe(true);
    expect(harness.sent).toHaveLength(2);
    expect(() => assembleReceiverPayload(result, 512, 'macro table', 0x43)).toThrow(/Incomplete/i);
  });

  it('decodes a sample G75 Pro signature reply into the verified model', async () => {
    const signaturePayload = [3, 0, 0, 0, 1, 0x15, 1, 0, 0, 0];
    const harness = scriptedIo([[report(replyFrame(0x05, 1, 0, signaturePayload))]]);
    const result = await readReceiverPayload(
      harness.io,
      buildReceiverReadRequest(RECEIVER_READ_COMMANDS.signature),
      { timing: FAST_TIMING, now: harness.now, sleep: async () => {} },
    );
    const assembled = assembleReceiverPayload(result, 6, 'model signature', 0x05);
    const resolved = resolveWirelessSignature(assembled.data);
    expect(resolved.model.id).toBe('G75_Pro');
    expect(resolved.detected).toBe(true);
    expect(resolved.detection).toBe('wireless-signature');
    expect(resolved.signatureHex).toBe('030000000115');
    expect(RECEIVER_CHUNK_LEN).toBe(14);
  });

  it('throws when the reply is shorter than the expected payload length', async () => {
    const harness = scriptedIo([[report(replyFrame(0x4a, 1, 0, [64, 1]))]]);
    const result = await readReceiverPayload(
      harness.io,
      buildReceiverReadRequest(RECEIVER_READ_COMMANDS.battery),
      { timing: FAST_TIMING, now: harness.now, sleep: async () => {} },
    );
    expect(() => assembleReceiverPayload(result, 128, 'performance', 0x44)).toThrow(/expected at least 128/i);
  });
});
