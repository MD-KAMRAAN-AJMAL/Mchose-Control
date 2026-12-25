export type Tone = 'green' | 'amber' | 'red' | 'accent' | 'muted';

export function escapeHtml(value: string): string {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;');
}

export function escapeAttr(value: string): string {
  return escapeHtml(value);
}

export function card(body: string, extraClass = ''): string {
  return `<section class="card${extraClass ? ` ${extraClass}` : ''}">${body}</section>`;
}

export function surface(body: string, extraClass = ''): string {
  return `<div class="surface${extraClass ? ` ${extraClass}` : ''}">${body}</div>`;
}

export function cardHeader(title: string, hint: string, rightHtml = ''): string {
  return `<div class="card-header">
    <div class="card-heading">
      <div class="card-title">${escapeHtml(title)}</div>
      ${hint ? `<div class="card-hint">${escapeHtml(hint)}</div>` : ''}
    </div>
    ${rightHtml ? `<div class="card-header-right">${rightHtml}</div>` : ''}
  </div>`;
}

export function sectionLabel(text: string): string {
  return `<div class="section-label">${escapeHtml(text)}</div>`;
}

export function statusChip(label: string, tone: Tone = 'muted'): string {
  return `<span class="chip chip-${tone}">${escapeHtml(label)}</span>`;
}

export function notice(text: string, tone: Tone = 'amber'): string {
  return `<div class="notice notice-${tone}" role="note">${escapeHtml(text)}</div>`;
}

export function hairline(): string {
  return '<div class="hairline" aria-hidden="true"></div>';
}

export function pillSpan(label: string, selected = false): string {
  return `<span class="pill${selected ? ' selected' : ''}">${escapeHtml(label)}</span>`;
}

export function pillButton(
  label: string,
  action: string,
  attrs: string,
  selected = false,
  extraClass = '',
): string {
  return `<button type="button" class="pill pill-button${selected ? ' selected' : ''}${extraClass ? ` ${extraClass}` : ''}" data-action="${escapeAttr(action)}" ${attrs} aria-pressed="${selected}">${escapeHtml(label)}</button>`;
}

export function button(
  label: string,
  action: string,
  variant: 'primary' | 'secondary' | 'danger' | 'ghost' = 'secondary',
  attrs = '',
  disabled = false,
): string {
  return `<button type="button" class="btn btn-${variant}" data-action="${escapeAttr(action)}" ${attrs}${disabled ? ' disabled' : ''}>${escapeHtml(label)}</button>`;
}

export function staticButton(
  label: string,
  variant: 'primary' | 'secondary' | 'danger' = 'secondary',
  title = 'Read-only browser diagnostics — keyboard settings cannot be changed here.',
): string {
  return `<span class="btn btn-${variant} is-static" role="button" aria-disabled="true" title="${escapeAttr(title)}">${escapeHtml(label)}</span>`;
}

export function staticPill(label: string, selected = false): string {
  return `<span class="pill is-static${selected ? ' selected' : ''}" aria-pressed="${selected}">${escapeHtml(label)}</span>`;
}

export function navButton(label: string, page: string, variant: 'primary' | 'secondary' = 'secondary'): string {
  return button(label, 'navigate', variant, `data-page="${escapeAttr(page)}"`);
}

export function statCard(label: string, value: string, detail: string, dotColor: string): string {
  return `<div class="surface stat-card">
    <div class="stat-label"><span class="dot" style="background:${dotColor}"></span><span>${escapeHtml(label)}</span></div>
    <div class="stat-value">${escapeHtml(value)}</div>
    <div class="stat-detail">${escapeHtml(detail)}</div>
  </div>`;
}

export function emptyStateCard(iconHtml: string, title: string, hint: string, extra = ''): string {
  return `<div class="surface empty-state">
    <div class="empty-icon" aria-hidden="true">${iconHtml}</div>
    <div class="empty-title">${escapeHtml(title)}</div>
    <div class="empty-hint">${escapeHtml(hint)}</div>
    ${extra}
  </div>`;
}

export function formatBytes(value: number | null): string {
  if (value === null || !Number.isFinite(value)) return '—';
  return `${value} B`;
}

export function probeLabel(id: string): string {
  switch (id) {
    case 'signature':
      return 'Model signature';
    case 'battery':
      return 'Battery';
    case 'performance':
      return 'Performance';
    case 'lightingColors':
      return 'Lighting colors';
    case 'keyLayer0':
      return 'Key layer 0 · Default';
    case 'keyLayer1':
      return 'Key layer 1 · Fn';
    case 'keyLayer2':
      return 'Key layer 2 · Fn2';
    case 'rgb':
      return 'Per-key RGB';
    case 'macro':
      return 'Macro table';
    default:
      return id;
  }
}
