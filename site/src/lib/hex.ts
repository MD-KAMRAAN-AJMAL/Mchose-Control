/** Small byte/hex helpers shared by protocol code and the UI. */

const HEX = '0123456789abcdef';

export function toHex(bytes: Uint8Array): string {
  let out = '';
  for (const byte of bytes) out += HEX[(byte >> 4) & 0x0f]! + HEX[byte & 0x0f]!;
  return out;
}

export function toSpacedHex(bytes: Uint8Array): string {
  const parts: string[] = [];
  for (const byte of bytes) parts.push(HEX[(byte >> 4) & 0x0f]! + HEX[byte & 0x0f]!);
  return parts.join(' ');
}

export function hexToBytes(hex: string): Uint8Array {
  const clean = hex.replace(/\s+/g, '');
  if (clean.length % 2 !== 0 || /[^0-9a-fA-F]/.test(clean)) {
    throw new Error('Invalid hex string.');
  }
  const out = new Uint8Array(clean.length / 2);
  for (let i = 0; i < out.length; i += 1) {
    out[i] = Number.parseInt(clean.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
}

export function bytesEqual(a: ArrayLike<number>, b: ArrayLike<number>): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

export function byteHex(byte: number): string {
  return HEX[(byte >> 4) & 0x0f]! + HEX[byte & 0x0f]!;
}

export function hex2(byte: number): string {
  return byteHex(byte & 0xff);
}

export function hex4(value: number): string {
  return `0x${byteHex(value & 0xff)}`;
}

export function rgbHex(r: number, g: number, b: number): string {
  return `#${byteHex(r & 0xff)}${byteHex(g & 0xff)}${byteHex(b & 0xff)}`;
}

export function formatBytes(bytes: Uint8Array): string {
  return `${bytes.length} byte${bytes.length === 1 ? '' : 's'}`;
}

export function truncateError(message: string, max = 300): string {
  return message.length <= max ? message : `${message.slice(0, max - 1)}…`;
}

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === 'string') return error;
  try {
    return JSON.stringify(error);
  } catch {
    return 'Unknown error';
  }
}
