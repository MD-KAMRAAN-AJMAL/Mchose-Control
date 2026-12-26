import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

interface Header {
  key: string;
  value: string;
}

interface HeaderRule {
  source: string;
  headers: Header[];
}

interface VercelConfig {
  installCommand?: string;
  buildCommand?: string;
  outputDirectory?: string;
  headers?: HeaderRule[];
}

const config = JSON.parse(
  readFileSync(new URL('../../vercel.json', import.meta.url), 'utf8'),
) as VercelConfig;

function globalHeaders(): Header[] {
  const rule = config.headers?.find((entry) => entry.source === '/(.*)');
  return rule?.headers ?? [];
}

describe('Vercel deployment configuration', () => {
  it('builds the site/ Vite app and publishes site/dist', () => {
    expect(config.installCommand).toBe('cd site && npm ci');
    expect(config.buildCommand).toBe('cd site && npm run build');
    expect(config.outputDirectory).toBe('site/dist');
  });

  it('sets security headers that the static meta policy cannot express', () => {
    const headers = new Map(globalHeaders().map((header) => [header.key.toLowerCase(), header.value]));
    expect(headers.get('x-frame-options')).toBe('DENY');
    expect(headers.get('x-content-type-options')).toBe('nosniff');
    expect(headers.get('referrer-policy')).toBe('no-referrer');
    expect(headers.get('strict-transport-security')).toMatch(/max-age=\d+/);

    const csp = headers.get('content-security-policy') ?? '';
    for (const directive of [
      "default-src 'self'",
      "script-src 'self'",
      "style-src 'self' 'unsafe-inline'",
      "img-src 'self' data:",
      "font-src 'self'",
      "connect-src 'self' https:",
      "object-src 'none'",
      "base-uri 'none'",
      "form-action 'none'",
      "frame-ancestors 'none'",
    ]) {
      expect(csp).toContain(directive);
    }
    expect(csp).not.toMatch(/unsafe-eval|script-src[^;]*unsafe-inline/);
  });

  it('revalidates runtime config and caches hashed assets', () => {
    const configHeaders = new Map(
      (config.headers ?? [])
        .filter((entry) => entry.source !== '/(.*)')
        .map((entry) => [
          entry.source,
          new Map(entry.headers.map((header) => [header.key.toLowerCase(), header.value])),
        ]),
    );
    expect(configHeaders.get('/config.js')?.get('cache-control')).toContain('must-revalidate');
    expect(configHeaders.get('/assets/(.*)')?.get('cache-control')).toContain('immutable');
  });
});
