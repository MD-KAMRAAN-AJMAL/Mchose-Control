import {
  card,
  cardHeader,
  emptyStateCard,
  staticButton,
  statusChip,
} from '../components';
import type { UiState } from '../types';

export function renderProfiles(state: UiState): string {
  void state;
  const icon = `<span class="bar" style="width:20px"></span>
    <span class="bar" style="width:24px"></span>
    <span class="bar short" style="width:16px"></span>`;

  const head = card(
    `<div class="profiles-head">
      <div class="profiles-head-copy">
        <div class="card-title">Saved profiles</div>
        <div class="card-hint">Saved on this computer. Apply writes a profile to the keyboard.</div>
      </div>
      <div class="profiles-head-actions">
        ${statusChip('0 profiles', 'muted')}
        ${staticButton('Save current keyboard state', 'primary')}
      </div>
    </div>`,
  );

  const empty = emptyStateCard(
    icon,
    'No profiles saved yet',
    'Sync the keyboard, then save the current state as a profile.',
  );

  return `${head}${empty}`;
}
