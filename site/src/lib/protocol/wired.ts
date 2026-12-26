/**
 * Wired feature-report framing (report ID 0x06 / 0x09).
 *
 * Mirrors `read_vendor_block_with_header` and `send_performance_block` in
 * `src/protocol/keyboard.rs`: 520-byte feature report = report ID byte +
 * 519-byte payload. Read requests stay locked behind `validateWiredReadRequest`.
 * The only write helper in the browser project is the guarded performance-block
 * write (`0x04`) used exclusively to switch lighting mode or restore the
 * original captured performance block.
 */

import type { ModelSpec } from '../models';
import { bytesEqual } from '../hex';

export const WIRED_FRAME_LEN = 520;
/** Payload bytes sent to WebHID `sendFeatureReport(reportId, data)` (report ID excluded). */
export const WIRED_FEATURE_DATA_LEN = WIRED_FRAME_LEN - 1;
export const WIRED_READ_SETTLE_MS = 160;
export const WIRED_READ_ATTEMPTS = 6;
export const WIRED_WRITE_GAP_MS = 1200;
export const WIRED_WRITE_SETTLE_MS = 350;
export const WIRED_PERFORMANCE_LEN = 128;

export const WIRED_BATTERY_HEADER = [0x87, 0x00, 0x00, 0x01, 0x00, 0x02, 0x00] as const;
export const WIRED_PERFORMANCE_HEADER = [0x84, 0x00, 0x00, 0x01, 0x00, 0x80, 0x00] as const;
export const WIRED_PERFORMANCE_WRITE_HEADER = [0x04, 0x00, 0x00, 0x01, 0x00, 0x80, 0x00] as const;
export const WIRED_LIGHTING_HEADER = [0x8a, 0x00, 0x00, 0x01, 0x00, 0x00, 0x02] as const;
export const WIRED_RGB_HEADER = [0x86, 0x00, 0x00, 0x01, 0x00, 0x7a, 0x01] as const;
/** M HUB `getMacro` read header (11 bytes). Only the first seven echo back. */
export const WIRED_MACRO_HEADER = [
  0x82, 0x00, 0x00, 0x01, 0x00, 0x04, 0x00, 0x00, 0x04, 0x00, 0x00,
] as const;

export function wiredKeyLayerHeader(layer: number): Uint8Array {
  if (!Number.isInteger(layer) || layer < 0 || layer > 2) {
    throw new Error('Wired key layer must be 0, 1, or 2.');
  }
  return Uint8Array.from([0x83, layer, 0x00, 0x01, 0x00, 0xf8, 0x01]);
}

export interface WiredReadDefinition {
  header: Uint8Array;
  expectedLen(model: ModelSpec): number;
}

export const WIRED_READS = {
  battery: { header: Uint8Array.from(WIRED_BATTERY_HEADER), expectedLen: () => 2 },
  performance: {
    header: Uint8Array.from(WIRED_PERFORMANCE_HEADER),
    expectedLen: (model: ModelSpec) => model.perfLen,
  },
  lightingColors: {
    header: Uint8Array.from(WIRED_LIGHTING_HEADER),
    expectedLen: (model: ModelSpec) => model.lightLen,
  },
  keyLayer: {
    // Use `wiredKeyLayerHeader(layer)` for a specific layer.
    header: Uint8Array.from([0x83, 0x00, 0x00, 0x01, 0x00, 0xf8, 0x01]),
    expectedLen: (model: ModelSpec) => model.keyTableLen,
  },
  rgb: {
    header: Uint8Array.from(WIRED_RGB_HEADER),
    expectedLen: (model: ModelSpec) => model.rgbLen,
  },
  macro: { header: Uint8Array.from(WIRED_MACRO_HEADER), expectedLen: () => 512 },
} as const satisfies Record<string, WiredReadDefinition>;

const ALLOWED_REPORT_IDS = new Set([0x06, 0x09]);

function headerMatches(data: Uint8Array): boolean {
  const starts = (header: readonly number[]) => header.every((byte, index) => data[index] === byte);
  if (data.length >= 7) {
    const prefix = data.subarray(0, 7);
    if (
      bytesEqual(prefix, WIRED_BATTERY_HEADER) ||
      bytesEqual(prefix, WIRED_PERFORMANCE_HEADER) ||
      bytesEqual(prefix, WIRED_LIGHTING_HEADER) ||
      bytesEqual(prefix, WIRED_RGB_HEADER) ||
      (prefix[0] === 0x83 &&
        prefix[2] === 0x00 &&
        prefix[3] === 0x01 &&
        prefix[4] === 0x00 &&
        prefix[5] === 0xf8 &&
        prefix[6] === 0x01 &&
        (prefix[1] ?? 0xff) <= 2)
    ) {
      return true;
    }
  }
  if (data.length >= WIRED_MACRO_HEADER.length && starts(WIRED_MACRO_HEADER)) return true;
  return false;
}

/**
 * Guard used by the WebHID transport before every `sendFeatureReport`: a
 * request is accepted only when it is one of the fixed read headers, padded
 * with zeros to 519 bytes. Configuration-write payloads are rejected.
 */
export function validateWiredReadRequest(reportId: number, data: Uint8Array): string | null {
  if (!ALLOWED_REPORT_IDS.has(reportId)) {
    return `Unsupported wired report ID 0x${reportId.toString(16)}.`;
  }
  if (data.length !== WIRED_FEATURE_DATA_LEN) {
    return `Wired read payload must be ${WIRED_FEATURE_DATA_LEN} bytes (got ${data.length}).`;
  }
  if (data[0] === 0x82) {
    const headerLen = WIRED_MACRO_HEADER.length;
    if (!WIRED_MACRO_HEADER.every((byte, index) => data[index] === byte)) {
      return 'Refusing unknown macro read header.';
    }
    for (let index = headerLen; index < data.length; index += 1) {
      if (data[index] !== 0) return 'Refusing non-zero padding in macro read request.';
    }
    return null;
  }
  if (!headerMatches(data)) return 'Refusing unrecognized wired feature request (read-only guard).';
  for (let index = 7; index < data.length; index += 1) {
    if (data[index] !== 0) return 'Refusing non-zero padding in wired read request.';
  }
  return null;
}

/**
 * Separate guard for the single supported write path: a 128-byte performance
 * block write (`command 0x04`) with a valid `5a a5` trailer and zero padding.
 */
export function validateWiredPerformanceWriteRequest(
  reportId: number,
  data: Uint8Array,
): string | null {
  if (!ALLOWED_REPORT_IDS.has(reportId)) {
    return `Unsupported wired report ID 0x${reportId.toString(16)}.`;
  }
  if (data.length !== WIRED_FEATURE_DATA_LEN) {
    return `Wired performance write payload must be ${WIRED_FEATURE_DATA_LEN} bytes (got ${data.length}).`;
  }
  if (!bytesEqual(data.subarray(0, 7), WIRED_PERFORMANCE_WRITE_HEADER)) {
    return 'Refusing wired write: only lighting-mode performance writes (0x04) are allowed.';
  }
  const blockEnd = 7 + WIRED_PERFORMANCE_LEN;
  if (data[blockEnd - 2] !== 0x5a || data[blockEnd - 1] !== 0xa5) {
    return 'Refusing wired performance write without the 5a a5 signature trailer.';
  }
  for (let index = blockEnd; index < data.length; index += 1) {
    if (data[index] !== 0) {
      return 'Refusing wired performance write with non-zero trailing padding.';
    }
  }
  return null;
}

/** Build the 520-byte feature report for writing a 128-byte performance block. */
export function buildWiredPerformanceWriteFrame(
  reportId: number,
  block: Uint8Array,
): Uint8Array {
  if (block.length !== WIRED_PERFORMANCE_LEN) {
    throw new Error(
      `Refusing to write unexpected performance block size ${block.length} (expected ${WIRED_PERFORMANCE_LEN}).`,
    );
  }
  const frame = new Uint8Array(WIRED_FRAME_LEN);
  frame[0] = reportId;
  frame.set(WIRED_PERFORMANCE_WRITE_HEADER, 1);
  frame.set(block, 8);
  const error = validateWiredPerformanceWriteRequest(reportId, frame.subarray(1));
  if (error) throw new Error(error);
  return frame;
}

export interface WiredWriteIo extends WiredReadIo {
  /** Send a guarded 520-byte performance-write frame (`command 0x04`). */
  sendPerformanceWrite(frame: Uint8Array): Promise<void>;
}

/** Build the 520-byte feature report including report ID, as sent by the desktop app. */
export function buildWiredReadFrame(reportId: number, header: Uint8Array): Uint8Array {
  if (header.length < 7 || header.length > 64) {
    throw new Error(`Unsupported wired feature read header length ${header.length}.`);
  }
  const frame = new Uint8Array(WIRED_FRAME_LEN);
  frame[0] = reportId;
  frame.set(header, 1);
  const error = validateWiredReadRequest(reportId, frame.subarray(1));
  if (error) throw new Error(error);
  return frame;
}

/** Normalize a WebHID feature response that may or may not include the report ID. */
export function normalizeWiredFeatureResponse(raw: Uint8Array, reportId: number): Uint8Array {
  return raw.length > 0 && raw[0] === reportId ? raw.subarray(1) : raw;
}

export interface ParsedWiredResponse {
  data: Uint8Array;
  /** True when the data starts with the request header's first four bytes (stale echo). */
  stale: boolean;
}

/** Parse one feature response, applying the same validation as the desktop app. */
export function parseWiredReadResponse(
  raw: Uint8Array,
  reportId: number,
  header: Uint8Array,
  length: number,
): ParsedWiredResponse | null {
  const body = normalizeWiredFeatureResponse(raw, reportId);
  if (body.length < 7 + length) return null;
  const echoHeader = header.subarray(0, 7);
  if (!bytesEqual(body.subarray(0, 7), echoHeader)) return null;
  const data = body.slice(7, 7 + length);
  const stale = data.length >= 4 && bytesEqual(data.subarray(0, 4), echoHeader.subarray(0, 4));
  return { data, stale };
}

export interface WiredReadIo {
  /** Send the full 520-byte frame (transport passes `frame.slice(1)` to WebHID). */
  sendRead(frame: Uint8Array): Promise<void>;
  /** Read one feature report as raw bytes (with or without the leading report ID). */
  receiveFeature(): Promise<Uint8Array>;
  sleep(ms: number): Promise<void>;
}

export class WiredReadError extends Error {
  readonly attempts: number;
  readonly receivedBytes: number | null;
  constructor(message: string, attempts: number, receivedBytes: number | null = null) {
    super(message);
    this.name = 'WiredReadError';
    this.attempts = attempts;
    this.receivedBytes = receivedBytes;
  }
}

export interface WiredReadOutcome {
  data: Uint8Array;
  attempts: number;
}

function defaultSleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/**
 * Read one wired block transactionally (read-only): up to six request/response
 * attempts, two matching stable replies, rejecting short/mismatched/stale
 * responses exactly like `read_vendor_block_with_header`.
 */
export async function readWiredBlock(
  io: WiredReadIo,
  reportId: number,
  header: Uint8Array,
  length: number,
): Promise<WiredReadOutcome> {
  const frame = buildWiredReadFrame(reportId, header);
  const sendData = frame.subarray(1);
  const guardError = validateWiredReadRequest(reportId, sendData);
  if (guardError) throw new WiredReadError(guardError, 0);

  let previous: Uint8Array | null = null;
  let lastReceived: number | null = null;
  for (let attempt = 1; attempt <= WIRED_READ_ATTEMPTS; attempt += 1) {
    try {
      await io.sendRead(frame);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      throw new WiredReadError(`query send failed: ${message}`, attempt, lastReceived);
    }
    await io.sleep(WIRED_READ_SETTLE_MS);
    let raw: Uint8Array;
    try {
      raw = await io.receiveFeature();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      throw new WiredReadError(`query read failed: ${message}`, attempt, lastReceived);
    }
    lastReceived = raw.length;
    const parsed = parseWiredReadResponse(raw, reportId, header, length);
    if (!parsed || parsed.stale) continue;
    if (previous && bytesEqual(previous, parsed.data)) {
      return { data: parsed.data, attempts: attempt };
    }
    previous = parsed.data;
  }
  throw new WiredReadError(
    `no matching stable reply after ${WIRED_READ_ATTEMPTS} read attempts`,
    WIRED_READ_ATTEMPTS,
    lastReceived,
  );
}

export { defaultSleep as defaultWiredSleep };
