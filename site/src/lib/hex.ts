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

export function rgbHex(r: number, g: number, b: number): string {
  return `#${byteHex(r & 0xff)}${byteHex(g & 0xff)}${byteHex(b & 0xff)}`;
}

export function truncateError(message: string, max = 300): string {
  return message.length <= max ? message : `${message.slice(0, max - 1)}…`;
}
