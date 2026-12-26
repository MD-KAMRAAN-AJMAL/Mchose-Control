import { describe, expect, it } from 'vitest';
import {
  WIRED_BATTERY_HEADER,
  WIRED_FEATURE_DATA_LEN,
  WIRED_FRAME_LEN,
  WIRED_LIGHTING_HEADER,
  WIRED_MACRO_HEADER,
  WIRED_PERFORMANCE_HEADER,
  WIRED_READ_ATTEMPTS,
  WIRED_READ_SETTLE_MS,
  WIRED_RGB_HEADER,
  WiredReadError,
  buildWiredReadFrame,
  parseWiredReadResponse,
  readWiredBlock,
  validateWiredReadRequest,
  wiredKeyLayerHeader,
  type WiredReadIo,
} from '../src/lib/protocol/wired';
import { bytesEqual } from '../src/lib/hex';

function featureRequestData(header: ArrayLike<number>): Uint8Array {
  const data = new Uint8Array(WIRED_FEATURE_DATA_LEN);
  data.set(header, 0);
  return data;
}

/** Builds a response body with echo header + data, matching the 519-byte device layout. */
function wiredReplyBody(header: Uint8Array, data: number[]): Uint8Array {
  const body = new Uint8Array(WIRED_FEATURE_DATA_LEN);
  body.set(header.subarray(0, 7), 0);
  body.set(data, 7);
  return body;
}

interface WiredHarness {
  io: WiredReadIo;
  sent: Uint8Array[];
  sleeps: number[];
}

function scriptedWired(replies: Array<Uint8Array | Error>): WiredHarness {
  const sent: Uint8Array[] = [];
  const sleeps: number[] = [];
  let index = 0;
  return {
    sent,
    sleeps,
    io: {
      async sendRead(frame) {
        sent.push(frame.slice());
      },
      async receiveFeature() {
        const next = replies[index] ?? replies[replies.length - 1]!;
        index += 1;
        if (next instanceof Error) throw next;
        return next;
      },
      async sleep(ms) {
        sleeps.push(ms);
      },
    },
  };
}

describe('wired feature-report framing and guard', () => {
  it('builds a 520-byte feature frame with report ID and zero padding', () => {
    const frame = buildWiredReadFrame(0x06, Uint8Array.from(WIRED_BATTERY_HEADER));
    expect(frame).toHaveLength(WIRED_FRAME_LEN);
    expect(frame[0]).toBe(0x06);
    expect([...frame.subarray(1, 8)]).toEqual([...WIRED_BATTERY_HEADER]);
    expect(frame.subarray(8).every((byte) => byte === 0)).toBe(true);
    expect(frame.subarray(1)).toHaveLength(WIRED_FEATURE_DATA_LEN);
  });

  it('accepts each fixed read header on report IDs 0x06 and 0x09', () => {
    for (const reportId of [0x06, 0x09]) {
      for (const header of [
        WIRED_BATTERY_HEADER,
        WIRED_PERFORMANCE_HEADER,
        WIRED_LIGHTING_HEADER,
        WIRED_RGB_HEADER,
        wiredKeyLayerHeader(0),
        wiredKeyLayerHeader(1),
        wiredKeyLayerHeader(2),
      ]) {
        expect(validateWiredReadRequest(reportId, featureRequestData(header))).toBeNull();
      }
      expect(validateWiredReadRequest(reportId, featureRequestData(WIRED_MACRO_HEADER))).toBeNull();
    }
  });

  it('rejects write-like payloads, unknown report IDs, bad key layers and non-zero padding', () => {
    // A configuration-write style frame with a command byte is rejected.
    const writeStyle = new Uint8Array(WIRED_FEATURE_DATA_LEN);
    writeStyle.set([0x04, 0x00, 0x00, 0x01, 0x00, 0x80, 0x00], 0);
    writeStyle[40] = 0x5a;
    expect(validateWiredReadRequest(0x06, writeStyle)).toMatch(/unrecognized/i);

    expect(validateWiredReadRequest(0x07, featureRequestData(WIRED_BATTERY_HEADER))).toMatch(
      /Unsupported wired report ID/,
    );
    expect(validateWiredReadRequest(0x06, featureRequestData(WIRED_BATTERY_HEADER).slice(0, 518))).toMatch(
      /519 bytes/,
    );

    const badPadding = featureRequestData(WIRED_BATTERY_HEADER);
    badPadding[100] = 0x01;
    expect(validateWiredReadRequest(0x06, badPadding)).toMatch(/non-zero padding/i);

    const badMacroPadding = featureRequestData(WIRED_MACRO_HEADER);
    badMacroPadding[200] = 0x02;
    expect(validateWiredReadRequest(0x06, badMacroPadding)).toMatch(/non-zero padding in macro/i);

    const badMacroHeader = featureRequestData(WIRED_MACRO_HEADER);
    badMacroHeader[8] = 0x55;
    expect(validateWiredReadRequest(0x06, badMacroHeader)).toMatch(/unknown macro read header/i);

    const badKeyLayer = featureRequestData([0x83, 3, 0x00, 0x01, 0x00, 0xf8, 0x01]);
    expect(validateWiredReadRequest(0x06, badKeyLayer)).toMatch(/unrecognized/i);
  });

  it('throws from buildWiredReadFrame when the guard rejects a request', () => {
    expect(() => buildWiredReadFrame(0x08, Uint8Array.from(WIRED_BATTERY_HEADER))).toThrow(/Unsupported wired report ID/);
    expect(() => buildWiredReadFrame(0x06, new Uint8Array([0x04, 0, 0, 1, 0, 0, 0]))).toThrow(
      /unrecognized/i,
    );
  });
});

describe('wired feature response parsing', () => {
  const header = Uint8Array.from(WIRED_PERFORMANCE_HEADER);
  const data = [1, 2, 3, 4, 5, 6, 7, 8];

  it('accepts responses with or without the leading report ID byte', () => {
    const body = wiredReplyBody(header, data);
    const withoutId = parseWiredReadResponse(body, 0x06, header, 8);
    expect(withoutId).not.toBeNull();
    expect([...withoutId!.data]).toEqual(data);
    expect(withoutId!.stale).toBe(false);

    const withId = new Uint8Array(body.length + 1);
    withId[0] = 0x06;
    withId.set(body, 1);
    const parsed = parseWiredReadResponse(withId, 0x06, header, 8);
    expect([...parsed!.data]).toEqual(data);
  });

  it('flags stale replies whose data begins with the request header first four bytes', () => {
    const staleData = [header[0]!, header[1]!, header[2]!, header[3]!, 0, 0, 0, 0];
    const parsed = parseWiredReadResponse(wiredReplyBody(header, staleData), 0x06, header, 8);
    expect(parsed?.stale).toBe(true);
  });

  it('rejects mismatched echo headers and short replies', () => {
    const wrongEcho = new Uint8Array(WIRED_FEATURE_DATA_LEN);
    wrongEcho.set([0x87, 0, 0, 1, 0, 2, 0], 0);
    expect(parseWiredReadResponse(wrongEcho, 0x06, header, 8)).toBeNull();
    expect(parseWiredReadResponse(new Uint8Array(10), 0x06, header, 8)).toBeNull();
  });
});

describe('wired stable read transaction', () => {
  const header = Uint8Array.from(WIRED_PERFORMANCE_HEADER);
  const payload = Array.from({ length: 16 }, (_, index) => index + 1);
  const validReply = (withId: boolean) => {
    const body = wiredReplyBody(header, payload);
    if (!withId) return body;
    const out = new Uint8Array(body.length + 1);
    out[0] = 0x06;
    out.set(body, 1);
    return out;
  };

  it('requires two matching stable reads and sends the guarded frame before each read', async () => {
    const harness = scriptedWired([validReply(false), validReply(true)]);
    const outcome = await readWiredBlock(harness.io, 0x06, header, 16);
    expect(outcome.attempts).toBe(2);
    expect([...outcome.data]).toEqual(payload);
    expect(harness.sent).toHaveLength(2);
    for (const frame of harness.sent) {
      expect(frame).toHaveLength(WIRED_FRAME_LEN);
      expect(frame[0]).toBe(0x06);
      expect(bytesEqual(frame.subarray(1, 8), header.subarray(0, 7))).toBe(true);
      expect(validateWiredReadRequest(frame[0]!, frame.subarray(1))).toBeNull();
    }
    expect(harness.sleeps).toEqual([WIRED_READ_SETTLE_MS, WIRED_READ_SETTLE_MS]);
  });

  it('ignores stale replies and still succeeds on a later matching pair', async () => {
    const stale = wiredReplyBody(header, [header[0]!, header[1]!, header[2]!, header[3]!, 9, 9, 9, 9, 9, 9, 9, 9]);
    const harness = scriptedWired([validReply(false), stale, validReply(false)]);
    const outcome = await readWiredBlock(harness.io, 0x09, header, 16);
    expect(outcome.attempts).toBe(3);
    expect([...outcome.data]).toEqual(payload);
    expect(harness.sent).toHaveLength(3);
    expect(harness.sent[0]![0]).toBe(0x09);
  });

  it('restarts the stability comparison when values differ between attempts', async () => {
    const other = payload.map((value) => value + 1);
    const otherReply = wiredReplyBody(header, other);
    const harness = scriptedWired([validReply(false), otherReply, otherReply, otherReply]);
    const outcome = await readWiredBlock(harness.io, 0x06, header, 16);
    expect(outcome.attempts).toBe(3);
    expect([...outcome.data]).toEqual(other);
    expect(harness.sent).toHaveLength(3);
  });

  it('fails after six attempts without two matching reads', async () => {
    const replies: Uint8Array[] = [];
    for (let index = 0; index < WIRED_READ_ATTEMPTS; index += 1) {
      replies.push(wiredReplyBody(header, payload.map((value) => value + index)));
    }
    const harness = scriptedWired(replies);
    const error = await readWiredBlock(harness.io, 0x06, header, 16).catch((caught) => caught);
    expect(error).toBeInstanceOf(WiredReadError);
    expect((error as WiredReadError).attempts).toBe(WIRED_READ_ATTEMPTS);
    expect((error as WiredReadError).message).toMatch(/no matching stable reply/i);
    expect(harness.sent).toHaveLength(WIRED_READ_ATTEMPTS);
  });

  it('propagates send and receive failures with diagnostic context', async () => {
    const failingSend: WiredReadIo = {
      async sendRead() {
        throw new Error('device gone');
      },
      async receiveFeature() {
        return new Uint8Array(0);
      },
      async sleep() {},
    };
    await expect(readWiredBlock(failingSend, 0x06, header, 16)).rejects.toThrow(/query send failed: device gone/);

    const failingRead = scriptedWired([new Error('read timeout')]);
    await expect(readWiredBlock(failingRead.io, 0x06, header, 16)).rejects.toThrow(
      /query read failed: read timeout/,
    );
  });
});
