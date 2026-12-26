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
        <div class="card-hint">Saved on this computer. In the desktop app, applying a profile changes your keyboard settings.</div>
      </div>
      <div class="profiles-head-actions">
        ${statusChip('0 profiles', 'muted')}
        ${staticButton('Save current setup', 'primary')}
      </div>
    </div>`,
  );

  const empty = emptyStateCard(
    icon,
    'No saved profiles yet',
    'Read your keyboard, then save its current settings as a profile. Saving profiles is only available in the desktop app.',
  );

  return `${head}${empty}`;
}
