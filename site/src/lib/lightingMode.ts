/**
 * Guarded, reversible lighting-mode write and restore helpers.
 *
 * This is the only configuration write exposed by the browser tool:
 *  - Re-reads the full 128-byte performance block from the keyboard.
 *  - Changes only `lightType` and `lightMode` at the active model's offsets.
 *  - Writes through the guarded performance-block transport (`command 0x04`).
 *  - Waits for the firmware settle delay, reads the full block back, and
 *    verifies an exact byte-for-byte match.
 *  - On any write or readback failure, restores the captured original block
 *    and verifies the restore byte-for-byte.
 */

import type { TransportKind } from '../../shared/report';
import { bytesEqual, truncateError } from './hex';
import {
  applyLightingModeToBlock,
  decodePerformance,
  validateLightingModeMutation,
  validatePerformanceBlock,
  type ModelSpec,
  type PerformanceInfo,
} from './models';
import {
  RECEIVER_READ_COMMANDS,
  RECEIVER_WRITE_TIMING,
  assembleReceiverPayload,
  buildReceiverReadRequest,
  readReceiverPayload,
  writeReceiverPerformanceBlock,
  type ReceiverTiming,
  type ReceiverWriteIo,
  type ReceiverWriteTiming,
} from './protocol/receiver';
import {
  WIRED_PERFORMANCE_HEADER,
  WIRED_WRITE_GAP_MS,
  WIRED_WRITE_SETTLE_MS,
  buildWiredPerformanceWriteFrame,
  readWiredBlock,
  type WiredWriteIo,
} from './protocol/wired';
import {
  ReceiverTransport,
  WiredTransport,
  openHidDevice,
  type HidDeviceLike,
} from './webhid';

export interface LightingWriteOptions {
  receiverTiming?: Partial<ReceiverTiming>;
  receiverWriteTiming?: Partial<ReceiverWriteTiming>;
  wiredWriteGapMs?: number;
  wiredSettleMs?: number;
  now?: () => number;
  sleep?: (ms: number) => Promise<void>;
}

export interface LightingModeSwitchResult {
  status: 'applied' | 'unchanged' | 'failed';
  fromMode: number;
  fromLightType: number;
  toMode: number;
  toLightType: number;
  originalPerf: Uint8Array;
  updatedPerf: Uint8Array | null;
  readbackMatched: boolean;
  restored: boolean;
  restoreVerified: boolean;
  elapsedMs: number;
  performance: PerformanceInfo | null;
  error?: string;
}

export interface RestorePerformanceResult {
  restored: boolean;
  restoreVerified: boolean;
  performance: PerformanceInfo | null;
  elapsedMs: number;
  error?: string;
}

interface WriteClock {
  lastWriteAt: number | null;
}

// Write-gap timestamps are deliberately kept separate per transport: a wired
// write must never delay or advance the receiver write clock (and vice versa).
const receiverWriteClock: WriteClock = { lastWriteAt: null };
const wiredWriteClock: WriteClock = { lastWriteAt: null };

function defaultSleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function elapsedSince(now: () => number, started: number): number {
  return Math.max(0, Math.min(600_000, Math.round(now() - started)));
}

async function waitForWriteSlot(
  clock: WriteClock,
  gapMs: number,
  now: () => number,
  sleep: (ms: number) => Promise<void>,
): Promise<void> {
  const previous = clock.lastWriteAt;
  if (previous !== null && gapMs > 0) {
    const elapsed = now() - previous;
    if (elapsed >= 0 && elapsed < gapMs) {
      await sleep(gapMs - elapsed);
    }
  }
  clock.lastWriteAt = now();
}

/** Test helper to clear both transports' write-gap timestamps between unit tests. */
export function resetLightingWriteClock(): void {
  receiverWriteClock.lastWriteAt = null;
  wiredWriteClock.lastWriteAt = null;
}

interface PerformanceTransport {
  readonly clock: WriteClock;
  readonly writeGapMs: number;
  readonly settleMs: number;
  read(now: () => number, sleep: (ms: number) => Promise<void>): Promise<Uint8Array>;
  write(
    block: Uint8Array,
    now: () => number,
    sleep: (ms: number) => Promise<void>,
  ): Promise<void>;
}

interface WriteAttempt {
  matched: boolean;
  readback: Uint8Array | null;
  error?: string;
}

async function readReceiverPerf(
  io: ReceiverWriteIo,
  model: ModelSpec,
  options: LightingWriteOptions,
): Promise<Uint8Array> {
  const request = buildReceiverReadRequest(RECEIVER_READ_COMMANDS.performance);
  const result = await readReceiverPayload(io, request, {
    timing: options.receiverTiming,
    now: options.now,
    sleep: options.sleep,
  });
  const assembled = assembleReceiverPayload(
    result,
    model.perfLen,
    'performance',
    RECEIVER_READ_COMMANDS.performance,
  );
  const error = validatePerformanceBlock(assembled.data, model);
  if (error) throw new Error(error);
  return assembled.data;
}

function receiverPerformanceTransport(
  io: ReceiverWriteIo,
  model: ModelSpec,
  options: LightingWriteOptions,
): PerformanceTransport {
  const writeTiming: ReceiverWriteTiming = {
    ...RECEIVER_WRITE_TIMING,
    ...options.receiverWriteTiming,
  };
  return {
    clock: receiverWriteClock,
    writeGapMs: writeTiming.writeGapMs,
    settleMs: writeTiming.settleMs,
    read: () => readReceiverPerf(io, model, options),
    write: (block, now, sleep) =>
      writeReceiverPerformanceBlock(io, block, { timing: writeTiming, now, sleep }),
  };
}

async function readWiredPerf(io: WiredWriteIo, model: ModelSpec): Promise<Uint8Array> {
  const header = Uint8Array.from(WIRED_PERFORMANCE_HEADER);
  const outcome = await readWiredBlock(io, model.reportId, header, model.perfLen);
  const error = validatePerformanceBlock(outcome.data, model);
  if (error) throw new Error(error);
  return outcome.data;
}

function wiredPerformanceTransport(
  io: WiredWriteIo,
  model: ModelSpec,
  options: LightingWriteOptions,
): PerformanceTransport {
  return {
    clock: wiredWriteClock,
    writeGapMs: options.wiredWriteGapMs ?? WIRED_WRITE_GAP_MS,
    settleMs: options.wiredSettleMs ?? WIRED_WRITE_SETTLE_MS,
    read: () => readWiredPerf(io, model),
    write: (block) =>
      io.sendPerformanceWrite(buildWiredPerformanceWriteFrame(model.reportId, block)),
  };
}

async function writeAndVerifyPerf(
  transport: PerformanceTransport,
  block: Uint8Array,
  options: LightingWriteOptions,
): Promise<WriteAttempt> {
  const now = options.now ?? Date.now;
  const sleep = options.sleep ?? defaultSleep;
  await waitForWriteSlot(transport.clock, transport.writeGapMs, now, sleep);
  try {
    await transport.write(block, now, sleep);
  } catch (error) {
    return { matched: false, readback: null, error: truncateError(errorMessage(error), 300) };
  }
  await sleep(transport.settleMs);
  let readback: Uint8Array;
  try {
    readback = await transport.read(now, sleep);
  } catch (error) {
    return { matched: false, readback: null, error: truncateError(errorMessage(error), 300) };
  }
  if (!bytesEqual(readback, block)) {
    return {
      matched: false,
      readback,
      error: 'The keyboard readback did not match the lighting setting we sent.',
    };
  }
  return { matched: true, readback };
}

async function runLightingSwitch(
  model: ModelSpec,
  targetMode: number,
  transport: PerformanceTransport,
  options: LightingWriteOptions,
): Promise<LightingModeSwitchResult> {
  const now = options.now ?? Date.now;
  const started = now();
  const original = await transport.read(now, options.sleep ?? defaultSleep);
  const fromMode = original[model.perfLightMode] ?? 0;
  const fromLightType = original[model.perfLightType] ?? 0;
  const updated = applyLightingModeToBlock(original, model, targetMode);
  const toMode = updated[model.perfLightMode] ?? targetMode;
  const toLightType = updated[model.perfLightType] ?? 0;

  const mutationError = validateLightingModeMutation(original, updated, model, targetMode);
  if (mutationError) throw new Error(mutationError);

  if (bytesEqual(updated, original)) {
    return {
      status: 'unchanged',
      fromMode,
      fromLightType,
      toMode,
      toLightType,
      originalPerf: original,
      updatedPerf: updated,
      readbackMatched: true,
      restored: false,
      restoreVerified: false,
      elapsedMs: elapsedSince(now, started),
      performance: decodePerformance(original, model),
    };
  }

  const writeAttempt = await writeAndVerifyPerf(transport, updated, options);
  if (writeAttempt.matched && writeAttempt.readback) {
    return {
      status: 'applied',
      fromMode,
      fromLightType,
      toMode,
      toLightType,
      originalPerf: original,
      updatedPerf: writeAttempt.readback,
      readbackMatched: true,
      restored: false,
      restoreVerified: false,
      elapsedMs: elapsedSince(now, started),
      performance: decodePerformance(writeAttempt.readback, model),
    };
  }

  // Write or readback failed: restore the captured original block and verify.
  const restoreAttempt = await writeAndVerifyPerf(transport, original, options);
  const baseError = writeAttempt.error ?? 'Could not confirm the lighting change.';
  const error = restoreAttempt.matched
    ? `${baseError} Previous lighting settings were restored and verified.`
    : `${baseError} Restore could not be confirmed${restoreAttempt.error ? `: ${restoreAttempt.error}` : '.'}`;
  let decoded: PerformanceInfo | null = null;
  if (restoreAttempt.matched && restoreAttempt.readback) {
    decoded = decodePerformance(restoreAttempt.readback, model);
  }
  return {
    status: 'failed',
    fromMode,
    fromLightType,
    toMode,
    toLightType,
    originalPerf: original,
    updatedPerf: null,
    readbackMatched: false,
    restored: restoreAttempt.matched,
    restoreVerified: restoreAttempt.matched,
    elapsedMs: elapsedSince(now, started),
    performance: decoded,
    error: truncateError(error, 300),
  };
}

async function runRestorePerformance(
  model: ModelSpec,
  original: Uint8Array,
  transport: PerformanceTransport,
  options: LightingWriteOptions,
): Promise<RestorePerformanceResult> {
  const error = validatePerformanceBlock(original, model);
  if (error) throw new Error(error);
  const now = options.now ?? Date.now;
  const started = now();
  const attempt = await writeAndVerifyPerf(transport, original, options);
  return {
    restored: attempt.matched,
    restoreVerified: attempt.matched,
    performance: attempt.matched && attempt.readback ? decodePerformance(attempt.readback, model) : null,
    elapsedMs: elapsedSince(now, started),
    ...(attempt.matched ? {} : { error: attempt.error ?? 'Previous lighting settings could not be verified.' }),
  };
}

export async function applyReceiverLightingMode(
  io: ReceiverWriteIo,
  model: ModelSpec,
  targetMode: number,
  options: LightingWriteOptions = {},
): Promise<LightingModeSwitchResult> {
  return runLightingSwitch(
    model,
    targetMode,
    receiverPerformanceTransport(io, model, options),
    options,
  );
}

export async function applyWiredLightingMode(
  io: WiredWriteIo,
  model: ModelSpec,
  targetMode: number,
  options: LightingWriteOptions = {},
): Promise<LightingModeSwitchResult> {
  return runLightingSwitch(
    model,
    targetMode,
    wiredPerformanceTransport(io, model, options),
    options,
  );
}

export async function restoreReceiverPerformance(
  io: ReceiverWriteIo,
  model: ModelSpec,
  original: Uint8Array,
  options: LightingWriteOptions = {},
): Promise<RestorePerformanceResult> {
  return runRestorePerformance(
    model,
    original,
    receiverPerformanceTransport(io, model, options),
    options,
  );
}

export async function restoreWiredPerformance(
  io: WiredWriteIo,
  model: ModelSpec,
  original: Uint8Array,
  options: LightingWriteOptions = {},
): Promise<RestorePerformanceResult> {
  return runRestorePerformance(
    model,
    original,
    wiredPerformanceTransport(io, model, options),
    options,
  );
}

async function withOpenedTransport<T, I extends WiredTransport | ReceiverTransport>(
  device: HidDeviceLike,
  create: (device: HidDeviceLike) => I,
  run: (io: I) => Promise<T>,
): Promise<T> {
  await openHidDevice(device);
  const io = create(device);
  try {
    return await run(io);
  } finally {
    io.markDisconnected();
  }
}

export async function switchDeviceLightingMode(
  device: HidDeviceLike,
  transport: TransportKind,
  model: ModelSpec,
  targetMode: number,
  options: LightingWriteOptions = {},
): Promise<LightingModeSwitchResult> {
  return transport === 'wired'
    ? withOpenedTransport(
        device,
        (target) => new WiredTransport(target),
        (io) => applyWiredLightingMode(io, model, targetMode, options),
      )
    : withOpenedTransport(
        device,
        (target) => new ReceiverTransport(target),
        (io) => applyReceiverLightingMode(io, model, targetMode, options),
      );
}

export async function restoreDevicePerformance(
  device: HidDeviceLike,
  transport: TransportKind,
  model: ModelSpec,
  original: Uint8Array,
  options: LightingWriteOptions = {},
): Promise<RestorePerformanceResult> {
  return transport === 'wired'
    ? withOpenedTransport(
        device,
        (target) => new WiredTransport(target),
        (io) => restoreWiredPerformance(io, model, original, options),
      )
    : withOpenedTransport(
        device,
        (target) => new ReceiverTransport(target),
        (io) => restoreReceiverPerformance(io, model, original, options),
      );
}
