import type { KeyLayerInfo, LedColor, ModelSpec, PhysicalKey } from '../lib/models';
import { decodeKeyCodeShort } from '../lib/keycode';

export type KeyboardMode = 'keymap' | 'macro' | 'rgb';

export interface KeyboardRenderOptions {
  model: ModelSpec;
  layerIndex: number;
  layer: KeyLayerInfo | null;
  mode: KeyboardMode;
  selectedSlot: number;
  leds?: readonly LedColor[] | null;
}

const ZERO = [0, 0, 0, 0] as const;

function equals4(a: ArrayLike<number>, b: ArrayLike<number>): boolean {
  return a.length >= 4 && b.length >= 4 && a[0] === b[0] && a[1] === b[1] && a[2] === b[2] && a[3] === b[3];
}

function zero4(a: ArrayLike<number>): boolean {
  return a.length >= 4 && a[0] === 0 && a[1] === 0 && a[2] === 0 && a[3] === 0;
}

function currentRecord(layer: KeyLayerInfo | null, key: PhysicalKey): Uint8Array | null {
  if (!layer) return null;
  const start = key.slot * 4;
  if (start + 4 > layer.bytes.length) return null;
  return layer.bytes.slice(start, start + 4);
}

function ledColorLabel(rgb: readonly [number, number, number]): string {
  if (rgb[0] === 0 && rgb[1] === 0 && rgb[2] === 0) return 'Light off';
  const named: ReadonlyArray<[string, readonly [number, number, number]]> = [
    ['Red', [255, 0, 0]],
    ['Orange', [255, 130, 0]],
    ['Yellow', [255, 230, 0]],
    ['Green', [0, 255, 0]],
    ['Cyan', [0, 255, 255]],
    ['Blue', [0, 83, 255]],
    ['Purple', [170, 0, 255]],
    ['Pink', [255, 0, 170]],
    ['White', [255, 255, 255]],
  ];
  const match = named.find(
    (entry) =>
      entry[1][0] === rgb[0] && entry[1][1] === rgb[1] && entry[1][2] === rgb[2],
  );
  return match ? `${match[0]} light` : 'Custom light color';
}

function renderKey(
  key: PhysicalKey,
  opts: KeyboardRenderOptions,
  current: Uint8Array | null,
  led: LedColor | null,
): string {
  const { layerIndex, mode, selectedSlot } = opts;
  const selected = key.slot === selectedSlot;
  const isMacro = mode !== 'rgb' && current !== null && current[0] === 3;
  const defaultCode = layerIndex === 0 ? key.defaultCode : layerIndex === 1 ? key.defaultFnCode : ZERO;
  const remapped =
    mode !== 'rgb' && current !== null && !equals4(current, defaultCode);
  const showRemappedBorder = remapped;

  let sublabel: string | null = null;
  if (mode !== 'rgb' && current !== null && !zero4(current)) {
    const showSub = layerIndex === 0 ? !equals4(current, defaultCode) : true;
    if (showSub && (mode === 'keymap' || isMacro)) {
      sublabel = decodeKeyCodeShort(current);
    }
  }

  let ledColor: string;
  if (mode === 'rgb') {
    ledColor = led && (led.rgb[0] !== 0 || led.rgb[1] !== 0 || led.rgb[2] !== 0) ? led.hex : 'var(--border)';
  } else if (selected) {
    ledColor = 'var(--accent)';
  } else if (isMacro) {
    ledColor = 'var(--green)';
  } else {
    ledColor = 'var(--keycap-led-off)';
  }

  const classes = ['keycap'];
  if (key.isModifier) classes.push('modifier');
  if (selected) classes.push('selected');
  if (showRemappedBorder) classes.push('remapped');
  if (isMacro) classes.push('macro-key');

  const width = key.width * 1.15;
  const marginLeft = key.marginLeft * 1.15;
  const target = mode === 'rgb' ? 'led' : 'key';
  const title =
    mode === 'rgb' && led
      ? `${key.label} · ${ledColorLabel(led.rgb)}`
      : sublabel
        ? `${key.label} · ${sublabel}`
        : key.label;

  return `<button type="button" class="${classes.join(' ')}" style="width:${width}px;margin-left:${marginLeft}px" data-action="select-key" data-target="${target}" data-slot="${key.slot}" aria-pressed="${selected}" title="${escapeAttr(title)}">
    <span class="keycap-label">${escapeHtml(key.label)}</span>
    <span class="keycap-bottom">
      ${sublabel !== null ? `<span class="keycap-sub${isMacro ? ' macro' : ''}">${escapeHtml(sublabel)}</span>` : ''}
      <span class="keycap-led" style="background:${ledColor}"></span>
    </span>
  </button>`;
}

function escapeHtml(value: string): string {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

function escapeAttr(value: string): string {
  return escapeHtml(value);
}

/** Renders the dark G75-style chassis using the same 1.15 scale as the GPUI app. */
export function renderKeyboard(opts: KeyboardRenderOptions): string {
  const rows: string[] = [];
  const keys = opts.model.layout;
  for (let rowIndex = 0; rowIndex <= 5; rowIndex += 1) {
    const rowKeys = keys.filter((key) => key.row === rowIndex);
    if (rowKeys.length === 0) continue;
    const marginTop = rowIndex === 1 ? 12 : rowIndex === 0 ? 0 : 4;
    const keyHtml = rowKeys
      .map((key) => {
        const current = currentRecord(opts.layer, key);
        const led = opts.mode === 'rgb' ? (opts.leds?.[key.slot] ?? null) : null;
        return renderKey(key, opts, current, led);
      })
      .join('');
    rows.push(`<div class="keyboard-row" style="margin-top:${marginTop}px">${keyHtml}</div>`);
  }
  return `<div class="keyboard" role="group" aria-label="${escapeAttr(`${opts.model.displayName} keyboard layout`)}">${rows.join('')}</div>`;
}
