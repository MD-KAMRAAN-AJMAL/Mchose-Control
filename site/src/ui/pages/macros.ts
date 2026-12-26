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

  let libraryTitle: string;
  let libraryHint: string;
  if (!macro) {
    libraryTitle = 'Macros not read yet';
    libraryHint =
      'Choose Read keyboard to check how many macros are saved on your keyboard. Macro names and key sequences are never shown.';
  } else if (macro.entries === 0) {
    libraryTitle = 'No macros saved';
    libraryHint =
      'Macros stored on your keyboard will be counted here. This preview never shows macro names or key sequences.';
  } else {
    libraryTitle = `${macro.entries} macro${macro.entries === 1 ? '' : 's'} saved on the keyboard`;
    libraryHint =
      'Only the number of saved macros is shown. Macro names, timing, and key sequences stay private.';
  }

  const libraryCard = card(
    `${cardHeader('Macro library', '', staticButton('New macro', 'secondary'))}
    <div class="inline-panel">
      <div class="panel-title strong">${escapeHtml(libraryTitle)}</div>
      <div class="panel-hint">${escapeHtml(libraryHint)}</div>
    </div>`,
  );

  const assignCard = card(
    `${cardHeader(
      'Macro key',
      'See which key runs a macro.',
      statusChip('Preview only', 'muted'),
    )}
    <div class="macro-target-row">
      <div class="macro-target-left">
        <div class="target-key-tile">${escapeHtml(selectedLabel)}</div>
        <div class="target-key-meta">
          <div class="section-label">SELECTED KEY</div>
          <div class="target-key-title">Key ${escapeHtml(selectedLabel)} · ${escapeHtml(layerTitle)}</div>
          <div class="target-key-hint">${
            macro
              ? 'Macro names and key sequences stay private. Only the number saved is shown above.'
              : 'Choose Read keyboard to check your saved macros.'
          }</div>
        </div>
      </div>
      <div class="target-layer">
        ${sectionLabel('SHOW KEYS FOR')}
        <div class="actions-row" role="group" aria-label="Key group">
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
      `This browser preview only shows where macros are used (${layerTitle} selected). To create or assign macros, use the desktop app.`,
      'amber',
    )}`,
  );

  return `${libraryCard}${assignCard}`;
}
