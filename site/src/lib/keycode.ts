/**
 * Compact key-code labels for keycaps, mirroring `decode_key_code` in
 * `src/ui/keyboard_layout.rs` so the browser canvas shows the same short
 * sublabels as the desktop app.
 */

export function decodeKeyCodeShort(code: ArrayLike<number>): string {
  if (code.length < 4) return '—';
  const b0 = code[0]!;
  const b1 = code[1]!;
  const b2 = code[2]!;
  const b3 = code[3]!;
  if (b0 === 0 && b1 === 0 && b2 === 0 && b3 === 0) return '—';
  if (b0 === 3) {
    const mode = b1;
    return `M${b3}·${mode === 2 ? '∞' : mode === 4 ? 'H' : '1x'}`;
  }
  if (b0 === 13 && b1 === 0 && b2 === 0 && b3 === 0) return 'Fn';
  if (b0 === 1 && b1 === 0 && b2 === 1) {
    switch (b3) {
      case 1:
        return 'L-Clk';
      case 2:
        return 'R-Clk';
      case 4:
        return 'M-Clk';
      case 8:
        return 'M-Back';
      case 16:
        return 'M-Fwd';
      default:
        break;
    }
  }
  if (b0 === 2 && b1 === 0 && b2 === 0) {
    switch (b3) {
      case 205:
        return 'Play';
      case 181:
        return 'Next';
      case 182:
        return 'Prev';
      case 226:
        return 'Mute';
      case 233:
        return 'Vol+';
      case 234:
        return 'Vol−';
      case 111:
        return 'Bri+';
      case 112:
        return 'Bri−';
      default:
        break;
    }
  }
  if (b0 === 2 && b1 === 0 && b2 === 1 && b3 === 146) return 'Calc';
  if (b0 === 7 && b1 === 0 && b2 === 0) return `Bt${b3}`;
  if (b0 === 8) return `L${b1}.${b2}.${b3}`;

  if (b0 === 0) {
    const mods = b1;
    const key = b3;
    if (mods !== 0 && key === 0) {
      switch (mods) {
        case 1:
          return 'LCtrl';
        case 2:
          return 'LShft';
        case 4:
          return 'LOpt';
        case 8:
          return 'LCmd';
        case 16:
          return 'RCtrl';
        case 32:
          return 'RShft';
        case 64:
          return 'ROpt';
        case 128:
          return 'RCmd';
        default:
          return 'Mod';
      }
    }
    let keyName: string;
    if (key >= 4 && key <= 29) keyName = String.fromCharCode('A'.charCodeAt(0) + (key - 4));
    else if (key >= 30 && key <= 38) keyName = String.fromCharCode('1'.charCodeAt(0) + (key - 30));
    else {
      switch (key) {
        case 39:
          keyName = '0';
          break;
        case 40:
          keyName = 'Enter';
          break;
        case 41:
          keyName = 'Esc';
          break;
        case 42:
          keyName = 'Bksp';
          break;
        case 43:
          keyName = 'Tab';
          break;
        case 44:
          keyName = 'Space';
          break;
        case 45:
          keyName = '-';
          break;
        case 46:
          keyName = '=';
          break;
        case 47:
          keyName = '[';
          break;
        case 48:
          keyName = ']';
          break;
        case 49:
          keyName = '\\';
          break;
        case 51:
          keyName = ';';
          break;
        case 52:
          keyName = "'";
          break;
        case 53:
          keyName = '`';
          break;
        case 54:
          keyName = ',';
          break;
        case 55:
          keyName = '.';
          break;
        case 56:
          keyName = '/';
          break;
        case 57:
          keyName = 'Caps';
          break;
        default:
          if (key >= 58 && key <= 69) keyName = `F${key - 57}`;
          else if (key === 73) keyName = 'Ins';
          else if (key === 74) keyName = 'Home';
          else if (key === 75) keyName = 'PgUp';
          else if (key === 76) keyName = 'Del';
          else if (key === 77) keyName = 'End';
          else if (key === 78) keyName = 'PgDn';
          else if (key === 79) keyName = '→';
          else if (key === 80) keyName = '←';
          else if (key === 81) keyName = '↓';
          else if (key === 82) keyName = '↑';
          else keyName = key.toString(16).toUpperCase().padStart(2, '0');
      }
    }
    if (mods === 0) return keyName;
    let prefix = '';
    if ((mods & 1) !== 0 || (mods & 16) !== 0) prefix += 'C+';
    if ((mods & 2) !== 0 || (mods & 32) !== 0) prefix += 'S+';
    if ((mods & 4) !== 0 || (mods & 64) !== 0) prefix += 'O+';
    if ((mods & 8) !== 0 || (mods & 128) !== 0) prefix += '⌘+';
    return `${prefix}${keyName}`;
  }

  const hex2 = (value: number) => value.toString(16).toUpperCase().padStart(2, '0');
  return `${hex2(b0)}:${hex2(b3)}`;
}
