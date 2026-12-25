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
  { index: 0, main: 'Default', sub: 'Base', label: 'Default layer' },
  { index: 1, main: 'Fn', sub: 'Function', label: 'Fn layer' },
  { index: 2, main: 'Fn2', sub: 'Second Fn', label: 'Fn2 layer' },
] as const;

export function layerName(layer: number): string {
  return LAYER_TABS[layer]?.label ?? `Layer ${layer}`;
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
        <div class="section-label">LAYER</div>
        <div class="layer-segments" role="group" aria-label="Key layer">${layerTabs(state)}</div>
      </div>
      <div class="toolbar-group right">
        <div class="section-label-inline"><span>MODIFIER LAYOUT</span><span class="layer-meta">Layer ${layer}</span></div>
        <div class="actions-row">
          <span class="pill pill-dark is-static${layer === 0 ? ' selected' : ''}" aria-pressed="${layer === 0}">Mac Cmd / Option</span>
          ${staticPill('Standard Win / Alt', false)}
          ${staticButton('Restore Defaults', 'secondary')}
        </div>
      </div>
    </div>`,
  );

  const keyboard = card(
    `${cardHeader(
      `${model.displayName} layout`,
      'Click a key to inspect or remap',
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
      ${statusChip(`Slot ${selected?.slot ?? selectedSlot}`, 'muted')}
    </div>
    <div class="key-name-big">${escapeHtml(selected?.label ?? '—')}</div>
    <div class="binding-box">
      <div class="binding-eyebrow">CURRENT BINDING</div>
      <div class="binding-value">${escapeHtml(desc ? desc.label : layerInfo ? 'Unassigned' : 'Not synced')}</div>
      <div class="binding-detail">${escapeHtml(
        desc
          ? `${desc.detail} · Raw ${desc.hex}`
          : layerInfo
            ? 'This slot has no stored binding on the selected layer.'
            : 'Choose Sync Keyboard to read the keyboard key layers.',
      )}</div>
    </div>
    <div class="inspector-meta">
      <span>${escapeHtml(layerName(layer))}</span>
      ${layerInfo ? `<span>·</span><span>${layerInfo.populated} populated of ${layerInfo.totalRecords} records</span>` : ''}
    </div>
    <div class="legend">
      ${sectionLabel('LEGEND')}
      ${legendRow('var(--accent-surface)', 'var(--accent)', 'Selected key')}
      ${legendRow('var(--keycap-bg)', 'var(--accent-bright)', 'Remapped binding')}
      ${legendRow('var(--keycap-bg)', 'var(--green)', 'Macro assignment')}
    </div>`,
    'selected-card',
  );

  const chooser = card(
    `<div class="chooser-head">
      <div class="chooser-heading">
        <div class="card-title">Assign a new action to ${escapeHtml(selected?.label ?? 'key')}</div>
        <div class="card-hint">Changes apply immediately.</div>
      </div>
      ${statusChip(layerName(layer), 'muted')}
    </div>
    <div class="pill-wrap" aria-label="Action categories (preview only)">
      ${['Basic Keys', 'Shortcuts', 'Media & Sys', 'Mouse', 'Macros', 'Special']
        .map((label, index) => staticPill(label, index === 0))
        .join('')}
    </div>
    ${hairline()}
    ${notice(
      'This browser tool is strictly read-only: keys can be inspected layer by layer, but remapping is disabled here. Use the desktop app to change bindings.',
      'muted',
    )}`,
    'chooser-card',
  );

  return `${toolbar}${keyboard}<div class="inspector-row">${selectedCard}${chooser}</div>`;
}
