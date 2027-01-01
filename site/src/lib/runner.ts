/**
 * Read-only diagnostic probe runner.
 *
 * Runs the fixed read requests that the desktop app uses, decodes each reply
 * immediately, and never constructs configuration-write payloads. Both the
 * wired feature-report path and the 2.4 GHz receiver path share the model
 * lengths/offsets resolved at the start of the run (wireless resolves the
 * model from the `0x05` signature once that reply arrives).
 */

import type {
  ProbeId,
  SharedDiagnosticReport,
  SharedLightingModeTest,
  SharedProbeResult,
  TransportKind,
} from '../../shared/report';
import {
  buildSharedReport,
  emptySnapshot,
  makeProbe,
  probeCommandLabel,
  type DiagnosticsSnapshot,
  type ProbeResult,
} from './diagnostics';
import { truncateError } from './hex';
import {
  decodeBattery,
  decodeEffectColors,
  decodeKeyLayer,
  decodePerformance,
  formatSleep,
  resolveWiredProduct,
  resolveWirelessSignature,
  summarizeRgb,
  type ResolvedModel,
} from './models';
import { summarizeMacroTable } from './protocol/macroTable';
import {
  RECEIVER_READ_COMMANDS,
  assembleReceiverPayload,
  buildReceiverKeyLayerReadRequest,
  buildReceiverReadRequest,
  readReceiverPayload,
  type ReceiverIo,
  type ReceiverReadError,
  type ReceiverReadResult,
  type ReceiverTiming,
} from './protocol/receiver';
import {
  WIRED_MACRO_HEADER,
  WIRED_READS,
  WiredReadError,
  readWiredBlock,
  wiredKeyLayerHeader,
  type WiredReadIo,
} from './protocol/wired';
import {
  ReceiverTransport,
  WiredTransport,
  openHidDevice,
  type HidDeviceLike,
} from './webhid';

export interface RunProgress {
  transport: TransportKind;
  model: ResolvedModel;
  probes: SharedProbeResult[];
  snapshot: DiagnosticsSnapshot;
  activeProbe: ProbeId | null;
}

export interface RunOptions {
  onProgress?: (progress: RunProgress) => void;
  receiverTiming?: Partial<ReceiverTiming>;
}

export interface RunResult {
  transport: TransportKind;
  model: ResolvedModel;
  probes: SharedProbeResult[];
  snapshot: DiagnosticsSnapshot;
  /** In-memory copy of the validated performance block; never included in shared reports. */
  rawPerformance: Uint8Array | null;
}

function cloneSnapshot(snapshot: DiagnosticsSnapshot): DiagnosticsSnapshot {
  return {
    battery: snapshot.battery,
    performance: snapshot.performance,
    lightingColors: [...snapshot.lightingColors],
    keyLayers: [...snapshot.keyLayers],
    rgb: snapshot.rgb,
    macro: snapshot.macro,
  };
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function elapsedSince(started: number): number {
  return Math.max(0, Math.min(600_000, Math.round(Date.now() - started)));
}

function emitProgress(
  options: RunOptions,
  state: {
    transport: TransportKind;
    model: ResolvedModel;
    probes: SharedProbeResult[];
    snapshot: DiagnosticsSnapshot;
    activeProbe: ProbeId | null;
  },
): void {
  options.onProgress?.({
    transport: state.transport,
    model: state.model,
    probes: [...state.probes],
    snapshot: cloneSnapshot(state.snapshot),
    activeProbe: state.activeProbe,
  });
}

/**
 * Run wired probes over an existing IO implementation. Exported separately so
 * tests can supply an in-memory IO without timers or WebHID.
 */
export async function runWiredDiagnostics(
  io: WiredReadIo,
  model: ResolvedModel,
  options: RunOptions = {},
): Promise<RunResult> {
  const reportId = model.model.reportId;
  const snapshot = emptySnapshot();
  const probes: ProbeResult[] = [];
  let rawPerformance: Uint8Array | null = null;
  const state = { transport: 'wired' as const, model, probes, snapshot };
  let activeProbe: ProbeId | null = null;

  const begin = (id: ProbeId) => {
    activeProbe = id;
    emitProgress(options, { ...state, activeProbe });
  };
  const finish = () => {
    activeProbe = null;
    emitProgress(options, { ...state, activeProbe });
  };

  const readProbe = async (
    id: ProbeId,
    header: Uint8Array,
    expectedLen: number,
    label: string,
    apply: (data: Uint8Array) => void,
    skipReason?: string,
  ): Promise<void> => {
    begin(id);
    if (skipReason) {
      probes.push(
        makeProbe(id, probeCommandLabel('wired', id, model), 'skipped', expectedLen, {
          error: skipReason,
        }),
      );
      return;
    }
    const started = Date.now();
    let outcome;
    try {
      outcome = await readWiredBlock(io, reportId, header, expectedLen);
    } catch (error) {
      const attempts = error instanceof WiredReadError ? error.attempts : 1;
      const received = error instanceof WiredReadError ? error.receivedBytes : null;
      probes.push(
        makeProbe(id, probeCommandLabel('wired', id, model), 'fail', expectedLen, {
          receivedBytes: received,
          attempts,
          elapsedMs: elapsedSince(started),
          error: truncateError(errorMessage(error), 300),
        }),
      );
      return;
    }
    const elapsedMs = elapsedSince(started);
    let decodeError: string | null = null;
    try {
      apply(outcome.data);
    } catch (error) {
      decodeError = truncateError(errorMessage(error), 300);
    }
    probes.push(
      makeProbe(id, probeCommandLabel('wired', id, model), decodeError ? 'fail' : 'pass', expectedLen, {
        receivedBytes: outcome.data.length,
        attempts: outcome.attempts,
        elapsedMs,
        ...(decodeError ? { error: decodeError } : {}),
      }),
    );
  };

  // Model resolution happens from the wired product string before any read.
  const detectionStarted = Date.now();
  begin('signature');
  if (model.detected) {
    probes.push(
      makeProbe('signature', probeCommandLabel('wired', 'signature', model), 'pass', 0, {
        receivedBytes: 0,
        attempts: 0,
        elapsedMs: elapsedSince(detectionStarted),
      }),
    );
  } else {
    probes.push(
      makeProbe('signature', probeCommandLabel('wired', 'signature', model), 'skipped', 0, {
        receivedBytes: 0,
        attempts: 0,
        elapsedMs: elapsedSince(detectionStarted),
        error:
          'Product string did not name a registered model; unverified G75 Pro fallback is used.',
      }),
    );
  }

  const m = model.model;
  await readProbe('battery', WIRED_READS.battery.header, 2, 'battery', (data) => {
    snapshot.battery = decodeBattery(data);
  });
  await readProbe(
    'performance',
    WIRED_READS.performance.header,
    m.perfLen,
    'performance',
    (data) => {
      snapshot.performance = decodePerformance(data, m);
      rawPerformance = data.slice();
    },
  );
  await readProbe(
    'lightingColors',
    WIRED_READS.lightingColors.header,
    m.lightLen,
    'lighting colors',
    (data) => {
      snapshot.lightingColors = decodeEffectColors(data, m);
    },
  );
  for (const [id, layer] of [
    ['keyLayer0', 0],
    ['keyLayer1', 1],
    ['keyLayer2', 2],
  ] as const) {
    await readProbe(id, wiredKeyLayerHeader(layer), m.keyTableLen, `key layer ${layer}`, (data) => {
      snapshot.keyLayers[layer] = decodeKeyLayer(data, layer, m);
    });
  }
  await readProbe('rgb', WIRED_READS.rgb.header, m.rgbLen, 'per-key RGB', (data) => {
    snapshot.rgb = summarizeRgb(data, m);
  });
  await readProbe(
    'macro',
    Uint8Array.from(WIRED_MACRO_HEADER),
    512,
    'macro table (M HUB 0x82)',
    (data) => {
      snapshot.macro = summarizeMacroTable(data);
    },
  );

  finish();
  return { transport: 'wired', model, probes, snapshot, rawPerformance };
}

function receiverBytesInPackets(result: ReceiverReadResult | null): number | null {
  if (!result) return null;
  let total = 0;
  for (const payload of result.packets.values()) total += payload.length;
  return total;
}

/**
 * Run receiver probes over an existing read IO. The wireless model starts as
 * the unverified G75 Pro fallback and is updated once the `0x05` signature
 * reply has been assembled.
 */
export async function runReceiverDiagnostics(
  io: ReceiverIo,
  options: RunOptions = {},
): Promise<RunResult> {
  let model = resolveWirelessSignature(null);
  const snapshot = emptySnapshot();
  const probes: ProbeResult[] = [];
  let rawPerformance: Uint8Array | null = null;
  let activeProbe: ProbeId | null = null;

  const emit = (probe: ProbeId | null) => {
    activeProbe = probe;
    emitProgress(options, { transport: 'receiver', model, probes, snapshot, activeProbe });
  };
  const finish = () => {
    emitProgress(options, { transport: 'receiver', model, probes, snapshot, activeProbe: null });
  };

  interface ReceiverProbeOutcome {
    data: Uint8Array | null;
    fullLength: number | null;
    result: ReceiverReadResult | null;
    attempts: number;
    error: string | null;
  }

  const readReceiver = async (
    request: Uint8Array,
    expectedLen: number,
    label: string,
    command: number,
    expectedLayerOrPage?: number,
  ): Promise<ReceiverProbeOutcome> => {
    let result: ReceiverReadResult | null = null;
    let attempts = 0;
    try {
      result = await readReceiverPayload(io, request, {
        expectedLayerOrPage,
        timing: options.receiverTiming,
      });
      attempts = result.attempts;
      const assembled = assembleReceiverPayload(result, expectedLen, label, command);
      return {
        data: assembled.data,
        fullLength: assembled.full.length,
        result,
        attempts,
        error: null,
      };
    } catch (error) {
      if ((error as ReceiverReadError).attempts !== undefined) {
        attempts = (error as ReceiverReadError).attempts ?? attempts;
      }
      return {
        data: null,
        fullLength: receiverBytesInPackets(result),
        result,
        attempts,
        error: truncateError(errorMessage(error), 300),
      };
    }
  };

  const publish = (
    id: ProbeId,
    outcome: ReceiverProbeOutcome,
    expectedLen: number,
    started: number,
    decodeError: string | null,
  ): void => {
    const failure = outcome.error ?? decodeError;
    probes.push(
      makeProbe(id, probeCommandLabel('receiver', id, model), failure ? 'fail' : 'pass', expectedLen, {
        receivedBytes: outcome.fullLength,
        packetsExpected: outcome.result?.count ?? null,
        packetsReceived: outcome.result ? outcome.result.packets.size : null,
        attempts: outcome.attempts,
        elapsedMs: elapsedSince(started),
        ...(failure ? { error: failure } : {}),
      }),
    );
  };

  let anyReceiverReply = false;

  // Signature first: its 6-byte prefix selects the active model profile.
  emit('signature');
  {
    const started = Date.now();
    const outcome = await readReceiver(
      buildReceiverReadRequest(RECEIVER_READ_COMMANDS.signature),
      6,
      'model signature',
      RECEIVER_READ_COMMANDS.signature,
    );
    anyReceiverReply = anyReceiverReply || outcome.result?.sawAnyReply === true;
    let decodeError: string | null = null;
    if (outcome.data) {
      model = resolveWirelessSignature(outcome.data);
      if (!model.detected) {
        // `resolveWirelessSignature` already selected the fallback model.
        decodeError = `Signature ${model.signatureHex ?? '(short)'} is not in the 18-model registry; unverified G75 Pro fallback is used.`;
      }
    }
    publish('signature', outcome, 6, started, decodeError);
  }

  const readReceiverSection = async (
    id: ProbeId,
    request: Uint8Array,
    expectedLen: number,
    label: string,
    command: number,
    expectedLayerOrPage: number | undefined,
    apply: (data: Uint8Array) => void,
  ): Promise<void> => {
    emit(id);
    const started = Date.now();
    const outcome = await readReceiver(request, expectedLen, label, command, expectedLayerOrPage);
    anyReceiverReply = anyReceiverReply || outcome.result?.sawAnyReply === true;
    let decodeError: string | null = null;
    if (outcome.data) {
      try {
        apply(outcome.data);
      } catch (error) {
        decodeError = truncateError(errorMessage(error), 300);
      }
    }
    publish(id, outcome, expectedLen, started, decodeError);
  };

  await readReceiverSection(
    'battery',
    buildReceiverReadRequest(RECEIVER_READ_COMMANDS.battery),
    2,
    'battery',
    RECEIVER_READ_COMMANDS.battery,
    undefined,
    (data) => {
      snapshot.battery = decodeBattery(data);
    },
  );

  // If neither the signature nor the battery read elicited any reply, the
  // keyboard is asleep/off or the dongle is idle. Mark the remaining probes
  // skipped instead of spending another 1-second wake window on each one.
  if (!anyReceiverReply) {
    const skippedReason = 'Skipped: no reply from the 2.4 GHz receiver; wake the keyboard and sync again.';
    const pending: Array<{ id: ProbeId; expected: number }> = [
      { id: 'performance', expected: model.model.perfLen },
      { id: 'lightingColors', expected: model.model.lightLen },
      { id: 'keyLayer0', expected: model.model.keyTableLen },
      { id: 'keyLayer1', expected: model.model.keyTableLen },
      { id: 'keyLayer2', expected: model.model.keyTableLen },
      { id: 'rgb', expected: model.model.rgbLen },
      { id: 'macro', expected: 512 },
    ];
    for (const entry of pending) {
      emit(entry.id);
      probes.push(
        makeProbe(entry.id, probeCommandLabel('receiver', entry.id, model), 'skipped', entry.expected, {
          error: skippedReason,
        }),
      );
    }
    finish();
    return { transport: 'receiver', model, probes, snapshot, rawPerformance };
  }

  const m = model.model;
  await readReceiverSection(
    'performance',
    buildReceiverReadRequest(RECEIVER_READ_COMMANDS.performance),
    m.perfLen,
    'performance',
    RECEIVER_READ_COMMANDS.performance,
    undefined,
    (data) => {
      snapshot.performance = decodePerformance(data, m);
      rawPerformance = data.slice();
    },
  );
  await readReceiverSection(
    'lightingColors',
    buildReceiverReadRequest(RECEIVER_READ_COMMANDS.lightingColors),
    m.lightLen,
    'lighting colors',
    RECEIVER_READ_COMMANDS.lightingColors,
    undefined,
    (data) => {
      snapshot.lightingColors = decodeEffectColors(data, m);
    },
  );
  for (const [id, layer] of [
    ['keyLayer0', 0],
    ['keyLayer1', 1],
    ['keyLayer2', 2],
  ] as const) {
    await readReceiverSection(
      id,
      buildReceiverKeyLayerReadRequest(layer),
      m.keyTableLen,
      `key layer ${layer}`,
      RECEIVER_READ_COMMANDS.keyLayer,
      layer,
      (data) => {
        snapshot.keyLayers[layer] = decodeKeyLayer(data, layer, m);
      },
    );
  }
  await readReceiverSection(
    'rgb',
    buildReceiverReadRequest(RECEIVER_READ_COMMANDS.rgb),
    m.rgbLen,
    'per-key RGB',
    RECEIVER_READ_COMMANDS.rgb,
    undefined,
    (data) => {
      snapshot.rgb = summarizeRgb(data, m);
    },
  );
  await readReceiverSection(
    'macro',
    buildReceiverReadRequest(RECEIVER_READ_COMMANDS.macro),
    512,
    'macro table',
    RECEIVER_READ_COMMANDS.macro,
    0,
    (data) => {
      snapshot.macro = summarizeMacroTable(data);
    },
  );
  finish();
  return { transport: 'receiver', model, probes, snapshot, rawPerformance };
}

export async function runWiredDevice(
  device: HidDeviceLike,
  options: RunOptions = {},
): Promise<RunResult> {
  await openHidDevice(device);
  const model = resolveWiredProduct(device.productName);
  const io = new WiredTransport(device);
  try {
    return await runWiredDiagnostics(io, model, options);
  } finally {
    io.markDisconnected();
  }
}

export async function runReceiverDevice(
  device: HidDeviceLike,
  options: RunOptions = {},
): Promise<RunResult> {
  await openHidDevice(device);
  const io = new ReceiverTransport(device);
  try {
    return await runReceiverDiagnostics(io, options);
  } finally {
    io.markDisconnected();
  }
}

/** Convenience helper used by tests and the report page. */
export function reportFromRun(
  result: RunResult,
  generatedAt?: string,
  lightingModeTest?: SharedLightingModeTest,
): SharedDiagnosticReport {
  return buildSharedReport({
    transport: result.transport,
    model: result.model,
    probes: result.probes,
    snapshot: result.snapshot,
    ...(generatedAt ? { generatedAt } : {}),
    ...(lightingModeTest ? { lightingModeTest } : {}),
  });
}

// Re-exported for pages that want a consistent compact summary of sleep.
export { formatSleep };
