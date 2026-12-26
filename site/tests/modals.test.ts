import { describe, expect, it } from 'vitest';
import {
  PRIVACY_PREFS_KEY,
  defaultPrivacyPrefs,
  initialModal,
  modalAfterUnsupported,
  parsePrivacyPrefs,
  readPrivacyPrefs,
  renderPrivacyModal,
  renderUnsupportedModal,
  writePrivacyPrefs,
  type PrefsStorage,
} from '../src/ui/modals';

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
      'This browser does not expose WebHID (navigator.hid). Use a desktop Chromium browser such as Chrome, Edge, or Opera.',
    );
    expect(html).toContain('Browser not supported');
    expect(html).toContain("This browser can&#39;t read your keyboard");
    expect(html).toContain('Zen, Firefox, and Safari do not support it');
    expect(html).toContain('Google Chrome, Microsoft Edge, or Opera');
    expect(html).toContain('data-action="dismiss-modal"');
  });

  it('explains the insecure-context case separately', () => {
    const html = renderUnsupportedModal(
      'WebHID requires a secure context. Open this site over HTTPS or from localhost.',
    );
    expect(html).toContain('Open this page securely to connect');
    expect(html).toContain('Use https:// or localhost');
  });

  it('renders a human-readable privacy dialog in local-only mode', () => {
    const html = renderPrivacyModal({
      choice: defaultPrivacyPrefs().choice,
      acknowledged: false,
      endpoint: null,
    });
    expect(html).toContain('Privacy &amp; data');
    expect(html).toContain('Your keyboard data stays yours');
    expect(html).toContain('Strictly read-only browser tool');
    expect(html).toContain('Nothing on your keyboard can be changed from this page');
    expect(html).toContain('Never collected');
    expect(html).toContain('Keystrokes, serial numbers, macro names or sequences');
    expect(html).toContain('Local-only right now');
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

  it('renders current and configured-collector copy honestly', () => {
    const html = renderPrivacyModal({
      choice: 'off',
      acknowledged: true,
      endpoint: 'https://diag.example.workers.dev',
    });
    expect(html).toContain('Sharing is off');
    expect(html).toContain('Current choice: sharing is off on this browser.');
    expect(html).toContain('diag.example.workers.dev');
    expect(html).toContain('IP address');
    expect(html).toContain('data-choice="off"');
    expect(html).toContain('data-choice="manual"');
    expect(html).toContain('data-action="privacy-details"');
  });
});
