import { describe, expect, it } from 'vitest';
import { summarizeMacroTable } from '../src/lib/protocol/macroTable';

interface MacroFixture {
  name: string;
  events: number[][];
}

/** Builds a valid 512-byte macro table with [addrLo, addrHi, lenLo, lenHi] directory. */
function buildMacroTable(macros: MacroFixture[]): Uint8Array {
  const table = new Uint8Array(512);
  const directorySize = macros.length * 4;
  let cursor = directorySize;
  macros.forEach((macro, index) => {
    const nameBytes = new TextEncoder().encode(macro.name);
    const body = new Uint8Array(1 + nameBytes.length + macro.events.length * 4);
    body[0] = nameBytes.length;
    body.set(nameBytes, 1);
    macro.events.forEach((event, eventIndex) => body.set(event, 1 + nameBytes.length + eventIndex * 4));
    table[index * 4] = cursor & 0xff;
    table[index * 4 + 1] = cursor >> 8;
    table[index * 4 + 2] = body.length & 0xff;
    table[index * 4 + 3] = body.length >> 8;
    table.set(body, cursor);
    cursor += body.length;
  });
  return table;
}

describe('wireless macro table summary', () => {
  it('counts directory entries without retaining names or events', () => {
    const table = buildMacroTable([
      { name: 'SecretAlpha', events: [[0x00, 0, 50, 0x05], [0x80, 0, 50, 0x05]] },
      { name: 'HiddenBeta', events: [[0x00, 0, 10, 0x04]] },
    ]);
    const summary = summarizeMacroTable(table);
    expect(summary).toEqual({ entries: 2 });
    expect(Object.keys(summary)).toEqual(['entries']);
    const serialized = JSON.stringify(summary);
    expect(serialized).not.toContain('SecretAlpha');
    expect(serialized).not.toContain('HiddenBeta');
    expect(serialized).not.toContain('05');
  });

  it('treats an all-zero table as zero macros', () => {
    expect(summarizeMacroTable(new Uint8Array(512))).toEqual({ entries: 0 });
    const larger = new Uint8Array(1024);
    expect(summarizeMacroTable(larger)).toEqual({ entries: 0 });
  });

  it('accepts mouse events and release flags while validating event types', () => {
    const table = buildMacroTable([
      { name: 'Mouse', events: [[0x20, 0x01, 0x02, 0x03], [0xa0, 0x00, 0x05, 0x00]] },
    ]);
    expect(summarizeMacroTable(table)).toEqual({ entries: 1 });
  });

  it('rejects short buffers and malformed directory entries', () => {
    expect(() => summarizeMacroTable(new Uint8Array(511))).toThrow(/at least 512/);

    const badHeader = buildMacroTable([{ name: 'X1', events: [] }]);
    badHeader[0] = 3;
    expect(() => summarizeMacroTable(badHeader)).toThrow(/directory header is invalid/);

    const hugeDirectory = buildMacroTable([{ name: 'X1', events: [] }]);
    hugeDirectory[0] = 0xff;
    hugeDirectory[1] = 0xff;
    expect(() => summarizeMacroTable(hugeDirectory)).toThrow(/directory header is invalid/);

    const badAddress = buildMacroTable([
      { name: 'X1', events: [] },
      { name: 'Y2', events: [] },
    ]);
    badAddress[4] = 9;
    expect(() => summarizeMacroTable(badAddress)).toThrow(/entry 1 is invalid/);

    const zeroLength = buildMacroTable([{ name: 'X1', events: [] }]);
    zeroLength[2] = 0;
    zeroLength[3] = 0;
    expect(() => summarizeMacroTable(zeroLength)).toThrow(/entry 0 is invalid/);

    const overflow = buildMacroTable([{ name: 'X1', events: [] }]);
    overflow[2] = 0xff;
    overflow[3] = 0x02;
    expect(() => summarizeMacroTable(overflow)).toThrow(/entry 0 is invalid/);
  });

  it('rejects invalid names, lengths, UTF-8 and unsupported event types', () => {
    const shortName = buildMacroTable([{ name: 'A', events: [] }]);
    expect(() => summarizeMacroTable(shortName)).toThrow(/invalid name or event length/);

    const notUtf8 = buildMacroTable([{ name: 'AB', events: [] }]);
    notUtf8[5] = 0xff; // first name byte
    expect(() => summarizeMacroTable(notUtf8)).toThrow(/not valid UTF-8/);

    const badEvent = buildMacroTable([{ name: 'AB', events: [[0x30, 0, 0, 0]] }]);
    expect(() => summarizeMacroTable(badEvent)).toThrow(/unsupported event/);

    const misalignedEvents = buildMacroTable([{ name: 'AB', events: [] }]);
    // length = 1 + 2 + 1 extra byte -> not a multiple of 4 after name
    misalignedEvents[2] = 4;
    expect(() => summarizeMacroTable(misalignedEvents)).toThrow(/invalid name or event length/);
  });
});
