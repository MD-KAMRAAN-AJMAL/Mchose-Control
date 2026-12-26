import type {
  ProbeId,
  SharedDiagnosticReport,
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

export interface UiState {
  page: PageId;
  connection: ConnectionState;
  device: HidDeviceLike | null;
  transport: TransportKind | null;
  deviceLabel: string | null;
  model: ResolvedModel;
  snapshot: DiagnosticsSnapshot;
  probes: SharedProbeResult[];
  activeProbe: ProbeId | null;
  controlStatus: ControlStatus;
  message: string;
  report: SharedDiagnosticReport | null;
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
