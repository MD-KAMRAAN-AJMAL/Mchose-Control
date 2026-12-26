import { repositoryUrl } from './assets';
import { button, escapeHtml, statusChip } from './components';
import type { PendingLightingTest, ShareState } from './types';

export type ModalId = 'unsupported' | 'privacy' | 'lighting-confirm' | 'lighting-share';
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

function modalShell(id: ModalId, label: string, body: string, closable = true): string {
  return `<div class="modal-backdrop" data-modal-backdrop="${id}">
    <section class="modal" role="dialog" aria-modal="true" aria-labelledby="${id}-modal-title" aria-describedby="${id}-modal-desc" tabindex="-1">
      ${closable ? '<button type="button" class="modal-close" data-action="dismiss-modal" aria-label="Close dialog">&times;</button>' : ''}
      <div class="modal-eyebrow">${escapeHtml(label)}</div>
      ${body}
    </section>
  </div>`;
}

export function renderUnsupportedModal(reason: string): string {
  const insecureContext = reason.toLowerCase().includes('secure');
  const title = insecureContext
    ? 'Open this page securely to connect'
    : "This browser can't read your keyboard";
  const description = insecureContext
    ? 'Your browser only allows keyboard access on a secure page. Open this site over HTTPS or from localhost, then try again.'
    : "This browser can't connect to a MCHOSE keyboard. Firefox, Safari, and Zen don't let web pages talk to keyboards, so this page can't read yours there.";
  const calloutTitle = insecureContext ? 'Use a secure address' : 'Open this page in a supported browser';
  const calloutText = insecureContext
    ? 'Open the page over HTTPS, or use a local address such as localhost while testing.'
    : 'Use desktop Google Chrome, Microsoft Edge, or Opera, then choose Connect keyboard. You can still look around the preview in this tab.';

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
  const choiceChip =
    choice === 'off'
      ? statusChip('Sharing is off', 'muted')
      : statusChip('Manual sharing only', 'accent');

  let currentChoice: string;
  if (!acknowledged) {
    currentChoice = 'No choice saved yet. Nothing is shared automatically.';
  } else if (choice === 'off') {
    currentChoice = 'Current choice: sharing is off in this browser.';
  } else {
    currentChoice = 'Current choice: manual sharing only. Nothing is sent without your consent.';
  }

  const collectorCopy = configured
    ? "If you choose to share, the report goes to this site's report sharing service only after you tick the box and press Share report. To stop spam, the sharing service briefly sees your internet address and stores only a scrambled one-way code. Its server logs may still record your internet address."
    : "This site doesn't have a sharing service set up, so reports stay in your browser tab. Nothing is sent anywhere.";

  const collectorTitle = configured ? 'Optional sharing' : 'Stays in your browser';

  return modalShell(
    'privacy',
    'Privacy & data',
    `<div class="modal-heading-row">
      <h2 class="modal-title" id="privacy-modal-title">What happens to your data</h2>
      ${choiceChip}
    </div>
    <p class="modal-desc" id="privacy-modal-desc">Nothing is uploaded unless you choose to share it. You can turn sharing off below.</p>
    <div class="modal-callout modal-callout-amber">
      <div class="modal-callout-title">Only lighting effects can be changed here</div>
      <div class="modal-callout-text">Everything else on this page is read-only. To change brightness, colors, keys, or macros, use the desktop app.</div>
    </div>
    <div class="modal-points">
      <div class="modal-point">
        <span class="modal-point-dot green" aria-hidden="true"></span>
        <div>
          <div class="modal-point-title">Reads only when you ask</div>
          <div class="modal-point-text">Nothing is read from your keyboard until you choose Connect keyboard and allow access.</div>
        </div>
      </div>
      <div class="modal-point">
        <span class="modal-point-dot muted" aria-hidden="true"></span>
        <div>
          <div class="modal-point-title">Never collected</div>
          <div class="modal-point-text">Keystrokes, serial numbers, macro names or sequences, and full copies of your keyboard data are never collected or shared.</div>
        </div>
      </div>
      <div class="modal-point">
        <span class="modal-point-dot accent" aria-hidden="true"></span>
        <div>
          <div class="modal-point-title">Sharing is your choice</div>
          <div class="modal-point-text">A small summary (including any Yes/No lighting-effect check you run) is sent only after you press Send report or tick the box and press Share report. Pick “Don't share my data” to turn it off.</div>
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
      <span>You can change this anytime from <strong>Privacy &amp; data</strong> in the footer. The code is <a class="link" href="${escapeHtml(repositoryUrl())}" target="_blank" rel="noopener noreferrer">open source</a>.</span>
      <button type="button" class="link-button" data-action="privacy-details">See exactly what a report contains</button>
    </div>`,
  );
}

export function renderLightingConfirmModal(options: {
  test: PendingLightingTest;
  modelName: string;
  verified: boolean;
}): string {
  const { test, modelName, verified } = options;
  const restoring = test.phase === 'restoring';
  const calloutTone = verified ? 'modal-callout-accent' : 'modal-callout-amber';
  const calloutTitle = restoring
    ? `Restoring ${test.fromLabel}…`
    : verified
      ? `Choose No to restore ${test.fromLabel}`
      : `${modelName} has not been tested on real hardware yet`;
  const calloutText = restoring
    ? 'Writing your previous lighting settings back and checking the keyboard readback.'
    : verified
      ? `If the keys did not change, choose No and we'll restore ${test.fromLabel} and check the readback.`
      : `If the keys didn't change — or looked wrong — choose No and we'll restore ${test.fromLabel} right away.`;

  return modalShell(
    'lighting-confirm',
    'Lighting effect check',
    `<h2 class="modal-title" id="lighting-confirm-modal-title">Did the lighting visibly change?</h2>
    <p class="modal-desc" id="lighting-confirm-modal-desc">Your keyboard confirmed the switch from <strong>${escapeHtml(test.fromLabel)}</strong> to <strong>${escapeHtml(test.toLabel)}</strong>. Look at your keys and tell us what happened.</p>
    <div class="modal-callout ${calloutTone}">
      <div class="modal-callout-title">${escapeHtml(calloutTitle)}</div>
      <div class="modal-callout-text">${escapeHtml(calloutText)}</div>
    </div>
    <div class="modal-actions modal-actions-choice">
      ${button(restoring ? 'Restoring…' : 'No, restore previous', 'lighting-answer', 'secondary', 'data-answer="no"', restoring)}
      ${button('Yes, it changed', 'lighting-answer', 'primary', 'data-answer="yes"', restoring)}
    </div>`,
    false,
  );
}

export function renderLightingShareModal(options: {
  test: PendingLightingTest;
  modelName: string;
  choice: SharingChoice;
  endpoint: string | null;
  shareState: ShareState;
  shareMessage: string;
  shareId: string | null;
}): string {
  const { test, modelName, choice, endpoint, shareState, shareMessage, shareId } = options;
  const answer = test.answer ?? 'error';
  const title =
    answer === 'yes'
      ? `Send this result so we can confirm ${modelName}?`
      : `Send this failed result so we can fix ${modelName}?`;
  const description =
    answer === 'yes'
      ? 'Your keyboard stayed on the new lighting effect. Sharing this result helps confirm it works on real hardware.'
      : answer === 'no'
        ? test.restoreVerified
          ? `We restored ${test.fromLabel} and confirmed the readback. Sharing this result helps us fix lighting support for ${modelName}.`
          : `We tried to restore ${test.fromLabel}, but couldn't confirm the readback. Sharing this result helps us fix lighting support for ${modelName}.`
        : test.restoreVerified
          ? `The lighting switch didn't finish, so we restored ${test.fromLabel} and confirmed the readback.`
          : `The lighting switch didn't finish, and we couldn't confirm that ${test.fromLabel} was restored.`;

  const answerText =
    answer === 'yes'
      ? 'Yes, it changed'
      : answer === 'no'
        ? "No, it didn't change"
        : "Couldn't finish";
  const restoreRow =
    answer !== 'yes'
      ? `<div class="lighting-summary-row">
          <span class="lighting-summary-label">Previous effect</span>
          <span class="lighting-summary-value">${escapeHtml(test.restoreVerified ? 'Restored and confirmed' : 'Restore not confirmed')}</span>
        </div>`
      : '';
  const errorRow = test.error
    ? `<div class="modal-callout modal-callout-amber">
        <div class="modal-callout-title">What happened</div>
        <div class="modal-callout-text">${escapeHtml(test.error)}</div>
      </div>`
    : '';

  const summary = `<div class="lighting-summary">
    <div class="lighting-summary-row">
      <span class="lighting-summary-label">Effect change</span>
      <span class="lighting-summary-value">${escapeHtml(test.fromLabel)} &rarr; ${escapeHtml(test.toLabel)}</span>
    </div>
    <div class="lighting-summary-row">
      <span class="lighting-summary-label">Keyboard readback</span>
      <span class="lighting-summary-value">${test.readbackMatched ? 'Matched' : 'Did not match'}</span>
    </div>
    <div class="lighting-summary-row">
      <span class="lighting-summary-label">Your answer</span>
      <span class="lighting-summary-value">${escapeHtml(answerText)}</span>
    </div>
    ${restoreRow}
  </div>${errorRow}`;

  const chip =
    answer === 'yes'
      ? statusChip('Worked', 'green')
      : answer === 'no'
        ? statusChip("Didn't change", 'amber')
        : statusChip('Failed', 'red');

  if (choice === 'off') {
    return modalShell(
      'lighting-share',
      'Lighting effect check',
      `<div class="modal-heading-row">
        <h2 class="modal-title" id="lighting-share-modal-title">${escapeHtml(title)}</h2>
        ${chip}
      </div>
      <p class="modal-desc" id="lighting-share-modal-desc">${escapeHtml(description)}</p>
      ${summary}
      <div class="modal-callout modal-callout-muted">
        <div class="modal-callout-title">Sharing is off</div>
        <div class="modal-callout-text">You turned sharing off in this browser, so nothing was sent. You can still copy or download the report on the Report page.</div>
      </div>
      <div class="modal-actions">
        ${button('Change privacy choice', 'open-privacy', 'secondary')}
        ${button('Done', 'dismiss-modal', 'primary')}
      </div>`,
    );
  }

  if (!endpoint) {
    return modalShell(
      'lighting-share',
      'Lighting effect check',
      `<div class="modal-heading-row">
        <h2 class="modal-title" id="lighting-share-modal-title">${escapeHtml(title)}</h2>
        ${chip}
      </div>
      <p class="modal-desc" id="lighting-share-modal-desc">${escapeHtml(description)}</p>
      ${summary}
      <div class="modal-callout modal-callout-muted">
        <div class="modal-callout-title">Sharing isn't set up on this site</div>
        <div class="modal-callout-text">Reports stay in your browser. Open the Report page to copy or download this result.</div>
      </div>
      <div class="modal-actions">
        ${button('Open report', 'open-report-from-modal', 'secondary')}
        ${button('Done', 'dismiss-modal', 'primary')}
      </div>`,
    );
  }

  if (shareState === 'success') {
    return modalShell(
      'lighting-share',
      'Lighting effect check',
      `<div class="modal-heading-row">
        <h2 class="modal-title" id="lighting-share-modal-title">Report sent</h2>
        ${statusChip('Sent', 'green')}
      </div>
      <p class="modal-desc" id="lighting-share-modal-desc">${escapeHtml(shareMessage || `Thanks — your report was sent.${shareId ? ` Reference: ${shareId}.` : ''}`)}</p>
      ${summary}
      <div class="modal-actions">
        ${button('Done', 'dismiss-modal', 'primary')}
      </div>`,
    );
  }

  const submitting = shareState === 'submitting';
  const statusCallout =
    shareState === 'error'
      ? `<div class="modal-callout modal-callout-amber">
          <div class="modal-callout-title">Couldn't send the report</div>
          <div class="modal-callout-text">${escapeHtml(shareMessage || 'Please try again, or copy the report from the Report page.')}</div>
        </div>`
      : '';

  return modalShell(
    'lighting-share',
    'Lighting effect check',
    `<div class="modal-heading-row">
      <h2 class="modal-title" id="lighting-share-modal-title">${escapeHtml(title)}</h2>
      ${chip}
    </div>
    <p class="modal-desc" id="lighting-share-modal-desc">${escapeHtml(description)}</p>
    ${summary}
    ${statusCallout}
    <div class="modal-callout modal-callout-muted">
      <div class="modal-callout-title">Nothing is sent unless you press Send report</div>
      <div class="modal-callout-text">This sends the result above plus your browser, connection type, and keyboard check summary to this site's report sharing service. No keystrokes, serial numbers, macro contents, or raw blocks are included. To stop spam, the sharing service briefly sees your internet address and stores only a scrambled one-way code.</div>
    </div>
    <div class="modal-actions">
      ${button('Not now', 'dismiss-modal', 'secondary', '', submitting)}
      ${button(submitting ? 'Sending…' : shareState === 'error' ? 'Try again' : 'Send report', 'send-lighting-report', 'primary', 'id="send-lighting-report-button"', submitting)}
    </div>`,
  );
}
