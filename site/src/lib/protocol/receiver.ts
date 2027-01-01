/**
 * Protocol helpers for the 2.4 GHz receiver (report ID 0x13).
 *
 * Read requests remain locked behind `validateReceiverReadRequest`. The only
 * write helper in the browser project is the guarded performance-block write
 * (`0x04`) used exclusively to switch lighting mode or restore the original
 * captured performance block.
 */

import { byteHex, bytesEqual, hex2, toSpacedHex } from '../hex';

export const RECEIVER_REPORT_ID = 0x13;
/** Bytes in one receiver frame excluding the report ID. */
export const RECEIVER_REPORT_LEN = 19;
export const RECEIVER_CHUNK_LEN = 14;
export const RECEIVER_MACRO_TABLE_LEN = 512;

export const RECEIVER_PERFORMANCE_WRITE_COMMAND = 0x04;
export const RECEIVER_PERFORMANCE_LEN = 128;
export const RECEIVER_PERFORMANCE_PACKETS = Math.ceil(RECEIVER_PERFORMANCE_LEN / RECEIVER_CHUNK_LEN);
export const RECEIVER_PERFORMANCE_FINAL_LEN = RECEIVER_PERFORMANCE_LEN % RECEIVER_CHUNK_LEN || RECEIVER_CHUNK_LEN;

export const RECEIVER_READ_COMMANDS = {
  signature: 0x05,
  keyLayer: 0x41,
  rgb: 0x42,
  macro: 0x43,
  performance: 0x44,
  lightingColors: 0x49,
  battery: 0x4a,
} as const;

export type ReceiverReadCommand =
  (typeof RECEIVER_READ_COMMANDS)[keyof typeof RECEIVER_READ_COMMANDS];

const ALLOWED_READ_COMMANDS: readonly number[] = Object.values(RECEIVER_READ_COMMANDS);

export interface ReceiverTiming {
  responseTimeoutMs: number;
  retryAttempts: number;
  retryGapMs: number;
  retryWindowMs: number;
  retryIdleMs: number;
  retryTotalMs: number;
}

export interface ReceiverWriteTiming {
  writeGapMs: number;
  settleMs: number;
  ackAttempts: number;
  ackWindowMs: number;
  ackGapMs: number;
}

/** Mirrors `src/services/receiver.rs` dongle write/ACK timing constants. */
export const RECEIVER_WRITE_TIMING: ReceiverWriteTiming = {
  writeGapMs: 1200,
  settleMs: 250,
  ackAttempts: 6,
  ackWindowMs: 600,
  ackGapMs: 60,
};

/** Mirrors `src/services/receiver.rs` dongle timing constants. */
export const RECEIVER_TIMING: ReceiverTiming = {
  responseTimeoutMs: 1000,
  retryAttempts: 40,
  retryGapMs: 150,
  retryWindowMs: 1000,
  retryIdleMs: 180,
  retryTotalMs: 20000,
};

export function receiverChecksum(bytes: ArrayLike<number>): number {
  let sum = 0;
  for (let i = 0; i < bytes.length; i += 1) sum = (sum + bytes[i]!) & 0xff;
  return sum;
}

/**
 * Build a fixed 20-byte receiver read request:
 * `[0x13, command, 0x01, 0..0, checksum]`.
 * The checksum includes the leading report ID, matching the desktop app.
 */
export function buildReceiverReadRequest(command: ReceiverReadCommand): Uint8Array {
  if (!ALLOWED_READ_COMMANDS.includes(command)) {
    throw new Error(`Unsupported receiver read command 0x${byteHex(command)}.`);
  }
  const frame = new Uint8Array(RECEIVER_REPORT_LEN + 1);
  frame[0] = RECEIVER_REPORT_ID;
  frame[1] = command;
  frame[2] = 0x01;
  frame[RECEIVER_REPORT_LEN] = receiverChecksum(frame.subarray(0, RECEIVER_REPORT_LEN));
  return frame;
}

/**
 * Read one key layer (0, 1 or 2). Layer 3+ probe indices from the desktop CLI
 * diagnostics are intentionally not exposed by the browser tool.
 */
export function buildReceiverKeyLayerReadRequest(layer: number): Uint8Array {
  if (!Number.isInteger(layer) || layer < 0 || layer > 2) {
    throw new Error('Receiver key layer must be 0, 1, or 2.');
  }
  const frame = buildReceiverReadRequest(RECEIVER_READ_COMMANDS.keyLayer);
  frame[4] = (layer << 4) & 0xff;
  frame[RECEIVER_REPORT_LEN] = receiverChecksum(frame.subarray(0, RECEIVER_REPORT_LEN));
  return frame;
}

/** Allowed byte-4 values (layer selector) per receiver read command. */
function isAllowedRequestLayerByte(command: number, byte4: number): boolean {
  if (command === RECEIVER_READ_COMMANDS.keyLayer) {
    return byte4 === 0x00 || byte4 === 0x10 || byte4 === 0x20;
  }
  return byte4 === 0x00;
}

/**
 * Read-only transport guard: accepts only the fixed 20-byte receiver read
 * requests built above (valid command, selector, zero padding, checksum).
 * Any configuration-write or arbitrary frame is rejected before sending.
 */
export function validateReceiverReadRequest(frame: Uint8Array): string | null {
  if (frame.length !== RECEIVER_REPORT_LEN + 1) {
    return `Receiver request must be ${RECEIVER_REPORT_LEN + 1} bytes (got ${frame.length}).`;
  }
  if (frame[0] !== RECEIVER_REPORT_ID) {
    return `Receiver request report ID must be 0x${hex2(RECEIVER_REPORT_ID)}.`;
  }
  const command = frame[1]!;
  if (!ALLOWED_READ_COMMANDS.includes(command)) {
    return `Refusing receiver command 0x${hex2(command)}: only fixed read commands are allowed.`;
  }
  if (frame[2] !== 0x01 || frame[3] !== 0x00) {
    return 'Refusing receiver request with an invalid read selector.';
  }
  if (!isAllowedRequestLayerByte(command, frame[4]!)) {
    return 'Refusing receiver key-layer request with an unsupported layer selector.';
  }
  for (let index = 5; index < RECEIVER_REPORT_LEN; index += 1) {
    if (frame[index] !== 0) return 'Refusing receiver request with non-zero payload bytes.';
  }
  const expected = receiverChecksum(frame.subarray(0, RECEIVER_REPORT_LEN));
  if (frame[RECEIVER_REPORT_LEN] !== expected) {
    return 'Refusing receiver request with an invalid checksum.';
  }
  return null;
}

/**
 * Validate a single 20-byte receiver performance-write frame (`command 0x04`).
 * Mirrors the exact framing produced by `write_packets(0x04, 0, &perf)` in
 * `src/protocol/receiver.rs`: 10 packets of 14 bytes ending in a 2-byte `5a a5`
 * trailer, zero-padded, with the leading `0x13` included in the checksum.
 */
export function validateReceiverPerformanceWritePacket(frame: Uint8Array): string | null {
  if (frame.length !== RECEIVER_REPORT_LEN + 1) {
    return `Receiver write packet must be ${RECEIVER_REPORT_LEN + 1} bytes (got ${frame.length}).`;
  }
  if (frame[0] !== RECEIVER_REPORT_ID) {
    return `Receiver write packet report ID must be 0x${hex2(RECEIVER_REPORT_ID)}.`;
  }
  if (frame[1] !== RECEIVER_PERFORMANCE_WRITE_COMMAND) {
    return `Refusing receiver write command 0x${hex2(frame[1]!)}: only lighting-mode performance writes (0x04) are allowed.`;
  }
  if (frame[2] !== RECEIVER_PERFORMANCE_PACKETS) {
    return `Refusing receiver performance write with unexpected packet count ${frame[2]}.`;
  }
  const sequence = frame[3]!;
  if (sequence >= RECEIVER_PERFORMANCE_PACKETS) {
    return `Refusing receiver performance write with invalid packet sequence ${sequence}.`;
  }
  const expectedLen =
    sequence + 1 === RECEIVER_PERFORMANCE_PACKETS
      ? RECEIVER_PERFORMANCE_FINAL_LEN
      : RECEIVER_CHUNK_LEN;
  if (frame[4] !== expectedLen) {
    return `Refusing receiver performance write packet ${sequence} with unexpected length byte ${frame[4]}.`;
  }
  if (
    sequence + 1 === RECEIVER_PERFORMANCE_PACKETS &&
    (frame[5] !== 0x5a || frame[6] !== 0xa5)
  ) {
    return 'Refusing receiver performance write without the 5a a5 signature trailer.';
  }
  for (let index = 5 + expectedLen; index < RECEIVER_REPORT_LEN; index += 1) {
    if (frame[index] !== 0) {
      return 'Refusing receiver performance write packet with non-zero trailing padding.';
    }
  }
  const expected = receiverChecksum(frame.subarray(0, RECEIVER_REPORT_LEN));
  if (frame[RECEIVER_REPORT_LEN] !== expected) {
    return 'Refusing receiver performance write packet with an invalid checksum.';
  }
  return null;
}

/**
 * Build the 10 ACK'd 20-byte frames for writing a 128-byte performance block
 * (`command 0x04`, layer 0).
 */
export function buildReceiverPerformanceWritePackets(payload: Uint8Array): Uint8Array[] {
  if (payload.length !== RECEIVER_PERFORMANCE_LEN) {
    throw new Error(
      `Refusing to write unexpected performance block size ${payload.length} (expected ${RECEIVER_PERFORMANCE_LEN}).`,
    );
  }
  if (
    payload[RECEIVER_PERFORMANCE_LEN - 2] !== 0x5a ||
    payload[RECEIVER_PERFORMANCE_LEN - 1] !== 0xa5
  ) {
    throw new Error('Refusing to write performance block without the 5a a5 signature trailer.');
  }
  const packets: Uint8Array[] = [];
  for (let sequence = 0; sequence < RECEIVER_PERFORMANCE_PACKETS; sequence += 1) {
    const start = sequence * RECEIVER_CHUNK_LEN;
    const chunk = payload.subarray(start, Math.min(start + RECEIVER_CHUNK_LEN, payload.length));
    const frame = new Uint8Array(RECEIVER_REPORT_LEN + 1);
    frame[0] = RECEIVER_REPORT_ID;
    frame[1] = RECEIVER_PERFORMANCE_WRITE_COMMAND;
    frame[2] = RECEIVER_PERFORMANCE_PACKETS;
    frame[3] = sequence;
    frame[4] = chunk.length;
    frame.set(chunk, 5);
    frame[RECEIVER_REPORT_LEN] = receiverChecksum(frame.subarray(0, RECEIVER_REPORT_LEN));
    const error = validateReceiverPerformanceWritePacket(frame);
    if (error) throw new Error(error);
    packets.push(frame);
  }
  return packets;
}

export interface ReceiverWriteIo extends ReceiverIo {
  /** Send one guarded 20-byte performance-write frame (`command 0x04`). */
  sendPerformanceWritePacket(frame: Uint8Array): Promise<void>;
}

/**
 * Send a 128-byte performance block over the 2.4 GHz receiver with per-packet
 * ACK verification, matching `write_receiver_packets` in `src/services/receiver.rs`.
 */
export async function writeReceiverPerformanceBlock(
  io: ReceiverWriteIo,
  payload: Uint8Array,
  options: {
    timing?: Partial<ReceiverWriteTiming>;
    now?: () => number;
    sleep?: (ms: number) => Promise<void>;
  } = {},
): Promise<void> {
  const packets = buildReceiverPerformanceWritePackets(payload);
  const timing: ReceiverWriteTiming = { ...RECEIVER_WRITE_TIMING, ...options.timing };
  const now = options.now ?? Date.now;
  const sleep = options.sleep ?? defaultSleep;
  const totalPackets = packets.length;

  for (let sequence = 0; sequence < totalPackets; sequence += 1) {
    const packet = packets[sequence]!;
    let acknowledged = false;
    let lastError: string | null = null;

    for (let attempt = 0; attempt < timing.ackAttempts; attempt += 1) {
      io.resetInput?.();
      try {
        await io.sendPerformanceWritePacket(packet);
      } catch (error) {
        lastError = `send failed: ${error instanceof Error ? error.message : String(error)}`;
        if (attempt + 1 < timing.ackAttempts) await sleep(timing.ackGapMs);
        continue;
      }

      const deadline = now() + timing.ackWindowMs;
      while (now() < deadline) {
        const remaining = deadline - now();
        const event = await io.nextFrame(Math.max(1, Math.min(250, remaining)));
        if (event === null) continue;
        let ack: ReceiverPacket;
        try {
          ack = parseReceiverPacket(rawFrameFromEvent(event), RECEIVER_PERFORMANCE_WRITE_COMMAND);
        } catch {
          continue;
        }
        if (ack.sequence === sequence && ack.count === totalPackets) {
          acknowledged = true;
          break;
        }
      }

      if (acknowledged) break;
      if (attempt + 1 < timing.ackAttempts) {
        await sleep(timing.ackGapMs);
      }
    }

    if (!acknowledged) {
      throw new Error(
        lastError
          ? `No ACK for receiver 0x04 packet ${sequence} after ${timing.ackAttempts} attempts (${lastError}).`
          : `No ACK for receiver 0x04 packet ${sequence} after ${timing.ackAttempts} attempts.`,
      );
    }
  }
}

export interface ReceiverPacket {
  command: number;
  count: number;
  sequence: number;
  layerOrPage: number;
  payload: Uint8Array;
  /** 19-byte frame excluding the report ID. */
  raw: Uint8Array;
}

/**
 * Parse a receiver reply frame. Accepts either the full 20-byte frame with the
 * leading report ID `0x13` or the bare 19-byte frame as delivered by some HID
 * collections. The checksum always includes the implicit report ID `0x13`.
 */
export function parseReceiverPacket(raw: Uint8Array, expectedCommand?: number): ReceiverPacket {
  const hasReportId = raw.length > RECEIVER_REPORT_LEN && raw[0] === RECEIVER_REPORT_ID;
  const data = hasReportId ? raw.subarray(1) : raw;
  if (data.length < RECEIVER_REPORT_LEN) {
    throw new Error(
      `Receiver reply is short: got ${data.length} bytes after report ID; expected ${RECEIVER_REPORT_LEN}.`,
    );
  }

  const command = data[0]!;
  const count = data[1]!;
  const sequence = data[2]!;
  const layerOrPage = data[3]! >> 4;
  const length = data[3]! & 0x0f;
  if (
    (count === 0 && (sequence !== 0 || length !== 0)) ||
    (count > 0 && sequence >= count) ||
    length > RECEIVER_CHUNK_LEN
  ) {
    throw new Error(
      `Receiver packet header is invalid (count=${count}, sequence=${sequence}, payload=${length}).`,
    );
  }

  const expectedChecksum = (RECEIVER_REPORT_ID + receiverChecksum(data.subarray(0, RECEIVER_REPORT_LEN - 1))) & 0xff;
  if (data[RECEIVER_REPORT_LEN - 1] !== expectedChecksum) {
    throw new Error(
      `Receiver reply checksum mismatch: expected 0x${hex2(expectedChecksum)}, got 0x${hex2(
        data[RECEIVER_REPORT_LEN - 1]!,
      )}.`,
    );
  }

  if (expectedCommand !== undefined && command !== expectedCommand) {
    throw new Error(
      `Receiver reply command mismatch: expected 0x${hex2(expectedCommand)}, got 0x${hex2(command)}.`,
    );
  }

  return {
    command,
    count,
    sequence,
    layerOrPage,
    payload: data.slice(4, 4 + length),
    raw: data.slice(0, RECEIVER_REPORT_LEN),
  };
}

export interface ReceiverInputFrame {
  reportId: number;
  data: Uint8Array;
}

/** Minimized transport interface used by the read assembler. */
export interface ReceiverIo {
  /** Send one fixed read-request frame (20 bytes including report ID). */
  sendRequest(frame: Uint8Array): Promise<void>;
  /** Wait up to timeoutMs for the next input report, or null on timeout. */
  nextFrame(timeoutMs: number): Promise<ReceiverInputFrame | null>;
  /** Drop any buffered input reports before starting a new top-level read. */
  resetInput?(): void;
}

export interface ReceiverReadOptions {
  acceptedReplies?: readonly number[];
  expectedLayerOrPage?: number;
  timing?: Partial<ReceiverTiming>;
  now?: () => number;
  sleep?: (ms: number) => Promise<void>;
}

export interface ReceiverReadResult {
  count: number | null;
  packets: Map<number, Uint8Array>;
  frames: ReceiverPacket[];
  rawPackets: Uint8Array[];
  observedRaw: Uint8Array[];
  attempts: number;
  sawAnyReply: boolean;
}

export interface AssembledPayload {
  /** All bytes concatenated from the reply packets. */
  full: Uint8Array;
  /** Leading `expectedLen` bytes (throws when the reply is shorter). */
  data: Uint8Array;
}

function defaultSleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function rawFrameFromEvent(event: ReceiverInputFrame): Uint8Array {
  if (event.reportId === RECEIVER_REPORT_ID) {
    const raw = new Uint8Array(event.data.length + 1);
    raw[0] = RECEIVER_REPORT_ID;
    raw.set(event.data, 1);
    return raw;
  }
  return event.data;
}

/**
 * Read one receiver command, mirroring the dongle assembly/retry loop in
 * `services/receiver.rs`: first attempt waits up to 1 s, retries wait 1 s with
 * a 150 ms gap, stop early after 180 ms of idle time once data has arrived,
 * and cap retries at 40 attempts / 20 s. All packets must be present; repeated
 * packets with conflicting payloads or a changing packet count fail the read.
 */
export interface ReceiverReadError extends Error {
  attempts?: number;
}

function readFailure(message: string, attempts: number): ReceiverReadError {
  const error = new Error(message) as ReceiverReadError;
  error.attempts = attempts;
  return error;
}

export async function readReceiverPayload(
  io: ReceiverIo,
  request: Uint8Array,
  options: ReceiverReadOptions = {},
): Promise<ReceiverReadResult> {
  const command = request[1]!;
  const accepted = options.acceptedReplies ?? [command];
  const expectedLayer = options.expectedLayerOrPage;
  const timing: ReceiverTiming = { ...RECEIVER_TIMING, ...options.timing };
  const now = options.now ?? Date.now;
  const sleep = options.sleep ?? defaultSleep;

  if (request.length !== RECEIVER_REPORT_LEN + 1 || request[0] !== RECEIVER_REPORT_ID) {
    throw new Error('Invalid receiver read request.');
  }

  io.resetInput?.();
  const started = now();
  let count: number | null = null;
  const packets = new Map<number, Uint8Array>();
  const frames: ReceiverPacket[] = [];
  const rawPackets: Uint8Array[] = [];
  const observedRaw: Uint8Array[] = [];
  let attempts = 0;
  let sawAny = false;

  while (attempts < timing.retryAttempts && now() - started < timing.retryTotalMs) {
    attempts += 1;
    try {
      await io.sendRequest(request);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      throw readFailure(`Receiver read command 0x${hex2(command)} send failed: ${message}`, attempts);
    }

    const attemptTimeout = attempts === 1 ? timing.responseTimeoutMs : timing.retryWindowMs;
    const attemptStart = now();
    let lastDataAt: number | null = null;
    let sawThisAttempt = false;
    let complete = false;

    while (now() - attemptStart < attemptTimeout) {
      const remaining = attemptTimeout - (now() - attemptStart);
      const waitMs = Math.max(1, Math.min(lastDataAt !== null ? 40 : 120, remaining));
      const event = await io.nextFrame(waitMs);
      if (event === null) {
        if (lastDataAt !== null && now() - lastDataAt >= timing.retryIdleMs) break;
        continue;
      }

      sawThisAttempt = true;
      sawAny = true;
      lastDataAt = now();
      const raw = rawFrameFromEvent(event);
      if (observedRaw.length < 8) observedRaw.push(raw);

      let parsed: ReceiverPacket;
      try {
        parsed = parseReceiverPacket(raw);
      } catch {
        continue;
      }
      if (!accepted.includes(parsed.command)) continue;
      if (expectedLayer !== undefined && parsed.layerOrPage !== expectedLayer) continue;

      if (count !== null && count !== parsed.count) {
        throw readFailure(
          `Receiver command 0x${hex2(command)} changed packet count during one read.`,
          attempts,
        );
      }
      count = parsed.count;

      if (parsed.count === 0) {
        rawPackets.push(parsed.raw);
        frames.push(parsed);
        complete = true;
        break;
      }

      const previous = packets.get(parsed.sequence);
      if (previous) {
        if (!bytesEqual(previous, parsed.payload)) {
          throw readFailure(
            `Receiver command 0x${hex2(command)} packet ${parsed.sequence} changed during the same read: ` +
              `first ${toSpacedHex(previous)}, then ${toSpacedHex(parsed.payload)}.`,
            attempts,
          );
        }
      } else {
        packets.set(parsed.sequence, parsed.payload);
        rawPackets.push(parsed.raw);
        frames.push(parsed);
      }
      if (packets.size === (count ?? 0)) {
        complete = true;
        break;
      }
    }

    if (complete || (count !== null && packets.size === count)) break;
    if (!sawThisAttempt && !sawAny) break;
    if (attempts < timing.retryAttempts && now() - started < timing.retryTotalMs) {
      await sleep(timing.retryGapMs);
    }
  }

  return { count, packets, frames, rawPackets, observedRaw, attempts, sawAnyReply: sawAny };
}

export function assembleReceiverPayload(
  result: ReceiverReadResult,
  expectedLen: number,
  label: string,
  command: number,
): AssembledPayload {
  const total = result.count;
  if (total === null) {
    throw new Error(`No response to receiver ${label} read (0x${hex2(command)}).`);
  }
  if (total === 0 || result.packets.size !== total) {
    throw new Error(
      `Incomplete ${label} response: received ${result.packets.size} of ${total} packets.`,
    );
  }
  let full = new Uint8Array(total * RECEIVER_CHUNK_LEN);
  let cursor = 0;
  for (let sequence = 0; sequence < total; sequence += 1) {
    const payload = result.packets.get(sequence);
    if (!payload) throw new Error(`Incomplete ${label} response: missing packet ${sequence}.`);
    full.set(payload, cursor);
    cursor += payload.length;
  }
  full = full.subarray(0, cursor);
  if (full.length < expectedLen) {
    throw new Error(
      `Receiver ${label} read returned ${full.length} bytes; expected at least ${expectedLen}.`,
    );
  }
  return { full, data: full.slice(0, expectedLen) };
}
