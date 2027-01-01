import {
  brightnessPresets,
  effectLabel,
  effectModes,
  formatBrightness,
  formatBrightnessCompact,
  lightingCapabilities,
  type ModelSpec,
  type PerformanceInfo,
} from '../../lib/models';
import { renderKeyboard } from '../keyboard';
import {
  button,
  card,
  cardHeader,
  escapeAttr,
  escapeHtml,
  hairline,
  notice,
  sectionLabel,
  staticButton,
  staticPill,
  statusChip,
} from '../components';
import type { UiState } from '../types';

interface Swatch {
  label: string;
  hex: string;
}

const EFFECT_SWATCHES: readonly Swatch[] = [
  { label: 'Red', hex: '#ff0000' },
  { label: 'Orange', hex: '#ff8200' },
  { label: 'Yellow', hex: '#ffe600' },
  { label: 'Green', hex: '#00ff00' },
  { label: 'Cyan', hex: '#00ffff' },
  { label: 'Blue', hex: '#0053ff' },
  { label: 'Purple', hex: '#aa00ff' },
  { label: 'Pink', hex: '#ff00aa' },
  { label: 'White', hex: '#ffffff' },
];

const BRUSHES: readonly Swatch[] = [
  ...EFFECT_SWATCHES,
  { label: 'Off (Black)', hex: '#000000' },
];

type Bar = readonly [x: number, height: number, opacity: number];
type Dot = readonly [x: number, y: number, radius: number, opacity: number];

function barsSvg(
  bars: readonly Bar[],
  xOffset: number,
  width: number,
  radius: number,
  yForHeight: (height: number) => number,
): string {
  return bars
    .map(
      ([x, height, opacity]) =>
        `<rect x="${x + xOffset}" y="${yForHeight(height)}" width="${width}" height="${height}" rx="${radius}" fill="var(--accent)" opacity="${opacity}"/>`,
    )
    .join('');
}

function dotsSvg(dots: readonly Dot[]): string {
  return dots
    .map(
      ([x, y, radius, opacity]) =>
        `<circle cx="${x}" cy="${y}" r="${radius}" fill="var(--accent)" opacity="${opacity}"/>`,
    )
    .join('');
}

function effectPreview(mode: number, customMode: number): string {
  const accent = 'var(--accent)';
  const body = ((): string => {
    if (mode === customMode) {
      const cells = [0, 1, 2, 3, 4, 5, 6, 7, 8];
      return cells
        .map((idx) => {
          const col = idx % 3;
          const row = Math.floor(idx / 3);
          const color = EFFECT_SWATCHES[(idx + 3) % EFFECT_SWATCHES.length]!;
          return `<rect x="${38 + col * 8}" y="${4 + row * 8}" width="6.5" height="6.5" rx="2" fill="${color.hex}"/>`;
        })
        .join('');
    }
    switch (mode) {
      case 0:
        return `<circle cx="48" cy="15" r="8" fill="none" stroke="var(--border-strong)" stroke-width="1.4"/>
          <circle cx="48" cy="15" r="2" fill="var(--border-strong)" opacity="0.55"/>`;
      case 1:
        return `<rect x="28" y="11.5" width="40" height="7" rx="3.5" fill="${accent}"/>`;
      case 2:
        return `<circle cx="48" cy="15" r="10.5" fill="${accent}" opacity="0.12"/>
          <circle cx="48" cy="15" r="6" fill="${accent}" opacity="0.3"/>
          <circle cx="48" cy="15" r="2.8" fill="${accent}"/>`;
      case 3:
        return [0, 1, 2, 3, 4, 5, 6]
          .map(
            (idx) =>
              `<rect x="${28 + idx * 6}" y="11" width="6" height="8" fill="${EFFECT_SWATCHES[idx]!.hex}"/>`,
          )
          .join('');
      case 4:
        return `<circle cx="30" cy="15" r="3.4" fill="${accent}" opacity="0.2"/>
          <circle cx="48" cy="15" r="4" fill="${accent}"/>
          <circle cx="66" cy="15" r="3.4" fill="${accent}" opacity="0.45"/>`;
      case 5:
        return barsSvg(
          [
            [36, 16, 0.45],
            [44, 10, 0.85],
            [52, 18, 1],
            [60, 14, 0.7],
            [68, 8, 0.4],
          ],
          -1.6,
          3.2,
          1.6,
          (height) => 15 - height / 2,
        );
      case 6:
      case 7:
        return `<circle cx="48" cy="15" r="11" fill="none" stroke="${accent}" stroke-width="1.4" opacity="0.24"/>
          <circle cx="48" cy="15" r="7" fill="none" stroke="${accent}" stroke-width="1.6" opacity="0.55"/>
          <circle cx="48" cy="15" r="2.6" fill="${accent}"/>`;
      case 8:
        return dotsSvg([
          [22, 8, 1.4, 0.55],
          [33, 20, 2.2, 0.9],
          [46, 6, 1.3, 0.5],
          [58, 20, 2.2, 1],
          [70, 9, 1.7, 0.7],
          [80, 22, 1.3, 0.45],
          [26, 24, 1.1, 0.35],
        ]);
      case 10:
        return `<rect x="20" y="9" width="14" height="3.4" rx="1.7" fill="${accent}" opacity="0.9"/>
          <rect x="38" y="9" width="8" height="3.4" rx="1.7" fill="${accent}" opacity="0.5"/>
          <rect x="51" y="9" width="14" height="3.4" rx="1.7" fill="${accent}" opacity="0.9"/>
          <rect x="69" y="9" width="6" height="3.4" rx="1.7" fill="${accent}" opacity="0.5"/>
          <rect x="25" y="17" width="8" height="3.4" rx="1.7" fill="${accent}" opacity="0.5"/>
          <rect x="38" y="17" width="18" height="3.4" rx="1.7" fill="${accent}" opacity="0.9"/>
          <rect x="60" y="17" width="8" height="3.4" rx="1.7" fill="${accent}" opacity="0.5"/>
          <rect x="73" y="17" width="8" height="3.4" rx="1.7" fill="${accent}" opacity="0.9"/>`;
      case 11:
        return barsSvg(
          [
            [28, 6, 0.45],
            [34, 12, 0.65],
            [40, 18, 0.9],
            [46, 12, 1],
            [52, 8, 0.85],
            [58, 14, 0.7],
            [64, 20, 0.9],
            [70, 10, 0.55],
          ],
          -1.5,
          3,
          1.5,
          (height) => 15 - height / 2,
        );
      case 12:
        return `<circle cx="44" cy="16" r="6.2" fill="${accent}" opacity="0.55"/>
          <circle cx="53" cy="12.5" r="8.2" fill="${accent}" opacity="0.24"/>`;
      case 13:
      case 14:
        return [0, 1, 2, 3, 4, 5, 6, 7]
          .map((idx) => {
            const x = 20 + idx * 8;
            const y = 15 + Math.sin(idx * 1.1) * 5.5;
            return `<circle cx="${x}" cy="${y.toFixed(2)}" r="${(1.4 + (idx % 2) * 0.6).toFixed(2)}" fill="${accent}" opacity="${0.55 + (idx % 3) * 0.15}"/>`;
          })
          .join('');
      case 15:
        return `<circle cx="48" cy="15" r="2.4" fill="${accent}"/>
          <rect x="48" y="13.6" width="15" height="2.8" rx="1.4" fill="${accent}" opacity="0.75"/>
          <rect x="33" y="13.6" width="15" height="2.8" rx="1.4" fill="${accent}" opacity="0.75"/>
          <rect x="46.6" y="15" width="2.8" height="12" rx="1.4" fill="${accent}" opacity="0.75"/>
          <rect x="46.6" y="3" width="2.8" height="12" rx="1.4" fill="${accent}" opacity="0.75"/>`;
      case 16:
        return barsSvg(
          [
            [32, 18, 0.95],
            [41, 14, 0.8],
            [50, 10, 0.6],
            [59, 7, 0.42],
            [68, 4, 0.28],
          ],
          0,
          4.2,
          2,
          (height) => 22 - height,
        );
      case 17:
        return `<circle cx="48" cy="8" r="4.4" fill="${accent}" opacity="0.5"/>
          <circle cx="59" cy="15" r="4.4" fill="${accent}" opacity="0.5"/>
          <circle cx="48" cy="22" r="4.4" fill="${accent}" opacity="0.5"/>
          <circle cx="37" cy="15" r="4.4" fill="${accent}" opacity="0.5"/>
          <circle cx="48" cy="15" r="2.8" fill="${accent}"/>`;
      default:
        return `<circle cx="48" cy="15" r="5" fill="${accent}" opacity="0.7"/>`;
    }
  })();
  return `<svg viewBox="0 0 96 30" width="96" height="30" role="presentation" focusable="false">${body}</svg>`;
}

function customActive(perf: PerformanceInfo | null, model: ModelSpec): boolean {
  if (!perf) return false;
  return perf.isCustom || perf.effectMode === model.customLightMode;
}

function summaryLine(state: UiState): string {
  const model = state.model.model;
  const perf = state.snapshot.performance;
  const activeMode = perf?.effectMode ?? 15;
  const isCustom = customActive(perf, model);
  const caps = lightingCapabilities(model, activeMode);
  const name = perf?.effectName ?? effectLabel(activeMode, model, perf?.lightType ?? 0);
  const brightness = formatBrightnessCompact(
    model,
    perf?.brightness ?? (model.usesDiscreteBrightness ? 9 : 50),
  );
  const synced = perf !== null;
  let text: string;
  if (isCustom) {
    text = `${name} · Brightness ${brightness} · Key colors`;
  } else if (caps.multicolor) {
    text = `${name} · Brightness ${brightness} · ${
      perf?.lightingMulticolor ? 'Multi-color' : 'Single color'
    }`;
  } else if (activeMode === 0) {
    text = 'Off · lights are off';
  } else {
    text = `${name} · Brightness ${brightness} · Built-in colors`;
  }
  return `<div class="effect-summary"><span class="dot ${synced ? 'accent' : 'muted'}"></span><span>${escapeHtml(text)}</span></div>`;
}

function swatchContents(swatch: Swatch): string {
  return `<span class="swatch-dot" style="background:${swatch.hex}"></span>
    <span>${escapeHtml(swatch.label)}</span>`;
}

function swatchButton(swatch: Swatch, active: boolean, action: string): string {
  return `<button type="button" class="swatch-button${active ? ' selected' : ''}" data-action="${action}" data-brush="${escapeAttr(swatch.hex)}" aria-pressed="${active}">
    ${swatchContents(swatch)}
  </button>`;
}

function staticSwatch(swatch: Swatch, active: boolean): string {
  return `<span class="swatch-button is-static${active ? ' selected' : ''}" aria-pressed="${active}">
    ${swatchContents(swatch)}
  </span>`;
}

function brightnessCard(state: UiState): string {
  const model = state.model.model;
  const perf = state.snapshot.performance;
  const activeMode = perf?.effectMode ?? 15;
  const discrete = model.usesDiscreteBrightness;
  const activeBrightness = perf?.brightness ?? (discrete ? 9 : 50);
  const presets = brightnessPresets(model);
  return card(
    `${cardHeader(
      'Brightness',
      discrete ? 'Brightness level (1–9)' : 'Brightness level (0–100%)',
      statusChip(formatBrightness(model, activeBrightness), 'accent'),
    )}
    <div class="pill-row">
      ${presets
        .map((level) => staticPill(discrete ? String(level) : `${level}%`, activeBrightness === level))
        .join('')}
    </div>
    ${
      activeMode === 0
        ? '<div class="small-note">The lights are off. Brightness applies once a lighting effect is on.</div>'
        : ''
    }`,
  );
}

function motionCard(state: UiState): string {
  const model = state.model.model;
  const perf = state.snapshot.performance;
  const activeMode = perf?.effectMode ?? 15;
  const caps = lightingCapabilities(model, activeMode);
  const activeSpeed = perf?.lightingSpeed ?? 2;
  const activeMulti = perf?.lightingMulticolor === true;
  const isCustom = customActive(perf, model);
  const hint =
    caps.speed && caps.multicolor
      ? 'How fast the effect moves and whether it uses one color or many'
      : 'How fast the effect moves and how it is colored';
  const speedHtml = caps.speed
    ? `<div class="pill-row">${[0, 1, 2, 3, 4]
        .map((speed) => staticPill(String(speed + 1), activeSpeed === speed))
        .join('')}</div>`
    : '<div class="info-row">No speed control for this effect.</div>';
  const colorHtml = caps.multicolor
    ? `<div class="pill-row">
        ${staticPill('Single color', !activeMulti)}
        ${staticPill('Multi-color', activeMulti)}
      </div>`
    : `<div class="info-row">${
        isCustom
          ? 'Set individual key colors in Key colors below.'
          : 'Colors are fixed for this effect.'
      }</div>`;
  return card(
    `${cardHeader('Effect speed & color', hint)}
    <div class="field-block">${sectionLabel('SPEED')}${speedHtml}</div>
    <div class="field-block">${sectionLabel('COLOR STYLE')}${colorHtml}</div>`,
  );
}

function effectColorCard(state: UiState): string {
  const model = state.model.model;
  const perf = state.snapshot.performance;
  const activeMode = perf?.effectMode ?? 15;
  const activeMulti = perf?.lightingMulticolor === true;
  const activeHex = state.snapshot.lightingColors.find((color) => color.mode === activeMode)?.hex;
  return card(
    `${cardHeader(
      'Effect color',
      'Pick the color for this effect.',
      statusChip(activeMulti ? 'Multi-color' : 'Single color', activeMulti ? 'muted' : 'accent'),
    )}
    <div class="swatch-row">
      ${EFFECT_SWATCHES.map((swatch) =>
        staticSwatch(swatch, !activeMulti && activeHex === swatch.hex),
      ).join('')}
    </div>`,
  );
}

function perKeyRgbCard(state: UiState): string {
  const model = state.model.model;
  const perf = state.snapshot.performance;
  const isCustom = customActive(perf, model);
  const selectedLabel =
    model.layout.find((key) => key.slot === state.selectedLedSlot)?.label ??
    'Selected key';
  const ledSlot = Math.max(0, Math.min(model.ledCount - 1, state.selectedLedSlot));
  const layer = state.snapshot.keyLayers[state.selectedLayer] ?? null;
  const keyboard = renderKeyboard({
    model,
    layerIndex: state.selectedLayer,
    layer,
    mode: 'rgb',
    selectedSlot: ledSlot,
    leds: state.snapshot.rgb?.leds ?? null,
  });

  return card(
    `${cardHeader(
      'Key colors',
      'Pick a color, then click a key to preview it',
      statusChip(`Selected: ${selectedLabel}`, 'accent'),
    )}
    ${
      !isCustom
        ? `<div class="soft-line"><span class="dot accent"></span><span>In the desktop app, coloring a key turns on the Custom key colors effect.</span></div>`
        : ''
    }
    <div class="field-block">
      ${sectionLabel('COLOR')}
      <div class="swatch-row">
        ${BRUSHES.map((swatch) => swatchButton(swatch, state.rgbBrush === swatch.hex, 'select-brush')).join('')}
      </div>
    </div>
    ${hairline()}
    <div class="actions-row">
      ${staticButton('Color on click · Off', 'secondary')}
      ${staticButton(`Color ${selectedLabel}`, 'primary')}
      ${staticButton('Color all keys', 'secondary')}
      ${staticButton('Clear all', 'danger')}
    </div>
    <div class="actions-row">
      ${sectionLabel('MOVE BETWEEN KEYS')}
      ${button('Previous key', 'led-prev', 'secondary')}
      ${statusChip(selectedLabel, 'accent')}
      ${button('Next key', 'led-next', 'secondary')}
    </div>
    ${notice(
      'Click a key to see its light color, or use Previous key / Next key. Coloring and clearing keys are only available in the desktop app; choosing a color here only changes the preview highlight.',
      'muted',
    )}
    <div class="keyboard-scroll center">${keyboard}</div>`,
  );
}

export function renderLighting(state: UiState): string {
  const model: ModelSpec = state.model.model;
  const perf = state.snapshot.performance;
  const activeMode = perf?.effectMode ?? 15;
  const isCustom = customActive(perf, model);
  const caps = lightingCapabilities(model, activeMode);
  const modes = effectModes(model);
  const canSwitch = Boolean(
    state.device &&
      state.connection === 'connected' &&
      state.rawPerformance &&
      perf &&
      !state.lightingSwitching,
  );
  const tiles = modes
    .map((mode) => {
      const selected = isCustom ? mode === model.customLightMode : mode === activeMode;
      const label = effectLabel(mode, model);
      const ariaLabel = `${label}${selected ? ' (current effect)' : ''}`;
      return `<button type="button" class="effect-tile${selected ? ' selected' : ''}" data-action="set-light-mode" data-mode="${mode}" aria-label="${escapeAttr(ariaLabel)}" aria-pressed="${selected}"${canSwitch ? '' : ' disabled'}>
        <div class="effect-stage">${effectPreview(mode, model.customLightMode)}</div>
        <div class="effect-label">${escapeHtml(label)}</div>
        ${selected ? '<span class="effect-check" aria-hidden="true"></span>' : ''}
      </button>`;
    })
    .join('');

  const lastTest = state.lastLightingModeTest;
  const lastTestNote = lastTest
    ? (() => {
        const from = effectLabel(lastTest.fromMode, model, lastTest.fromLightType);
        const to = effectLabel(lastTest.toMode, model, lastTest.toLightType);
        if (lastTest.answer === 'yes') {
          return notice(`Last effect check: ${from} → ${to} — you confirmed it visibly changed.`, 'green');
        }
        if (lastTest.answer === 'no') {
          return notice(
            lastTest.restoreVerified
              ? `Last effect check: ${from} → ${to} — didn't visibly change; ${from} was restored and confirmed.`
              : `Last effect check: ${from} → ${to} — didn't visibly change; restore could not be confirmed.`,
            'amber',
          );
        }
        return notice(
          lastTest.restoreVerified
            ? `Last effect check: ${from} → ${to} — couldn't finish; ${from} was restored and confirmed.`
            : `Last effect check: ${from} → ${to} — couldn't finish.`,
          'amber',
        );
      })()
    : '';

  const modeHint = state.lightingSwitching
    ? 'Switching lighting effect and checking readback…'
    : canSwitch
      ? "Click an effect to switch it on your keyboard. We'll ask if it visibly changed."
      : 'Connect and read your keyboard to switch lighting effects.';

  const switchNotice =
    canSwitch && !model.verified
      ? notice(
          `${model.displayName} has not been tested on real hardware yet. If an effect doesn't look right, answer No in the popup and we'll restore your previous effect.`,
          'amber',
        )
      : '';

  const effectCard = card(
    `${cardHeader('Lighting effect', modeHint, summaryLine(state))}
    ${switchNotice}
    ${lastTestNote}
    <div class="effect-grid">${tiles}</div>`,
  );

  const rgbCard = perKeyRgbCard(state);
  const colorCard = caps.color ? effectColorCard(state) : '';

  return `${effectCard}<div class="two-col">${brightnessCard(state)}${motionCard(state)}</div>${colorCard}${rgbCard}`;
}
