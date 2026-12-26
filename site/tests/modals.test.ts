import { describe, expect, it } from 'vitest';
import {
  PRIVACY_PREFS_KEY,
  defaultPrivacyPrefs,
  initialModal,
  modalAfterUnsupported,
  parsePrivacyPrefs,
  readPrivacyPrefs,
  renderLightingConfirmModal,
  renderLightingShareModal,
  renderPrivacyModal,
  renderUnsupportedModal,
  writePrivacyPrefs,
  type PrefsStorage,
} from '../src/ui/modals';
import type { PendingLightingTest } from '../src/ui/types';

function memoryStorage(initial: Record<string, string> = {}): PrefsStorage & {
  data: Record<string, string>;
} {
  const data = { ...initial };
  return {
    data,
    getItem: (key) => (key in data ? data[key]! : null),
    setItem: (key, value) => {
      data[key] = value;
    },
  };
}

describe('privacy preferences', () => {
  it('defaults to manual sharing with no saved acknowledgement', () => {
    expect(defaultPrivacyPrefs()).toEqual({ choice: 'manual', acknowledged: false });
    expect(readPrivacyPrefs(null)).toEqual({ choice: 'manual', acknowledged: false });
    expect(readPrivacyPrefs(memoryStorage())).toEqual({ choice: 'manual', acknowledged: false });
  });

  it('round-trips both choices through storage', () => {
    const storage = memoryStorage();
    writePrivacyPrefs({ choice: 'off', acknowledged: true }, storage);
    expect(storage.data[PRIVACY_PREFS_KEY]).toBe('{"choice":"off","acknowledged":true}');
    expect(readPrivacyPrefs(storage)).toEqual({ choice: 'off', acknowledged: true });

    writePrivacyPrefs({ choice: 'manual', acknowledged: true }, storage);
    expect(readPrivacyPrefs(storage)).toEqual({ choice: 'manual', acknowledged: true });
  });

  it('falls back safely on corrupt or hostile storage', () => {
    expect(parsePrivacyPrefs('not json')).toEqual(defaultPrivacyPrefs());
    expect(parsePrivacyPrefs('{"choice":"auto","acknowledged":true}')).toEqual(defaultPrivacyPrefs());
    expect(parsePrivacyPrefs('{"choice":"off","acknowledged":"yes"}')).toEqual(defaultPrivacyPrefs());
    const throwing: PrefsStorage = {
      getItem: () => {
        throw new Error('blocked');
      },
      setItem: () => {
        throw new Error('blocked');
      },
    };
    expect(readPrivacyPrefs(throwing)).toEqual(defaultPrivacyPrefs());
    expect(() => writePrivacyPrefs({ choice: 'off', acknowledged: true }, throwing)).not.toThrow();
  });
});

describe('modal sequencing', () => {
  it('shows the browser-support dialog first when WebHID is unavailable', () => {
    expect(initialModal('no WebHID', defaultPrivacyPrefs())).toBe('unsupported');
    expect(modalAfterUnsupported(defaultPrivacyPrefs())).toBe('privacy');
    expect(modalAfterUnsupported({ choice: 'off', acknowledged: true })).toBeNull();
  });

  it('shows the privacy dialog once on supported browsers', () => {
    expect(initialModal(null, defaultPrivacyPrefs())).toBe('privacy');
    expect(initialModal(null, { choice: 'manual', acknowledged: true })).toBeNull();
    expect(initialModal(null, { choice: 'off', acknowledged: true })).toBeNull();
  });
});

describe('modal rendering', () => {
  it('explains an unsupported browser clearly without overclaiming support', () => {
    const html = renderUnsupportedModal(
      "This browser can't connect to a keyboard. Use desktop Chrome, Edge, or Opera.",
    );
    expect(html).toContain('Browser not supported');
    expect(html).toContain("This browser can&#39;t read your keyboard");
    expect(html).toContain('This browser can&#39;t connect to a MCHOSE keyboard. Firefox, Safari, and Zen don&#39;t let web pages talk to keyboards');
    expect(html).toContain('Google Chrome, Microsoft Edge, or Opera');
    expect(html).toContain('data-action="dismiss-modal"');
  });

  it('explains the insecure-context case separately', () => {
    const html = renderUnsupportedModal(
      'This page needs a secure connection (HTTPS or localhost) before it can connect to your keyboard.',
    );
    expect(html).toContain('Open this page securely to connect');
    expect(html).toContain('Use a secure address');
  });

  it('renders a human-readable privacy dialog in local-only mode', () => {
    const html = renderPrivacyModal({
      choice: defaultPrivacyPrefs().choice,
      acknowledged: false,
      endpoint: null,
    });
    expect(html).toContain('Privacy &amp; data');
    expect(html).toContain('What happens to your data');
    expect(html).toContain('Only lighting effects can be changed here');
    expect(html).toContain('Everything else on this page is read-only');
    expect(html).toContain('Never collected');
    expect(html).toContain('Keystrokes, serial numbers, macro names or sequences');
    expect(html).toContain('Stays in your browser');
    expect(html).toContain("Don&#39;t share my data");
    expect(html).toContain('Allow manual sharing');
    expect(html).toContain('No choice saved yet');
    expect(html).not.toContain('Current choice: manual sharing only');
    expect(html).not.toContain('This deployment can send a report');

    const accepted = renderPrivacyModal({
      choice: 'manual',
      acknowledged: true,
      endpoint: null,
    });
    expect(accepted).toContain('Current choice: manual sharing only');
    expect(accepted).toContain('Nothing is sent without your consent');
  });

  it('renders current and configured-sharing copy honestly', () => {
    const html = renderPrivacyModal({
      choice: 'off',
      acknowledged: true,
      endpoint: 'https://diag.example.workers.dev',
    });
    expect(html).toContain('Sharing is off');
    expect(html).toContain('Current choice: sharing is off in this browser.');
    expect(html).not.toContain('diag.example.workers.dev');
    expect(html).toContain("this site's report sharing service");
    expect(html).toContain('internet address');
    expect(html).toContain('data-choice="off"');
    expect(html).toContain('data-choice="manual"');
    expect(html).toContain('data-action="privacy-details"');
  });

  it('renders the lighting Yes/No confirmation modal with restore guidance', () => {
    const test: PendingLightingTest = {
      fromMode: 1,
      fromLightType: 0,
      fromLabel: 'Steady',
      toMode: 3,
      toLightType: 0,
      toLabel: 'Rainbow',
      originalPerf: new Uint8Array(128),
      updatedPerf: new Uint8Array(128),
      readbackMatched: true,
      elapsedMs: 320,
      restored: false,
      restoreVerified: false,
      answer: null,
      phase: 'confirm',
    };
    const html = renderLightingConfirmModal({
      test,
      modelName: 'MCHOSE G75 V2',
      verified: false,
    });
    expect(html).toContain('Did the lighting visibly change?');
    expect(html).toContain('Steady');
    expect(html).toContain('Rainbow');
    expect(html).toContain('MCHOSE G75 V2 has not been tested on real hardware yet');
    expect(html).toContain('data-answer="no"');
    expect(html).toContain('data-answer="yes"');
    // A pending write can only end with an explicit Yes or No answer.
    expect(html).not.toContain('data-action="dismiss-modal"');

    const restoring = renderLightingConfirmModal({
      test: { ...test, phase: 'restoring' },
      modelName: 'MCHOSE G75 Pro',
      verified: true,
    });
    expect(restoring).toContain('Restoring…');
    expect(restoring).toMatch(/data-answer="yes"[^>]*disabled/);
  });

  it('renders Option A lighting share modals respecting sharing-off and endpoint state', () => {
    const base: PendingLightingTest = {
      fromMode: 18,
      fromLightType: 1,
      fromLabel: 'Custom key colors',
      toMode: 3,
      toLightType: 0,
      toLabel: 'Rainbow',
      originalPerf: new Uint8Array(128),
      updatedPerf: null,
      readbackMatched: true,
      elapsedMs: 900,
      restored: true,
      restoreVerified: true,
      answer: 'no',
      phase: 'share',
    };
    const configured = renderLightingShareModal({
      test: base,
      modelName: 'MCHOSE G75 V2',
      choice: 'manual',
      endpoint: 'https://diag.example.workers.dev',
      shareState: 'idle',
      shareMessage: '',
      shareId: null,
    });
    expect(configured).toContain('Send this failed result so we can fix MCHOSE G75 V2?');
    expect(configured).toContain('Restored and confirmed');
    expect(configured).toContain('Nothing is sent unless you press Send report');
    expect(configured).toContain('data-action="send-lighting-report"');
    expect(configured).not.toContain('diag.example.workers.dev');

    const restoreFailed = renderLightingShareModal({
      test: { ...base, restored: false, restoreVerified: false, error: 'restore write failed' },
      modelName: 'MCHOSE G75 V2',
      choice: 'manual',
      endpoint: 'https://diag.example.workers.dev',
      shareState: 'idle',
      shareMessage: '',
      shareId: null,
    });
    expect(restoreFailed).toContain('Restore not confirmed');
    expect(restoreFailed).toContain('restore write failed');

    const yesModal = renderLightingShareModal({
      test: { ...base, answer: 'yes', restored: false, restoreVerified: false },
      modelName: 'MCHOSE G75 V2',
      choice: 'manual',
      endpoint: 'https://diag.example.workers.dev',
      shareState: 'idle',
      shareMessage: '',
      shareId: null,
    });
    expect(yesModal).toContain('Send this result so we can confirm MCHOSE G75 V2?');
    expect(yesModal).toContain('Yes, it changed');
    expect(yesModal).toContain('data-action="send-lighting-report"');

    const offModal = renderLightingShareModal({
      test: base,
      modelName: 'MCHOSE G75 V2',
      choice: 'off',
      endpoint: 'https://diag.example.workers.dev',
      shareState: 'idle',
      shareMessage: '',
      shareId: null,
    });
    expect(offModal).toContain('Sharing is off');
    expect(offModal).not.toContain('data-action="send-lighting-report"');

    const noEndpoint = renderLightingShareModal({
      test: base,
      modelName: 'MCHOSE G75 V2',
      choice: 'manual',
      endpoint: null,
      shareState: 'idle',
      shareMessage: '',
      shareId: null,
    });
    expect(noEndpoint).toContain("Sharing isn't set up on this site");
    expect(noEndpoint).not.toContain('data-action="send-lighting-report"');
  });
});
