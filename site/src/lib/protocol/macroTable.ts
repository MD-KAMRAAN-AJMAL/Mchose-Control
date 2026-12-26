/**
 * Wireless macro table summary.
 *
 * Only the directory structure is validated and counted. Macro names, events
 * and raw bytes are deliberately discarded here so they can never leak into a
 * report or the UI.
 */

export interface MacroTableSummary {
  entries: number;
}

const CAPACITY = 512;
const ENTRY_SIZE = 4;

export function summarizeMacroTable(raw: Uint8Array): MacroTableSummary {
  if (raw.length < CAPACITY) {
    throw new Error(`Macro table is ${raw.length} bytes; expected at least ${CAPACITY}.`);
  }
  if (raw[0] === 0 && raw[1] === 0) return { entries: 0 };

  const directorySize = (raw[0]! | (raw[1]! << 8)) >>> 0;
  if (directorySize % ENTRY_SIZE !== 0 || directorySize > CAPACITY) {
    throw new Error('Macro table directory header is invalid.');
  }
  const count = directorySize / ENTRY_SIZE;
  const utf8 = new TextDecoder('utf-8', { fatal: true });
  let expectedAddress = directorySize;

  for (let index = 0; index < count; index += 1) {
    const offset = index * ENTRY_SIZE;
    const address = raw[offset]! | (raw[offset + 1]! << 8);
    const length = raw[offset + 2]! | (raw[offset + 3]! << 8);
    if (address !== expectedAddress || length === 0 || address + length > CAPACITY) {
      throw new Error(`Macro directory entry ${index} is invalid.`);
    }
    const nameLen = raw[address]!;
    if (nameLen < 2 || 1 + nameLen > length || (length - 1 - nameLen) % ENTRY_SIZE !== 0) {
      throw new Error(`Macro entry ${index} has an invalid name or event length.`);
    }
    try {
      // Validate UTF-8 without retaining or returning the name.
      utf8.decode(raw.subarray(address + 1, address + 1 + nameLen));
    } catch {
      throw new Error(`Macro entry ${index} name is not valid UTF-8.`);
    }
    for (let cursor = address + 1 + nameLen; cursor < address + length; cursor += ENTRY_SIZE) {
      const eventType = (raw[cursor]! >> 4) & 0x07;
      if (eventType > 2) {
        throw new Error(`Macro entry ${index} contains an unsupported event.`);
      }
    }
    expectedAddress = address + length;
  }

  return { entries: count };
}
