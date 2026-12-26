import {
  describeKeyBinding,
  type KeyLayerInfo,
} from '../../lib/models';
import { renderKeyboard } from '../keyboard';
import {
  card,
  cardHeader,
  escapeHtml,
  hairline,
  notice,
  sectionLabel,
  staticButton,
  staticPill,
  statusChip,
} from '../components';
import { activeLayer, selectedPhysicalKey } from '../selectors';
import type { UiState } from '../types';

const LAYER_TABS = [
  { index: 0, main: 'Default', sub: 'Base', label: 'Default keys' },
  { index: 1, main: 'Fn', sub: 'Function', label: 'Fn keys' },
  { index: 2, main: 'Fn2', sub: 'Second Fn', label: 'Fn2 keys' },
] as const;

export function layerName(layer: number): string {
  return LAYER_TABS[layer]?.label ?? `Keys ${layer + 1}`;
}

function layerTabs(state: UiState): string {
  return LAYER_TABS.map(
    (entry) => `<button type="button" class="layer-segment${state.selectedLayer === entry.index ? ' active' : ''}" data-action="select-layer" data-layer="${entry.index}" aria-pressed="${state.selectedLayer === entry.index}">
      <span class="seg-main">${entry.main}</span>
      <span class="seg-sub">${entry.sub}</span>
    </button>`,
  ).join('');
}

function recordFor(layer: KeyLayerInfo | null, slot: number): Uint8Array | null {
  if (!layer) return null;
  const start = slot * 4;
  if (start + 4 > layer.bytes.length) return null;
  return layer.bytes.slice(start, start + 4);
}

function legendRow(color: string, border: string, label: string): string {
  return `<div class="legend-row"><span class="legend-swatch" style="background:${color};border-color:${border}"></span><span>${escapeHtml(label)}</span></div>`;
}

export function renderKeys(state: UiState): string {
  const model = state.model.model;
  const layerInfo = activeLayer(state);
  const selected = selectedPhysicalKey(state);
  const selectedSlot = selected?.slot ?? state.selectedKeySlot;
  const layer = state.selectedLayer;
  const record = selected ? recordFor(layerInfo, selected.slot) : null;
  const desc = record && record.length === 4 ? describeKeyBinding(record) : null;

  const toolbar = card(
    `<div class="toolbar-row">
      <div class="toolbar-group">
        <div class="section-label">KEY GROUPS</div>
        <div class="layer-segments" role="group" aria-label="Key group">${layerTabs(state)}</div>
      </div>
      <div class="toolbar-group right">
        <div class="section-label-inline"><span>MODIFIER KEYS</span><span class="layer-meta">${escapeHtml(layerName(layer))}</span></div>
        <div class="actions-row">
          <span class="pill pill-dark is-static${layer === 0 ? ' selected' : ''}" aria-pressed="${layer === 0}">Mac: Cmd / Option</span>
          ${staticPill('Windows: Win / Alt', false)}
          ${staticButton('Restore defaults', 'secondary')}
        </div>
      </div>
    </div>`,
  );

  const keyboard = card(
    `${cardHeader(
      `${model.displayName} layout`,
      'Click a key to see what it does',
    )}
    <div class="keyboard-scroll" aria-label="Keyboard preview">
      ${renderKeyboard({
        model,
        layerIndex: layer,
        layer: layerInfo,
        mode: 'keymap',
        selectedSlot,
      })}
    </div>`,
  );

  const selectedCard = card(
    `<div class="inspector-head">
      ${sectionLabel('SELECTED KEY')}
      ${statusChip(layerName(layer), 'muted')}
    </div>
    <div class="key-name-big">${escapeHtml(selected?.label ?? '—')}</div>
    <div class="binding-box">
      <div class="binding-eyebrow">WHAT THIS KEY DOES</div>
      <div class="binding-value">${escapeHtml(desc ? desc.label : layerInfo ? 'No action' : 'Not read yet')}</div>
      <div class="binding-detail">${escapeHtml(
        desc
          ? desc.detail
          : layerInfo
            ? 'Nothing is assigned to this key here.'
            : 'Choose Read keyboard to see what your keys do.',
      )}</div>
    </div>
    <div class="inspector-meta">
      <span>${escapeHtml(layerName(layer))}</span>
      ${
        layerInfo
          ? `<span>·</span><span>${
              layerInfo.populated === 0
                ? 'No keys have an action here yet'
                : `${layerInfo.populated} ${layerInfo.populated === 1 ? 'key has' : 'keys have'} an action here`
            }</span>`
          : ''
      }
    </div>
    <div class="legend">
      ${sectionLabel('LEGEND')}
      ${legendRow('var(--accent-surface)', 'var(--accent)', 'Selected key')}
      ${legendRow('var(--keycap-bg)', 'var(--accent-bright)', 'Changed key')}
      ${legendRow('var(--keycap-bg)', 'var(--green)', 'Macro key')}
    </div>`,
    'selected-card',
  );

  const chooser = card(
    `<div class="chooser-head">
      <div class="chooser-heading">
        <div class="card-title">Change what ${escapeHtml(selected?.label ?? 'this key')} does</div>
        <div class="card-hint">Changing key actions is only available in the desktop app.</div>
      </div>
      ${statusChip(layerName(layer), 'muted')}
    </div>
    <div class="pill-wrap" aria-label="Action types (preview only)">
      ${['Basic Keys', 'Shortcuts', 'Media & System', 'Mouse', 'Macros', 'Special']
        .map((label, index) => staticPill(label, index === 0))
        .join('')}
    </div>
    ${hairline()}
    ${notice(
      'This browser page only looks at your keyboard. To change what keys do, use the desktop app.',
      'muted',
    )}`,
    'chooser-card',
  );

  return `${toolbar}${keyboard}<div class="inspector-row">${selectedCard}${chooser}</div>`;
}
