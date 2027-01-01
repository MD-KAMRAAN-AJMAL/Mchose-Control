import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8');

function metaContent(nameOrHttpEquiv: string): string | null {
  const escaped = nameOrHttpEquiv.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const tag = html.match(
    new RegExp(
      `<meta\\s+(?=[^>]*(?:name|http-equiv)=["']${escaped}["'])[^>]*?content=(?:"([^"]*)"|'([^']*)')`,
      'i',
    ),
  );
  return tag?.[1] ?? tag?.[2] ?? null;
}

describe('static document hardening', () => {
  it('ships a restrictive CSP meta policy with runtime-safe connect rules', () => {
    const csp = metaContent('Content-Security-Policy');
    expect(csp).not.toBeNull();
    for (const directive of [
      "default-src 'self'",
      "script-src 'self'",
      "style-src 'self' 'unsafe-inline'",
      "img-src 'self' data:",
      "font-src 'self'",
      "connect-src 'self' https: http://localhost:* http://127.0.0.1:* http://[::1]:* ws://localhost:* ws://127.0.0.1:*",
      "object-src 'none'",
      "base-uri 'none'",
      "form-action 'none'",
    ]) {
      expect(csp).toContain(directive);
    }
    expect(csp).toContain('http://[::1]:*');
    expect(csp).not.toMatch(/unsafe-eval|script-src[^;]*unsafe-inline/);
  });

  it('disables referrer leakage', () => {
    expect(metaContent('referrer')).toBe('no-referrer');
  });
});
