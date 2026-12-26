import { endpointHost } from '../lib/share';
import { repositoryUrl } from './assets';
import { button, escapeHtml, statusChip } from './components';

export type ModalId = 'unsupported' | 'privacy';
export type SharingChoice = 'manual' | 'off';

export interface PrivacyPrefs {
  choice: SharingChoice;
  acknowledged: boolean;
}

export interface PrefsStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export const PRIVACY_PREFS_KEY = 'mchose-control.webhid.privacy.v1';

export function defaultPrivacyPrefs(): PrivacyPrefs {
  // Default is privacy-safe: no automatic sharing, and manual sharing still
  // requires ticking consent and pressing Share report.
  return { choice: 'manual', acknowledged: false };
}

export function parsePrivacyPrefs(raw: string | null): PrivacyPrefs {
  if (!raw) return defaultPrivacyPrefs();
  try {
    const parsed = JSON.parse(raw) as Partial<PrivacyPrefs> | null;
    if (
      parsed &&
      (parsed.choice === 'manual' || parsed.choice === 'off') &&
      typeof parsed.acknowledged === 'boolean'
    ) {
      return { choice: parsed.choice, acknowledged: parsed.acknowledged };
    }
  } catch {
    // Ignore corrupt or blocked storage and fall back to safe defaults.
  }
  return defaultPrivacyPrefs();
}

export function safeLocalStorage(): PrefsStorage | null {
  try {
    if (typeof window === 'undefined') return null;
    return window.localStorage;
  } catch {
    return null;
  }
}

export function readPrivacyPrefs(
  storage: PrefsStorage | null | undefined = safeLocalStorage(),
): PrivacyPrefs {
  if (!storage) return defaultPrivacyPrefs();
  try {
    return parsePrivacyPrefs(storage.getItem(PRIVACY_PREFS_KEY));
  } catch {
    return defaultPrivacyPrefs();
  }
}

export function writePrivacyPrefs(
  prefs: PrivacyPrefs,
  storage: PrefsStorage | null | undefined = safeLocalStorage(),
): void {
  if (!storage) return;
  try {
    storage.setItem(PRIVACY_PREFS_KEY, JSON.stringify(prefs));
  } catch {
    // Private browsing or blocked storage: choice still applies for this tab.
  }
}

/** Which dialog, if any, should be shown when the page first loads. */
export function initialModal(
  webHidUnavailable: string | null,
  prefs: PrivacyPrefs,
): ModalId | null {
  if (webHidUnavailable) return 'unsupported';
  if (!prefs.acknowledged) return 'privacy';
  return null;
}

/** After closing the browser-support dialog, queue the privacy choice if unseen. */
export function modalAfterUnsupported(prefs: PrivacyPrefs): ModalId | null {
  return prefs.acknowledged ? null : 'privacy';
}

function modalShell(id: ModalId, label: string, body: string): string {
  return `<div class="modal-backdrop" data-modal-backdrop="${id}">
    <section class="modal" role="dialog" aria-modal="true" aria-labelledby="${id}-modal-title" aria-describedby="${id}-modal-desc" tabindex="-1">
      <button type="button" class="modal-close" data-action="dismiss-modal" aria-label="Close dialog">&times;</button>
      <div class="modal-eyebrow">${escapeHtml(label)}</div>
      ${body}
    </section>
  </div>`;
}

export function renderUnsupportedModal(reason: string): string {
  const insecureContext = reason.toLowerCase().includes('secure context');
  const title = insecureContext
    ? 'Open this page securely to connect'
    : "This browser can't read your keyboard";
  const description = insecureContext
    ? 'WebHID only works in a secure context. Open this site over HTTPS or from localhost, then try again.'
    : 'Connecting to a MCHOSE keyboard through the browser requires WebHID. Zen, Firefox, and Safari do not support it, so no wired or 2.4 GHz device can appear here.';
  const calloutTitle = insecureContext ? 'Use https:// or localhost' : 'Open this page in a supported browser';
  const calloutText = insecureContext
    ? 'Use a secure address such as http://localhost:5173 during local development, or the HTTPS deployment URL.'
    : 'Use desktop Google Chrome, Microsoft Edge, or Opera on this computer, then choose Connect keyboard. Your read-only preview still works in this tab.';

  return modalShell(
    'unsupported',
    'Browser not supported',
    `<h2 class="modal-title" id="unsupported-modal-title">${escapeHtml(title)}</h2>
    <p class="modal-desc" id="unsupported-modal-desc">${escapeHtml(description)}</p>
    <div class="modal-callout modal-callout-accent">
      <div class="modal-callout-title">${escapeHtml(calloutTitle)}</div>
      <div class="modal-callout-text">${escapeHtml(calloutText)}</div>
    </div>
    <div class="modal-actions">
      ${button('Continue in read-only preview', 'dismiss-modal', 'primary')}
    </div>
    <div class="modal-fineprint">
      <span>Technical detail: ${escapeHtml(reason)}</span>
    </div>`,
  );
}

export function renderPrivacyModal(options: {
  choice: SharingChoice;
  acknowledged: boolean;
  endpoint: string | null;
}): string {
  const { choice, acknowledged, endpoint } = options;
  const configured = endpoint !== null && endpoint.length > 0;
  const host = configured ? endpointHost(endpoint) : '';
  const choiceChip =
    choice === 'off'
      ? statusChip('Sharing is off', 'muted')
      : statusChip('Manual sharing only', 'accent');

  let currentChoice: string;
  if (!acknowledged) {
    currentChoice = 'No choice saved yet — nothing is shared automatically.';
  } else if (choice === 'off') {
    currentChoice = 'Current choice: sharing is off on this browser.';
  } else {
    currentChoice = 'Current choice: manual sharing only. Nothing is sent without your consent.';
  }

  const collectorCopy = configured
    ? `This deployment can send a report to <strong>${escapeHtml(host)}</strong>, but only when you tick the consent box and press Share report. The collector sees your IP address briefly for rate limiting and stores only a salted hash; server logs may still record IP addresses.`
    : 'This deployment has no collector configured, so reports stay in this browser tab. There is nowhere for your data to go.';

  const collectorTitle = configured ? 'Optional collector' : 'Local-only right now';

  return modalShell(
    'privacy',
    'Privacy & data',
    `<div class="modal-heading-row">
      <h2 class="modal-title" id="privacy-modal-title">Your keyboard data stays yours</h2>
      ${choiceChip}
    </div>
    <p class="modal-desc" id="privacy-modal-desc">No account, no ads, no tracking, and no automatic uploads. Here is exactly how this tool handles your data — and you can switch sharing off completely below.</p>
    <div class="modal-callout modal-callout-accent">
      <div class="modal-callout-title">Strictly read-only browser tool</div>
      <div class="modal-callout-text">Nothing on your keyboard can be changed from this page. You can inspect keys, lighting, macros, and settings, but remapping and edits are disabled here — use the desktop app to change them.</div>
    </div>
    <div class="modal-points">
      <div class="modal-point">
        <span class="modal-point-dot green" aria-hidden="true"></span>
        <div>
          <div class="modal-point-title">Read only when you ask</div>
          <div class="modal-point-text">Keyboard status is read only after you click Connect and Sync. Opening this page reads nothing from your device.</div>
        </div>
      </div>
      <div class="modal-point">
        <span class="modal-point-dot muted" aria-hidden="true"></span>
        <div>
          <div class="modal-point-title">Never collected</div>
          <div class="modal-point-text">Keystrokes, serial numbers, macro names or sequences, and raw data dumps are never collected or shared.</div>
        </div>
      </div>
      <div class="modal-point">
        <span class="modal-point-dot accent" aria-hidden="true"></span>
        <div>
          <div class="modal-point-title">Shared only with your consent</div>
          <div class="modal-point-text">A small JSON diagnostic summary is sent only if you tick the consent box and press Share report. Choosing “Don't share my data” disables that completely.</div>
        </div>
      </div>
    </div>
    <div class="modal-callout ${configured ? 'modal-callout-muted' : 'modal-callout-green'}">
      <div class="modal-callout-title">${escapeHtml(collectorTitle)}</div>
      <div class="modal-callout-text">${collectorCopy}</div>
    </div>
    <div class="modal-actions modal-actions-choice">
      ${button("Don't share my data", 'privacy-choice', 'primary', 'data-choice="off"')}
      ${button('Allow manual sharing', 'privacy-choice', 'secondary', 'data-choice="manual"')}
    </div>
    <div class="modal-fineprint">
      <span>${escapeHtml(currentChoice)}</span>
      <span>Change this anytime from <strong>Privacy &amp; data</strong> in the footer. The request and collector code is <a class="link" href="${escapeHtml(repositoryUrl())}" target="_blank" rel="noopener noreferrer">open source</a>.</span>
      <button type="button" class="link-button" data-action="privacy-details">See exactly what a report contains</button>
    </div>`,
  );
}
