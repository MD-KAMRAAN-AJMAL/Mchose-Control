import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  configuredEndpoint,
  endpointHost,
  readSiteConfig,
  shareUrlFor,
  submitSharedReport,
  type ShareFetch,
} from '../src/lib/share';
import { serializeSharedReport, type DiagnosticsSnapshot } from '../src/lib/diagnostics';
import {
  buildSharedReport,
  makeProbe,
} from '../src/lib/diagnostics';
import { getDefaultModel, resolveWirelessSignature } from '../src/lib/models';

const RESOLVED = resolveWirelessSignature(getDefaultModel().wirelessSignature);
const SNAPSHOT: DiagnosticsSnapshot = {
  battery: null,
  performance: null,
  lightingColors: [],
  keyLayers: [null, null, null],
  rgb: null,
  macro: null,
};

function sampleReport() {
  return buildSharedReport({
    transport: 'receiver',
    model: RESOLVED,
    probes: [makeProbe('signature', '0x05', 'pass', 6, { receivedBytes: 10, packetsExpected: 1, packetsReceived: 1, attempts: 1, elapsedMs: 10 })],
    snapshot: SNAPSHOT,
    generatedAt: '2026-12-25T12:00:00.000Z',
    browser: { family: 'Chrome', major: '143' },
    os: 'macOS',
  });
}

function jsonResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

afterEach(() => {
  delete (globalThis as { window?: unknown }).window;
  vi.restoreAllMocks();
});

describe('runtime endpoint configuration', () => {
  it('defaults to local-only when no window config exists', () => {
    expect(readSiteConfig()).toEqual({});
    expect(configuredEndpoint()).toBeNull();
  });

  it('normalizes an https collector endpoint and loopback http endpoints only', () => {
    (globalThis as { window?: unknown }).window = {
      MCHOSE_DIAGNOSTICS_CONFIG: { endpoint: '  https://diag.example.workers.dev///  ' },
    };
    expect(configuredEndpoint()).toBe('https://diag.example.workers.dev');
    for (const endpoint of [
      'http://localhost:8787/api/',
      'http://127.0.0.1:8787',
      'http://[::1]:8787/',
    ]) {
      (globalThis as { window?: unknown }).window = {
        MCHOSE_DIAGNOSTICS_CONFIG: { endpoint },
      };
      expect(configuredEndpoint()).toMatch(/^http:\/\//);
    }
  });

  it('rejects empty, malformed, non-https non-loopback and credential-bearing endpoints', () => {
    const cases: unknown[] = [
      undefined,
      '',
      '   ',
      'not a url',
      'ftp://collector.example',
      'javascript:alert(1)',
      'http://collector.example',
      'http://192.168.1.20:8787',
      'https://user:pass@collector.example',
      'https://user@collector.example/path',
      42,
      null,
    ];
    for (const endpoint of cases) {
      (globalThis as { window?: unknown }).window = {
        MCHOSE_DIAGNOSTICS_CONFIG: { endpoint },
      };
      expect(configuredEndpoint()).toBeNull();
    }
  });

  it('joins endpoint paths and extracts hosts safely', () => {
    expect(shareUrlFor('https://diag.example.workers.dev')).toBe(
      'https://diag.example.workers.dev/v1/reports',
    );
    expect(shareUrlFor('https://diag.example.workers.dev/collector/')).toBe(
      'https://diag.example.workers.dev/collector/v1/reports',
    );
    expect(endpointHost('https://diag.example.workers.dev/api')).toBe('diag.example.workers.dev');
    expect(endpointHost('not a url')).toBe('not a url');
  });
});

describe('submitSharedReport', () => {
  it('only sends on explicit call, with JSON, no credentials and the serialized report', async () => {
    const report = sampleReport();
    const fetchImpl = vi.fn<ShareFetch>(async () =>
      jsonResponse(201, { ok: true, id: 'rpt_123', receivedAt: '2026-12-25T12:00:01.000Z' }),
    );
    const controller = new AbortController();
    const result = await submitSharedReport(
      'https://diag.example.workers.dev/',
      report,
      fetchImpl,
      controller.signal,
    );
    expect(result).toEqual({ id: 'rpt_123', receivedAt: '2026-12-25T12:00:01.000Z' });
    expect(fetchImpl).toHaveBeenCalledTimes(1);
    const [url, init] = fetchImpl.mock.calls[0]!;
    expect(url).toBe('https://diag.example.workers.dev/v1/reports');
    expect(init.method).toBe('POST');
    expect(init.credentials).toBe('omit');
    expect(init.mode).toBe('cors');
    expect(init.headers).toEqual({ 'content-type': 'application/json' });
    expect(init.body).toBe(serializeSharedReport(report));
    expect(init.signal).toBe(controller.signal);
  });

  it('tolerates a missing receivedAt and rejects non-JSON or unexpected success bodies', async () => {
    const ok = await submitSharedReport('https://c.example', sampleReport(), async () =>
      jsonResponse(201, { ok: true, id: 'rpt_1' }),
    );
    expect(ok).toEqual({ id: 'rpt_1', receivedAt: null });

    await expect(
      submitSharedReport('https://c.example', sampleReport(), async () =>
        new Response('not json', { status: 201 }),
      ),
    ).rejects.toThrow(/non-JSON/);

    await expect(
      submitSharedReport('https://c.example', sampleReport(), async () =>
        jsonResponse(201, { ok: false, id: 'rpt_1' }),
      ),
    ).rejects.toThrow(/unexpected response/);

    await expect(
      submitSharedReport('https://c.example', sampleReport(), async () =>
        jsonResponse(201, { ok: true, id: '' }),
      ),
    ).rejects.toThrow(/unexpected response/);
  });

  it('maps network failures and size-limit responses to readable errors', async () => {
    await expect(
      submitSharedReport('https://c.example', sampleReport(), async () => {
        throw new TypeError('Failed to fetch');
      }),
    ).rejects.toThrow(/Could not reach the diagnostics collector: Failed to fetch/);

    await expect(
      submitSharedReport('https://c.example', sampleReport(), async () =>
        jsonResponse(413, { ok: false, error: 'too big' }),
      ),
    ).rejects.toThrow(/exceeds the collector size limit \(16 KiB\)/);
  });

  it('maps collector error statuses with and without JSON detail', async () => {
    const cases: Array<[number, string, RegExp]> = [
      [400, '{"ok":false,"error":"Report failed schema validation."}', /rejected the report: Report failed schema validation/],
      [400, 'plain text', /rejected the report\.$/],
      [403, '{"ok":false,"error":"Origin not allowed."}', /refused this site origin: Origin not allowed/],
      [403, 'nope', /refused this site origin\.$/],
      [415, '{"ok":false,"error":"Content-Type must be application/json."}', /requires application\/json/],
      [429, '{"ok":false,"error":"Rate limit exceeded. Try again later."}', /rate limit reached: Rate limit exceeded/],
      [429, 'not json', /rate limit reached\. Wait a while/],
      [503, '{"ok":false,"error":"Collector storage is not configured."}', /storage is unavailable: Collector storage is not configured/],
      [503, 'not json', /storage is not configured\.$/],
      [500, '{"ok":false,"errors":["first detail"]}', /HTTP 500\): first detail/],
      [500, 'not json', /HTTP 500\)\.$/],
    ];
    for (const [status, body, pattern] of cases) {
      await expect(
        submitSharedReport('https://c.example', sampleReport(), async () => new Response(body, { status })),
      ).rejects.toThrow(pattern);
    }
  });

  it('uses the arguments in order and never sends extra fields', async () => {
    const report = sampleReport();
    const fetchImpl = vi.fn<ShareFetch>(async () => jsonResponse(201, { ok: true, id: 'x' }));
    await submitSharedReport('https://c.example/base', report, fetchImpl);
    const [url, init] = fetchImpl.mock.calls[0]!;
    expect(url).toBe('https://c.example/base/v1/reports');
    const body = JSON.parse(String(init.body)) as Record<string, unknown>;
    expect(Object.keys(body).sort()).toEqual(
      ['browser', 'generatedAt', 'model', 'os', 'probes', 'schemaVersion', 'siteVersion', 'snapshot', 'status', 'transport'].sort(),
    );
    expect(init.signal).toBeUndefined();
  });
});
