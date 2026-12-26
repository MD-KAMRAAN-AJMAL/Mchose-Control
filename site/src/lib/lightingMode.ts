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

let lastReceiverWriteAt: number | null = null;
let lastWiredWriteAt: number | null = null;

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
  transport: TransportKind,
  gapMs: number,
  now: () => number,
  sleep: (ms: number) => Promise<void>,
): Promise<void> {
  const previous = transport === 'receiver' ? lastReceiverWriteAt : lastWiredWriteAt;
  if (previous !== null && gapMs > 0) {
    const elapsed = now() - previous;
    if (elapsed >= 0 && elapsed < gapMs) {
      await sleep(gapMs - elapsed);
    }
  }
  const stamp = now();
  if (transport === 'receiver') lastReceiverWriteAt = stamp;
  else lastWiredWriteAt = stamp;
}

/** Test helper to clear the shared write-gap timestamps between unit tests. */
export function resetLightingWriteClock(): void {
  lastReceiverWriteAt = null;
  lastWiredWriteAt = null;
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

async function writeAndVerifyReceiverPerf(
  io: ReceiverWriteIo,
  model: ModelSpec,
  block: Uint8Array,
  options: LightingWriteOptions,
): Promise<{ matched: boolean; readback: Uint8Array | null; error?: string }> {
  const writeTiming: ReceiverWriteTiming = {
    ...RECEIVER_WRITE_TIMING,
    ...options.receiverWriteTiming,
  };
  const now = options.now ?? Date.now;
  const sleep = options.sleep ?? defaultSleep;
  await waitForWriteSlot('receiver', writeTiming.writeGapMs, now, sleep);
  try {
    await writeReceiverPerformanceBlock(io, block, {
      timing: writeTiming,
      now,
      sleep,
    });
  } catch (error) {
    return { matched: false, readback: null, error: truncateError(errorMessage(error), 300) };
  }
  await sleep(writeTiming.settleMs);
  let readback: Uint8Array;
  try {
    readback = await readReceiverPerf(io, model, options);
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

async function readWiredPerf(
  io: WiredWriteIo,
  model: ModelSpec,
): Promise<Uint8Array> {
  const header = Uint8Array.from(WIRED_PERFORMANCE_HEADER);
  const outcome = await readWiredBlock(io, model.reportId, header, model.perfLen);
  const error = validatePerformanceBlock(outcome.data, model);
  if (error) throw new Error(error);
  return outcome.data;
}

async function writeAndVerifyWiredPerf(
  io: WiredWriteIo,
  model: ModelSpec,
  block: Uint8Array,
  options: LightingWriteOptions,
): Promise<{ matched: boolean; readback: Uint8Array | null; error?: string }> {
  const gapMs = options.wiredWriteGapMs ?? WIRED_WRITE_GAP_MS;
  const settleMs = options.wiredSettleMs ?? WIRED_WRITE_SETTLE_MS;
  const now = options.now ?? Date.now;
  const sleep = options.sleep ?? defaultSleep;
  const frame = buildWiredPerformanceWriteFrame(model.reportId, block);
  await waitForWriteSlot('wired', gapMs, now, sleep);
  try {
    await io.sendPerformanceWrite(frame);
  } catch (error) {
    return { matched: false, readback: null, error: truncateError(errorMessage(error), 300) };
  }
  await sleep(settleMs);
  let readback: Uint8Array;
  try {
    readback = await readWiredPerf(io, model);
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
  readPerf: () => Promise<Uint8Array>,
  writeAndVerify: (block: Uint8Array) => Promise<{ matched: boolean; readback: Uint8Array | null; error?: string }>,
  options: LightingWriteOptions,
): Promise<LightingModeSwitchResult> {
  const now = options.now ?? Date.now;
  const started = now();
  const original = await readPerf();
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

  const writeAttempt = await writeAndVerify(updated);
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
  const restoreAttempt = await writeAndVerify(original);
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

export async function applyReceiverLightingMode(
  io: ReceiverWriteIo,
  model: ModelSpec,
  targetMode: number,
  options: LightingWriteOptions = {},
): Promise<LightingModeSwitchResult> {
  return runLightingSwitch(
    model,
    targetMode,
    () => readReceiverPerf(io, model, options),
    (block) => writeAndVerifyReceiverPerf(io, model, block, options),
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
    () => readWiredPerf(io, model),
    (block) => writeAndVerifyWiredPerf(io, model, block, options),
    options,
  );
}

export async function restoreReceiverPerformance(
  io: ReceiverWriteIo,
  model: ModelSpec,
  original: Uint8Array,
  options: LightingWriteOptions = {},
): Promise<RestorePerformanceResult> {
  const error = validatePerformanceBlock(original, model);
  if (error) throw new Error(error);
  const now = options.now ?? Date.now;
  const started = now();
  const attempt = await writeAndVerifyReceiverPerf(io, model, original, options);
  return {
    restored: attempt.matched,
    restoreVerified: attempt.matched,
    performance: attempt.matched && attempt.readback ? decodePerformance(attempt.readback, model) : null,
    elapsedMs: elapsedSince(now, started),
    ...(attempt.matched ? {} : { error: attempt.error ?? 'Previous lighting settings could not be verified.' }),
  };
}

export async function restoreWiredPerformance(
  io: WiredWriteIo,
  model: ModelSpec,
  original: Uint8Array,
  options: LightingWriteOptions = {},
): Promise<RestorePerformanceResult> {
  const error = validatePerformanceBlock(original, model);
  if (error) throw new Error(error);
  const now = options.now ?? Date.now;
  const started = now();
  const attempt = await writeAndVerifyWiredPerf(io, model, original, options);
  return {
    restored: attempt.matched,
    restoreVerified: attempt.matched,
    performance: attempt.matched && attempt.readback ? decodePerformance(attempt.readback, model) : null,
    elapsedMs: elapsedSince(now, started),
    ...(attempt.matched ? {} : { error: attempt.error ?? 'Previous lighting settings could not be verified.' }),
  };
}

export async function switchDeviceLightingMode(
  device: HidDeviceLike,
  transport: TransportKind,
  model: ModelSpec,
  targetMode: number,
  options: LightingWriteOptions = {},
): Promise<LightingModeSwitchResult> {
  await openHidDevice(device);
  if (transport === 'wired') {
    const io = new WiredTransport(device);
    try {
      return await applyWiredLightingMode(io, model, targetMode, options);
    } finally {
      io.markDisconnected();
    }
  }
  const io = new ReceiverTransport(device);
  try {
    return await applyReceiverLightingMode(io, model, targetMode, options);
  } finally {
    io.markDisconnected();
  }
}

export async function restoreDevicePerformance(
  device: HidDeviceLike,
  transport: TransportKind,
  model: ModelSpec,
  original: Uint8Array,
  options: LightingWriteOptions = {},
): Promise<RestorePerformanceResult> {
  await openHidDevice(device);
  if (transport === 'wired') {
    const io = new WiredTransport(device);
    try {
      return await restoreWiredPerformance(io, model, original, options);
    } finally {
      io.markDisconnected();
    }
  }
  const io = new ReceiverTransport(device);
  try {
    return await restoreReceiverPerformance(io, model, original, options);
  } finally {
    io.markDisconnected();
  }
}
