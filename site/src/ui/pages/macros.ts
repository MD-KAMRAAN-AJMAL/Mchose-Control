import { renderKeyboard } from '../keyboard';
import {
  card,
  cardHeader,
  escapeHtml,
  notice,
  sectionLabel,
  staticButton,
  statusChip,
} from '../components';
import { layerName } from './keys';
import { activeLayer, selectedPhysicalKey } from '../selectors';
import type { UiState } from '../types';

const LAYERS = [
  { index: 0, label: 'Default' },
  { index: 1, label: 'Fn' },
  { index: 2, label: 'Fn2' },
] as const;

export function renderMacros(state: UiState): string {
  const model = state.model.model;
  const macro = state.snapshot.macro;
  const layer = activeLayer(state);
  const selected = selectedPhysicalKey(state);
  const selectedSlot = selected?.slot ?? state.selectedKeySlot;
  const selectedLabel = selected?.label ?? '—';
  const layerTitle = layerName(state.selectedLayer);
  const activeLayerTab = LAYERS.find((entry) => entry.index === state.selectedLayer) ?? LAYERS[0];

  let libraryTitle: string;
  let libraryHint: string;
  if (!macro) {
    libraryTitle = 'No macros read yet';
    libraryHint =
      'Choose Sync Keyboard to count macros stored on the keyboard. Macro names and key sequences are never read into this page.';
  } else if (macro.entries === 0) {
    libraryTitle = 'No macros yet';
    libraryHint =
      'Click + New Macro to add key taps and waits, then assign it to a key.';
  } else {
    libraryTitle = `${macro.entries} macro${macro.entries === 1 ? '' : 's'} stored on the keyboard`;
    libraryHint =
      'Only the number of stored macros is shown. Macro names, timings, and key sequences are intentionally hidden in this read-only tool.';
  }

  const libraryCard = card(
    `${cardHeader('Macro library', '', staticButton('+ New Macro', 'secondary'))}
    <div class="inline-panel">
      <div class="panel-title strong">${escapeHtml(libraryTitle)}</div>
      <div class="panel-hint">${escapeHtml(libraryHint)}</div>
    </div>`,
  );

  const assignCard = card(
    `${cardHeader(
      'Assign to a key',
      'Pick the trigger key, then save to the keyboard.',
      statusChip('Read-only', 'muted'),
    )}
    <div class="macro-target-row">
      <div class="macro-target-left">
        <div class="target-key-tile">${escapeHtml(selectedLabel)}</div>
        <div class="target-key-meta">
          <div class="section-label">TARGET KEY</div>
          <div class="target-key-title">Key '${escapeHtml(selectedLabel)}' · Slot ${String(selectedSlot).padStart(2, '0')} · ${escapeHtml(layerTitle)}</div>
          <div class="target-key-hint">${
            macro
              ? 'Macro names and sequences are hidden in this browser tool. Review the stored macro count above.'
              : 'No macro selected. Create or select one in the library first.'
          }</div>
        </div>
      </div>
      <div class="target-layer">
        ${sectionLabel('TARGET LAYER')}
        <div class="actions-row" role="group" aria-label="Target layer">
          ${LAYERS.map(
            (entry) =>
              `<button type="button" class="pill${entry.index === state.selectedLayer ? ' selected' : ''}" data-action="select-layer" data-layer="${entry.index}" aria-pressed="${entry.index === state.selectedLayer}">${entry.label}</button>`,
          ).join('')}
        </div>
      </div>
    </div>
    <div class="keyboard-scroll center">
      ${renderKeyboard({
        model,
        layerIndex: state.selectedLayer,
        layer,
        mode: 'macro',
        selectedSlot,
      })}
    </div>
    ${notice(
      `Assignment is disabled in this read-only browser tool (${activeLayerTab.label} layer selected for inspection). Use the desktop app to create or assign macros.`,
      'amber',
    )}`,
  );

  return `${libraryCard}${assignCard}`;
}
