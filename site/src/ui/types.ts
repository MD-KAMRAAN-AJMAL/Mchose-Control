import type {
  LightingModeAnswer,
  ProbeId,
  SharedDiagnosticReport,
  SharedLightingModeTest,
  SharedProbeResult,
  TransportKind,
} from '../../shared/report';
import type { DiagnosticsSnapshot } from '../lib/diagnostics';
import type { ResolvedModel } from '../lib/models';
import type { HidDeviceLike } from '../lib/webhid';
import type { ModalId, SharingChoice } from './modals';

export type PageId =
  | 'overview'
  | 'keys'
  | 'lighting'
  | 'macros'
  | 'performance'
  | 'profiles'
  | 'report';

export type ConnectionState = 'idle' | 'connecting' | 'connected' | 'syncing';
export type ControlStatus = 'idle' | 'busy' | 'ok' | 'warning' | 'error';
export type ShareState = 'idle' | 'submitting' | 'success' | 'error';

export interface PendingLightingTest {
  fromMode: number;
  fromLightType: number;
  fromLabel: string;
  toMode: number;
  toLightType: number;
  toLabel: string;
  originalPerf: Uint8Array;
  updatedPerf: Uint8Array | null;
  readbackMatched: boolean;
  elapsedMs: number;
  restored: boolean;
  restoreVerified: boolean;
  answer: LightingModeAnswer | null;
  error?: string;
  phase: 'confirm' | 'restoring' | 'share';
}

export interface UiState {
  page: PageId;
  connection: ConnectionState;
  device: HidDeviceLike | null;
  transport: TransportKind | null;
  deviceLabel: string | null;
  model: ResolvedModel;
  snapshot: DiagnosticsSnapshot;
  /** In-memory validated performance block used for lighting-mode restore. */
  rawPerformance: Uint8Array | null;
  probes: SharedProbeResult[];
  activeProbe: ProbeId | null;
  controlStatus: ControlStatus;
  message: string;
  report: SharedDiagnosticReport | null;
  lightingSwitching: boolean;
  lightingTest: PendingLightingTest | null;
  lastLightingModeTest: SharedLightingModeTest | null;
  lightingShareState: ShareState;
  lightingShareMessage: string;
  lightingShareId: string | null;
  selectedLayer: number;
  selectedKeySlot: number;
  selectedLedSlot: number;
  rgbBrush: string;
  consent: boolean;
  shareState: ShareState;
  shareMessage: string;
  shareId: string | null;
  webHidUnavailable: string | null;
  modal: ModalId | null;
  sharingChoice: SharingChoice;
  privacyAcknowledged: boolean;
}
