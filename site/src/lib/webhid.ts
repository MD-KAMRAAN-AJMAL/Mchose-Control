/**
 * WebHID transport wrapper for MCHOSE diagnostics.
 *
 * Only Chromium-based browsers expose `navigator.hid` in secure contexts
 * (HTTPS or localhost). Every read request is validated by the fixed
 * read-request guards in `protocol/receiver.ts` and `protocol/wired.ts`.
 * The only write method on each transport is the guarded performance-block
 * write (`command 0x04`) used exclusively to switch lighting mode or restore
 * the captured original performance block.
 */

import {
  RECEIVER_REPORT_ID,
  RECEIVER_REPORT_LEN,
  validateReceiverPerformanceWritePacket,
  validateReceiverReadRequest,
  type ReceiverInputFrame,
  type ReceiverWriteIo,
} from './protocol/receiver';
import {
  WIRED_FRAME_LEN,
  validateWiredPerformanceWriteRequest,
  validateWiredReadRequest,
  type WiredWriteIo,
} from './protocol/wired';

export const RECEIVER_IDS = { vendorId: 0x41e4, productId: 0x2001 } as const;
export const WIRED_IDS = { vendorId: 0x258a, productId: 0x010c } as const;

export type TransportKind = 'receiver' | 'wired';

export interface HidCollectionInfo {
  usagePage?: number;
  usage?: number;
  type?: number;
}

export interface HidInputReportEvent {
  reportId: number;
  data: DataView;
}

export interface HidDeviceLike {
  vendorId: number;
  productId: number;
  productName: string;
  opened: boolean;
  collections?: readonly HidCollectionInfo[];
  open(): Promise<void>;
  close(): Promise<void>;
  sendReport(reportId: number, data: Uint8Array): Promise<void>;
  sendFeatureReport(reportId: number, data: Uint8Array): Promise<void>;
  receiveFeatureReport(reportId: number): Promise<DataView>;
  addEventListener(type: 'inputreport', listener: (event: HidInputReportEvent) => void): void;
  addEventListener(type: 'disconnect', listener: () => void): void;
  removeEventListener(type: 'inputreport', listener: (event: HidInputReportEvent) => void): void;
  removeEventListener(type: 'disconnect', listener: () => void): void;
}

export interface HidDeviceFilter {
  vendorId: number;
  productId: number;
  usagePage?: number;
  usage?: number;
}

export interface HidLike {
  requestDevice(options: { filters: HidDeviceFilter[] }): Promise<HidDeviceLike[]>;
  getDevices(): Promise<HidDeviceLike[]>;
}

export const HID_FILTERS: readonly HidDeviceFilter[] = [
  {
    vendorId: RECEIVER_IDS.vendorId,
    productId: RECEIVER_IDS.productId,
    usagePage: 0xff02,
    usage: 0x0002,
  },
  {
    vendorId: WIRED_IDS.vendorId,
    productId: WIRED_IDS.productId,
    usagePage: 0xff00,
  },
];

export function getHid(): HidLike | null {
  if (typeof navigator === 'undefined') return null;
  const hid = (navigator as unknown as { hid?: HidLike }).hid;
  return hid && typeof hid.requestDevice === 'function' && typeof hid.getDevices === 'function'
    ? hid
    : null;
}

export function webHidUnavailableReason(): string | null {
  if (typeof window === 'undefined') return 'Open this page in a browser to connect to your keyboard.';
  if (!window.isSecureContext) {
    return 'This page needs a secure connection (HTTPS or localhost) before it can connect to your keyboard.';
  }
  if (!getHid()) {
    return "This browser can't connect to a keyboard. Use desktop Chrome, Edge, or Opera.";
  }
  return null;
}

function hasCollection(
  device: HidDeviceLike,
  predicate: (collection: HidCollectionInfo) => boolean,
): boolean {
  return Array.isArray(device.collections) && device.collections.some(predicate);
}

export function classifySupportedDevice(device: HidDeviceLike): TransportKind | null {
  if (device.vendorId === RECEIVER_IDS.vendorId && device.productId === RECEIVER_IDS.productId) {
    const collectionMatch = hasCollection(device, (collection) => {
      if (collection.usagePage !== 0xff02) return false;
      return collection.usage === undefined || collection.usage === 0x0002;
    });
    if (collectionMatch || device.collections === undefined) return 'receiver';
  }
  if (device.vendorId === WIRED_IDS.vendorId && device.productId === WIRED_IDS.productId) {
    const collectionMatch = hasCollection(
      device,
      (collection) => collection.usagePage === 0xff00,
    );
    if (collectionMatch || device.collections === undefined) return 'wired';
  }
  return null;
}

export interface SupportedDevice {
  device: HidDeviceLike;
  transport: TransportKind;
  label: string;
}

export function describeSupportedDevice(device: HidDeviceLike, transport: TransportKind): string {
  const product = (device.productName || '').trim();
  if (transport === 'receiver') {
    return product.length > 0 ? `${product} · 2.4 GHz receiver` : 'MCHOSE 2.4 GHz receiver';
  }
  return product.length > 0 ? `${product} · USB-C wired` : 'MCHOSE USB-C wired keyboard';
}

export function supportedDevices(devices: readonly HidDeviceLike[]): SupportedDevice[] {
  const out: SupportedDevice[] = [];
  for (const device of devices) {
    const transport = classifySupportedDevice(device);
    if (!transport) continue;
    out.push({ device, transport, label: describeSupportedDevice(device, transport) });
  }
  // Match desktop service precedence: wired before 2.4 GHz receiver.
  return out.sort((a, b) => (a.transport === b.transport ? 0 : a.transport === 'wired' ? -1 : 1));
}

export async function requestSupportedDevice(): Promise<SupportedDevice | null> {
  const hid = getHid();
  if (!hid) throw new Error(webHidUnavailableReason() ?? "This browser can't connect to a keyboard.");
  const selected = await hid.requestDevice({ filters: [...HID_FILTERS] });
  return supportedDevices(selected)[0] ?? null;
}

export async function getGrantedSupportedDevices(): Promise<SupportedDevice[]> {
  const hid = getHid();
  if (!hid) return [];
  return supportedDevices(await hid.getDevices());
}

export function dataviewToBytes(view: DataView): Uint8Array {
  return new Uint8Array(view.buffer, view.byteOffset, view.byteLength).slice();
}

/** Receiver output-report transport implementing read and guarded perf-write IO. */
export class ReceiverTransport implements ReceiverWriteIo {
  private readonly device: HidDeviceLike;
  private readonly queue: ReceiverInputFrame[] = [];
  private waiter: ((event: ReceiverInputFrame | null) => void) | null = null;
  private disconnected = false;
  private readonly onInputReport: (event: HidInputReportEvent) => void;

  constructor(device: HidDeviceLike) {
    this.device = device;
    this.onInputReport = (event) => {
      if (this.disconnected) return;
      const data = dataviewToBytes(event.data);
      // Vendor replies normally arrive on report ID 0x13 with 19 data bytes
      // (WebHID excludes the report ID). Accept a bare 19-byte frame, or a
      // 20-byte frame that still carries the leading 0x13, from collections
      // that do not split the report ID out. Ignore standard keyboard input
      // reports and wrong-length vendor noise.
      const normalVendorReport =
        event.reportId === RECEIVER_REPORT_ID && data.length === RECEIVER_REPORT_LEN;
      const bareVendorFrame = data.length === RECEIVER_REPORT_LEN;
      const unstrippedVendorFrame =
        data.length === RECEIVER_REPORT_LEN + 1 && data[0] === RECEIVER_REPORT_ID;
      if (!normalVendorReport && !bareVendorFrame && !unstrippedVendorFrame) {
        return;
      }
      const frame: ReceiverInputFrame = { reportId: event.reportId, data };
      if (this.waiter) {
        const resolve = this.waiter;
        this.waiter = null;
        resolve(frame);
      } else if (this.queue.length < 256) {
        this.queue.push(frame);
      }
    };
    device.addEventListener('inputreport', this.onInputReport);
  }

  markDisconnected(): void {
    this.disconnected = true;
    this.queue.length = 0;
    if (this.waiter) {
      const resolve = this.waiter;
      this.waiter = null;
      resolve(null);
    }
    try {
      this.device.removeEventListener('inputreport', this.onInputReport);
    } catch {
      // Ignore listener cleanup errors on a disconnected device.
    }
  }

  isDisconnected(): boolean {
    return this.disconnected;
  }

  resetInput(): void {
    this.queue.length = 0;
  }

  async sendRequest(frame: Uint8Array): Promise<void> {
    if (this.disconnected) throw new Error('Keyboard disconnected.');
    const error = validateReceiverReadRequest(frame);
    if (error) throw new Error(error);
    // WebHID data excludes the report ID; the guard above already verified
    // the 20-byte frame including 0x13 and its checksum.
    await this.device.sendReport(RECEIVER_REPORT_ID, frame.slice(1));
  }

  async sendPerformanceWritePacket(frame: Uint8Array): Promise<void> {
    if (this.disconnected) throw new Error('Keyboard disconnected.');
    const error = validateReceiverPerformanceWritePacket(frame);
    if (error) throw new Error(error);
    await this.device.sendReport(RECEIVER_REPORT_ID, frame.slice(1));
  }

  nextFrame(timeoutMs: number): Promise<ReceiverInputFrame | null> {
    const queued = this.queue.shift();
    if (queued) return Promise.resolve(queued);
    if (this.disconnected) return Promise.resolve(null);
    return new Promise((resolve) => {
      let settled = false;
      const finish = (value: ReceiverInputFrame | null) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        if (this.waiter === wrapped) this.waiter = null;
        resolve(value);
      };
      const wrapped = (value: ReceiverInputFrame | null) => finish(value);
      const timer = setTimeout(() => finish(null), Math.max(1, timeoutMs));
      this.waiter = wrapped;
    });
  }
}

/** Wired feature-report transport implementing read and guarded perf-write IO. */
export class WiredTransport implements WiredWriteIo {
  private readonly device: HidDeviceLike;
  private reportId = 0x06;
  private disconnected = false;

  constructor(device: HidDeviceLike) {
    this.device = device;
  }

  markDisconnected(): void {
    this.disconnected = true;
  }

  async sendRead(frame: Uint8Array): Promise<void> {
    if (this.disconnected) throw new Error('Keyboard disconnected.');
    if (frame.length < 2) throw new Error('Invalid wired feature read frame.');
    const reportId = frame[0]!;
    const data = frame.slice(1);
    const error = validateWiredReadRequest(reportId, data);
    if (error) throw new Error(error);
    this.reportId = reportId;
    // WebHID data excludes the report ID byte -> 519-byte feature payload.
    await this.device.sendFeatureReport(reportId, data);
  }

  async sendPerformanceWrite(frame: Uint8Array): Promise<void> {
    if (this.disconnected) throw new Error('Keyboard disconnected.');
    if (frame.length !== WIRED_FRAME_LEN) {
      throw new Error(`Invalid wired performance write frame (got ${frame.length} bytes).`);
    }
    const reportId = frame[0]!;
    const data = frame.slice(1);
    const error = validateWiredPerformanceWriteRequest(reportId, data);
    if (error) throw new Error(error);
    this.reportId = reportId;
    await this.device.sendFeatureReport(reportId, data);
  }

  async receiveFeature(): Promise<Uint8Array> {
    if (this.disconnected) throw new Error('Keyboard disconnected.');
    const view = await this.device.receiveFeatureReport(this.reportId);
    return dataviewToBytes(view);
  }

  sleep(ms: number): Promise<void> {
    return new Promise((resolve) => setTimeout(resolve, ms));
  }
}

export async function openHidDevice(device: HidDeviceLike): Promise<void> {
  if (!device.opened) await device.open();
}

export async function closeHidDevice(device: HidDeviceLike): Promise<void> {
  if (!device.opened) return;
  try {
    await device.close();
  } catch {
    // Closing an already-disconnected device is harmless.
  }
}
