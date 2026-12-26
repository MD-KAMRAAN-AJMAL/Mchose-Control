import { describe, expect, it, vi } from 'vitest';
import {
  D1ReportStore,
  allowedOrigins,
  handleCollectorRequest,
  type D1DatabaseLike,
  type D1PreparedStatementLike,
  type ReportStore,
  type StoredReportInput,
  type WorkerEnv,
} from '../src/index';
import { MAX_REPORT_BODY_BYTES, type SharedDiagnosticReport } from '../../shared/report';

const NOW = new Date('2026-12-25T12:00:00.000Z');

function validReport(): SharedDiagnosticReport {
  return {
    schemaVersion: 2,
    siteVersion: '1.0.0',
    generatedAt: '2026-12-25T11:59:59.000Z',
    browser: { family: 'Chrome', major: '143' },
    os: 'macOS',
    transport: 'receiver',
    status: 'passed',
    model: {
      id: 'G75_Pro',
      displayName: 'G75 Pro',
      verified: true,
      detection: 'wireless-signature',
      detected: true,
      signatureHex: '030000000115',
    },
    probes: [
      {
        id: 'signature',
        command: '0x05',
        status: 'pass',
        expectedBytes: 6,
        receivedBytes: 10,
        packetsExpected: 1,
        packetsReceived: 1,
        attempts: 1,
        elapsedMs: 12,
      },
    ],
    snapshot: {
      battery: { rawPercent: 100, statusRaw: 1, charging: false, full: true },
      performance: null,
      lightingColors: [],
      keyLayers: [],
      rgb: null,
      macro: null,
    },
  };
}

function reportRequest(
  body: string = JSON.stringify(validReport()),
  headers: Record<string, string> = {},
): Request {
  return new Request('https://collector.example/v1/reports', {
    method: 'POST',
    headers: { 'content-type': 'application/json', origin: 'https://site.example', ...headers },
    body,
  });
}

interface MemoryStore extends ReportStore {
  saved: StoredReportInput[];
  countCalls: Array<{ ipHash: string; sinceIso: string }>;
  failSave: Error | null;
  failCount: Error | null;
}

function memoryStore(seed: StoredReportInput[] = []): MemoryStore {
  const state: MemoryStore = {
    saved: [...seed],
    countCalls: [],
    failSave: null,
    failCount: null,
    async save(entry) {
      if (state.failSave) throw state.failSave;
      state.saved.push(entry);
    },
    async countRecentByIpHash(ipHash, sinceIso) {
      state.countCalls.push({ ipHash, sinceIso });
      if (state.failCount) throw state.failCount;
      return state.saved.filter(
        (entry) => entry.ipHash === ipHash && entry.receivedAt >= sinceIso,
      ).length;
    },
    async saveIfUnderLimit(entry, sinceIso, max) {
      state.countCalls.push({ ipHash: entry.ipHash, sinceIso });
      if (state.failCount) throw state.failCount;
      const recent = state.saved.filter(
        (saved) => saved.ipHash === entry.ipHash && saved.receivedAt >= sinceIso,
      ).length;
      if (recent >= max) return 'limited';
      if (state.failSave) throw state.failSave;
      state.saved.push(entry);
      return 'saved';
    },
  };
  return state;
}

const ENV: WorkerEnv = {
  SITE_ORIGIN: 'https://site.example',
  ALLOWED_ORIGINS: 'https://preview.example, https://site.example/',
  IP_HASH_SALT: 'unit-test-salt',
  RATE_LIMIT_MAX: '8',
  RATE_LIMIT_WINDOW_SECONDS: '3600',
};

function deps(store: ReportStore, overrides: Record<string, unknown> = {}) {
  return {
    now: () => NOW,
    store,
    randomId: () => 'rpt_test_1',
    hashIp: async (ip: string) => `hash:${ip}`,
    ...overrides,
  };
}

async function bodyJson(response: Response): Promise<Record<string, any>> {
  return (await response.json()) as Record<string, any>;
}

describe('worker origin configuration and CORS', () => {
  it('parses, normalizes and dedupes configured origins', () => {
    expect(
      allowedOrigins({
        SITE_ORIGIN: 'https://site.example/',
        ALLOWED_ORIGINS: ' https://a.example , https://site.example ,, ',
      }),
    ).toEqual(['https://a.example', 'https://site.example']);
    expect(allowedOrigins({})).toEqual([]);
  });

  it('answers same-origin preflight with strict CORS headers', async () => {
    const response = await handleCollectorRequest(
      new Request('https://collector.example/v1/reports', {
        method: 'OPTIONS',
        headers: { origin: 'https://site.example' },
      }),
      ENV,
      deps(memoryStore()),
    );
    expect(response.status).toBe(204);
    expect(response.headers.get('access-control-allow-origin')).toBe('https://site.example');
    expect(response.headers.get('access-control-allow-methods')).toBe('POST, OPTIONS');
    expect(response.headers.get('access-control-allow-headers')).toBe('content-type');
    expect(response.headers.get('access-control-max-age')).toBe('86400');
    expect(response.headers.get('vary')).toBe('Origin');
  });

  it('rejects preflight and report requests from unlisted origins without CORS credentials', async () => {
    const store = memoryStore();
    const preflight = await handleCollectorRequest(
      new Request('https://collector.example/v1/reports', {
        method: 'OPTIONS',
        headers: { origin: 'https://evil.example' },
      }),
      ENV,
      deps(store),
    );
    expect(preflight.status).toBe(403);
    expect(preflight.headers.get('access-control-allow-origin')).toBeNull();
    expect((await bodyJson(preflight)).ok).toBe(false);

    const post = await handleCollectorRequest(
      reportRequest(JSON.stringify(validReport()), { origin: 'https://evil.example' }),
      ENV,
      deps(store),
    );
    expect(post.status).toBe(403);
    expect(post.headers.get('access-control-allow-origin')).toBeNull();
    expect(store.saved).toHaveLength(0);
  });

  it('accepts the secondary allowed origin and echoes it', async () => {
    const store = memoryStore();
    const response = await handleCollectorRequest(
      reportRequest(JSON.stringify(validReport()), { origin: 'https://preview.example' }),
      ENV,
      deps(store),
    );
    expect(response.status).toBe(201);
    expect(response.headers.get('access-control-allow-origin')).toBe('https://preview.example');
    expect(response.headers.get('vary')).toBe('Origin');
  });

  it('allows non-browser callers with no Origin header but emits no wildcard CORS', async () => {
    const store = memoryStore();
    const request = new Request('https://collector.example/v1/reports', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(validReport()),
    });
    const response = await handleCollectorRequest(request, ENV, deps(store));
    expect(response.status).toBe(201);
    expect(response.headers.get('access-control-allow-origin')).toBeNull();
    expect(response.headers.get('vary')).toBe('Origin');
  });
});

describe('worker health and routing', () => {
  it('reports health and whether storage is configured', async () => {
    const response = await handleCollectorRequest(
      new Request('https://collector.example/health', { headers: { origin: 'https://site.example' } }),
      ENV,
      deps(memoryStore()),
    );
    expect(response.status).toBe(200);
    expect(await bodyJson(response)).toEqual({
      ok: true,
      service: 'mchose-diagnostics-collector',
      schemaVersion: 2,
      storage: true,
    });
    expect(response.headers.get('content-type')).toBe('application/json; charset=utf-8');
    expect(response.headers.get('cache-control')).toBe('no-store');
    expect(response.headers.get('x-content-type-options')).toBe('nosniff');
    expect(response.headers.get('access-control-allow-origin')).toBe('https://site.example');

    const noStore = await handleCollectorRequest(
      new Request('https://collector.example/health/'),
      { SITE_ORIGIN: 'https://site.example' },
      { now: () => NOW },
    );
    expect(noStore.status).toBe(200);
    expect((await bodyJson(noStore)).storage).toBe(false);
  });

  it('returns 404 for unknown paths and 405 for non-POST report requests', async () => {
    const notFound = await handleCollectorRequest(
      new Request('https://collector.example/other', { headers: { origin: 'https://site.example' } }),
      ENV,
      deps(memoryStore()),
    );
    expect(notFound.status).toBe(404);
    expect((await bodyJson(notFound)).ok).toBe(false);

    const healthPost = await handleCollectorRequest(
      new Request('https://collector.example/health', {
        method: 'POST',
        headers: { origin: 'https://site.example' },
      }),
      ENV,
      deps(memoryStore()),
    );
    expect(healthPost.status).toBe(404);

    for (const method of ['GET', 'PUT', 'DELETE']) {
      const response = await handleCollectorRequest(
        new Request('https://collector.example/v1/reports', {
          method,
          headers: { origin: 'https://site.example' },
        }),
        ENV,
        deps(memoryStore()),
      );
      expect(response.status).toBe(405);
      expect(response.headers.get('allow')).toBe('POST, OPTIONS');
    }
  });
});

describe('worker report ingestion', () => {
  it('validates, stores and acknowledges a valid report', async () => {
    const store = memoryStore();
    const hashIp = vi.fn(async () => 'opaque-ip-hash');
    const response = await handleCollectorRequest(
      reportRequest(JSON.stringify(validReport()), {
        'cf-connecting-ip': '203.0.113.9',
        'content-type': 'application/json; charset=utf-8',
      }),
      ENV,
      deps(store, { hashIp }),
    );
    expect(response.status).toBe(201);
    expect(await bodyJson(response)).toEqual({
      ok: true,
      id: 'rpt_test_1',
      receivedAt: NOW.toISOString(),
    });
    expect(hashIp).toHaveBeenCalledWith('203.0.113.9');
    expect(store.saved).toHaveLength(1);
    expect(store.saved[0]).toEqual({
      id: 'rpt_test_1',
      receivedAt: NOW.toISOString(),
      ipHash: 'opaque-ip-hash',
      report: validReport(),
    });
    expect(JSON.stringify(store.saved[0])).not.toContain('203.0.113.9');
    expect(store.countCalls).toEqual([
      { ipHash: 'opaque-ip-hash', sinceIso: '2026-12-25T11:00:00.000Z' },
    ]);
  });

  it('fails closed when IP_HASH_SALT is missing or blank', async () => {
    for (const salt of [undefined, '', '   ']) {
      const store = memoryStore();
      const env: WorkerEnv = { ...ENV };
      if (salt === undefined) delete env.IP_HASH_SALT;
      else env.IP_HASH_SALT = salt;
      const hashIp = vi.fn(async () => 'unused');
      const response = await handleCollectorRequest(
        reportRequest(),
        env,
        deps(store, { hashIp }),
      );
      expect(response.status).toBe(503);
      expect((await bodyJson(response)).error).toBe('Collector is not configured.');
      expect(hashIp).not.toHaveBeenCalled();
      expect(store.countCalls).toHaveLength(0);
      expect(store.saved).toHaveLength(0);
    }
  });

  it('hashes the client IP with the configured salt when no hasher is injected', async () => {
    const store = memoryStore();
    const response = await handleCollectorRequest(
      reportRequest(JSON.stringify(validReport()), { 'cf-connecting-ip': '203.0.113.9' }),
      ENV,
      { now: () => NOW, store, randomId: () => 'r_hash' },
    );
    expect(response.status).toBe(201);
    const stored = store.saved[0]!;
    expect(stored.ipHash).toMatch(/^[0-9a-f]{64}$/);
    expect(stored.ipHash).not.toContain('203.0.113.9');
    // Same salt/IP yields the same pseudonym; a different salt changes it.
    const store2 = memoryStore();
    await handleCollectorRequest(
      reportRequest(JSON.stringify(validReport()), { 'cf-connecting-ip': '203.0.113.9' }),
      ENV,
      { now: () => NOW, store: store2, randomId: () => 'r_hash' },
    );
    expect(store2.saved[0]!.ipHash).toBe(stored.ipHash);
    const store3 = memoryStore();
    await handleCollectorRequest(
      reportRequest(JSON.stringify(validReport()), { 'cf-connecting-ip': '203.0.113.9' }),
      { ...ENV, IP_HASH_SALT: 'other-salt' },
      { now: () => NOW, store: store3, randomId: () => 'r_hash' },
    );
    expect(store3.saved[0]!.ipHash).not.toBe(stored.ipHash);
  });

  it('requires application/json and rejects missing or wrong content types', async () => {
    const store = memoryStore();
    for (const contentType of [undefined, 'text/plain', 'application/x-www-form-urlencoded']) {
      const headers: Record<string, string> = {};
      if (contentType !== undefined) headers['content-type'] = contentType;
      const request = new Request('https://collector.example/v1/reports', {
        method: 'POST',
        headers: { origin: 'https://site.example', ...headers },
        body: JSON.stringify(validReport()),
      });
      const response = await handleCollectorRequest(request, ENV, deps(store));
      expect(response.status).toBe(415);
      expect((await bodyJson(response)).ok).toBe(false);
    }
    expect(store.saved).toHaveLength(0);
  });

  it('rejects bodies larger than 16 KiB both declared and streamed', async () => {
    const store = memoryStore();
    const tooBig = 'x'.repeat(MAX_REPORT_BODY_BYTES + 1);
    const declared = await handleCollectorRequest(reportRequest(tooBig), ENV, deps(store));
    expect(declared.status).toBe(413);
    expect((await bodyJson(declared)).error).toMatch(/exceeds 16384 bytes/);

    const stream = new Request('https://collector.example/v1/reports', {
      method: 'POST',
      headers: { 'content-type': 'application/json', origin: 'https://site.example' },
      body: new ReadableStream({
        start(controller) {
          controller.enqueue(new TextEncoder().encode('{"a":"'));
          controller.enqueue(new TextEncoder().encode(tooBig));
          controller.enqueue(new TextEncoder().encode('"}'));
          controller.close();
        },
      }),
      duplex: 'half',
    } as RequestInit & { duplex: 'half' });
    const streamed = await handleCollectorRequest(stream, ENV, deps(store));
    expect(streamed.status).toBe(413);
    expect(store.saved).toHaveLength(0);
  });

  it('rejects malformed JSON and reports schema errors with details', async () => {
    const store = memoryStore();
    const malformed = await handleCollectorRequest(reportRequest('{not json'), ENV, deps(store));
    expect(malformed.status).toBe(400);
    expect((await bodyJson(malformed)).error).toMatch(/valid JSON/);

    const valid = validReport() as unknown as Record<string, unknown>;
    const withExtra = { ...valid, admin: true, secret: 'x' };
    const rejected = await handleCollectorRequest(
      reportRequest(JSON.stringify(withExtra)),
      ENV,
      deps(store),
    );
    expect(rejected.status).toBe(400);
    const payload = await bodyJson(rejected);
    expect(payload).toMatchObject({ ok: false, error: 'Report failed schema validation.' });
    expect(Array.isArray(payload.errors)).toBe(true);
    expect(payload.errors.join(' ')).toMatch(/admin|secret/);

    const badProbe = validReport();
    delete (badProbe.probes[0] as unknown as Record<string, unknown>).attempts;
    const probeRejected = await handleCollectorRequest(
      reportRequest(JSON.stringify(badProbe)),
      ENV,
      deps(store),
    );
    expect(probeRejected.status).toBe(400);
    expect((await bodyJson(probeRejected)).errors.join(' ')).toMatch(/attempts/);
    expect(store.saved).toHaveLength(0);
  });

  it('returns 503 when no storage binding is configured', async () => {
    const response = await handleCollectorRequest(reportRequest(), { SITE_ORIGIN: 'https://site.example' }, {
      now: () => NOW,
      randomId: () => 'r1',
      hashIp: async () => 'h',
    });
    expect(response.status).toBe(503);
    expect((await bodyJson(response)).error).toMatch(/storage is not configured/);
  });

  it('maps storage save/count failures to 503 without leaking internal errors', async () => {
    const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    try {
      const failingSave = memoryStore();
      failingSave.failSave = new Error('D1 is down: secret internal detail');
      const saveResponse = await handleCollectorRequest(
        reportRequest(),
        ENV,
        deps(failingSave),
      );
      expect(saveResponse.status).toBe(503);
      const savePayload = await bodyJson(saveResponse);
      expect(savePayload.error).toBe('Collector storage failed.');
      expect(JSON.stringify(savePayload)).not.toContain('secret internal detail');
      expect(errorSpy).toHaveBeenCalled();

      const failingCount = memoryStore();
      failingCount.failCount = new Error('count exploded');
      const countResponse = await handleCollectorRequest(
        reportRequest(),
        ENV,
        deps(failingCount),
      );
      expect(countResponse.status).toBe(503);
      expect((await bodyJson(countResponse)).error).toBe('Collector storage failed.');
      expect(failingCount.saved).toHaveLength(0);
    } finally {
      errorSpy.mockRestore();
    }
  });

  it('returns 503 when IP hashing fails', async () => {
    const store = memoryStore();
    const response = await handleCollectorRequest(
      reportRequest(),
      ENV,
      deps(store, {
        hashIp: async () => {
          throw new Error('no crypto');
        },
      }),
    );
    expect(response.status).toBe(503);
    expect((await bodyJson(response)).error).toBe('Collector could not process the request.');
    expect(store.saved).toHaveLength(0);
  });
});

describe('worker rate limiting', () => {
  const storedEntry = (receivedAt: string, ipHash = 'hash:ip'): StoredReportInput => ({
    id: `seed-${receivedAt}`,
    receivedAt,
    ipHash,
    report: validReport(),
  });

  it('allows requests below the configured maximum and rejects at the limit', async () => {
    const store = memoryStore([storedEntry('2026-12-25T11:30:00.000Z')]);
    const env: WorkerEnv = { ...ENV, RATE_LIMIT_MAX: '1', RATE_LIMIT_WINDOW_SECONDS: '3600' };
    const limited = await handleCollectorRequest(
      reportRequest(JSON.stringify(validReport()), { 'cf-connecting-ip': 'ip' }),
      env,
      deps(store),
    );
    expect(limited.status).toBe(429);
    expect(limited.headers.get('retry-after')).toBe('3600');
    expect((await bodyJson(limited)).error).toBe('Rate limit exceeded. Try again later.');
    expect(store.saved).toHaveLength(1);
    expect(store.countCalls).toEqual([
      { ipHash: 'hash:ip', sinceIso: '2026-12-25T11:00:00.000Z' },
    ]);
  });

  it('ignores entries outside the window and other IP hashes', async () => {
    const store = memoryStore([
      storedEntry('2026-12-25T10:59:59.999Z'),
      storedEntry('2026-12-25T11:30:00.000Z', 'hash:someone-else'),
    ]);
    const env: WorkerEnv = { ...ENV, RATE_LIMIT_MAX: '1' };
    const response = await handleCollectorRequest(
      reportRequest(JSON.stringify(validReport()), { 'cf-connecting-ip': 'ip' }),
      env,
      deps(store),
    );
    expect(response.status).toBe(201);
    expect(store.saved).toHaveLength(3);
  });

  it('stops at the default limit of 8 per hour and clamps invalid env values safely', async () => {
    const seeds = Array.from({ length: 8 }, (_, index) =>
      storedEntry(`2026-12-25T11:0${index}:00.000Z`),
    );
    const store = memoryStore(seeds);
    const blocked = await handleCollectorRequest(
      reportRequest(JSON.stringify(validReport()), { 'cf-connecting-ip': 'ip' }),
      { SITE_ORIGIN: 'https://site.example', IP_HASH_SALT: 'unit-test-salt' },
      deps(store),
    );
    expect(blocked.status).toBe(429);
    expect(blocked.headers.get('retry-after')).toBe('3600');

    // Non-numeric overrides fall back to bounded defaults.
    const fallbackStore = memoryStore([storedEntry('2026-12-25T11:30:00.000Z')]);
    const fallback = await handleCollectorRequest(
      reportRequest(JSON.stringify(validReport()), { 'cf-connecting-ip': 'ip' }),
      { SITE_ORIGIN: 'https://site.example', IP_HASH_SALT: 'unit-test-salt', RATE_LIMIT_MAX: 'not-a-number', RATE_LIMIT_WINDOW_SECONDS: 'NaN' },
      deps(fallbackStore),
    );
    expect(fallback.status).toBe(201); // 1 recent < default max 8
    expect(fallbackStore.countCalls[0]!.sinceIso).toBe('2026-12-25T11:00:00.000Z');

    // Oversized window env is clamped to 7 days.
    const wideStore = memoryStore([storedEntry('2026-12-24T00:00:00.000Z')]);
    const wide = await handleCollectorRequest(
      reportRequest(JSON.stringify(validReport()), { 'cf-connecting-ip': 'ip' }),
      { SITE_ORIGIN: 'https://site.example', IP_HASH_SALT: 'unit-test-salt', RATE_LIMIT_MAX: '1', RATE_LIMIT_WINDOW_SECONDS: '99999999' },
      deps(wideStore),
    );
    expect(wide.status).toBe(429);
    expect(wide.headers.get('retry-after')).toBe('604800');
    expect(wideStore.countCalls[0]!.sinceIso).toBe('2026-12-18T12:00:00.000Z');
  });

  it('uses only CF-Connecting-IP and ignores client-supplied X-Forwarded-For', async () => {
    const store = memoryStore();
    const response = await handleCollectorRequest(
      reportRequest(JSON.stringify(validReport()), {
        'x-forwarded-for': '203.0.113.55, 10.0.0.1',
      }),
      ENV,
      deps(store),
    );
    expect(response.status).toBe(201);
    expect(store.saved[0]!.ipHash).toBe('hash:unknown');

    const store2 = memoryStore();
    const withCf = await handleCollectorRequest(
      reportRequest(JSON.stringify(validReport()), {
        'cf-connecting-ip': '203.0.113.9',
        'x-forwarded-for': '198.51.100.7',
      }),
      ENV,
      deps(store2, { hashIp: async (ip: string) => `hash:${ip}` }),
    );
    expect(withCf.status).toBe(201);
    expect(store2.saved[0]!.ipHash).toBe('hash:203.0.113.9');
  });
});

describe('D1ReportStore', () => {
  interface Call {
    query: string;
    values: unknown[];
  }

  function fakeDb(
    result: Record<string, unknown> | null = null,
    changes = 1,
  ): { db: D1DatabaseLike; calls: Call[] } {
    const calls: Call[] = [];
    const db: D1DatabaseLike = {
      prepare(query: string) {
        const call: Call = { query, values: [] };
        calls.push(call);
        const statement: D1PreparedStatementLike = {
          bind(...values: unknown[]) {
            call.values = values;
            return statement;
          },
          async first<T>() {
            return result as T | null;
          },
          async run() {
            return { success: true, meta: { changes } };
          },
        };
        return statement;
      },
    };
    return { db, calls };
  }

  it('stores validated reports with the verified flag normalized to 0/1', async () => {
    const { db, calls } = fakeDb();
    const store = new D1ReportStore(db);
    const entry: StoredReportInput = {
      id: 'rpt_9',
      receivedAt: NOW.toISOString(),
      ipHash: 'a'.repeat(64),
      report: validReport(),
    };
    await store.save(entry);
    expect(calls).toHaveLength(1);
    expect(calls[0]!.query).toMatch(/INSERT INTO reports/);
    expect(calls[0]!.values).toEqual([
      'rpt_9',
      NOW.toISOString(),
      'a'.repeat(64),
      2,
      '1.0.0',
      'passed',
      'receiver',
      'G75_Pro',
      1,
      JSON.stringify(entry.report),
    ]);
    expect(calls[0]!.values[9]).toBe(JSON.stringify(validReport()));

    const unverified = validReport();
    unverified.model.verified = false;
    const { db: db2, calls: calls2 } = fakeDb();
    await new D1ReportStore(db2).save({ ...entry, report: unverified });
    expect(calls2[0]!.values[8]).toBe(0);
  });

  it('counts recent reports per IP hash and coerces string counts', async () => {
    const { db, calls } = fakeDb({ count: '3' });
    const store = new D1ReportStore(db);
    expect(await store.countRecentByIpHash('abc', '2026-12-25T11:00:00.000Z')).toBe(3);
    expect(calls[0]!.query).toMatch(/SELECT COUNT\(\*\) AS count FROM reports/);
    expect(calls[0]!.values).toEqual(['abc', '2026-12-25T11:00:00.000Z']);

    const { db: db2 } = fakeDb(null);
    expect(await new D1ReportStore(db2).countRecentByIpHash('abc', '2026-12-25T11:00:00.000Z')).toBe(0);

    const { db: db3 } = fakeDb({ count: 0 });
    expect(await new D1ReportStore(db3).countRecentByIpHash('abc', '2026-12-25T11:00:00.000Z')).toBe(0);
  });

  it('enforces the rate limit atomically in one conditional D1 insert', async () => {
    const entry: StoredReportInput = {
      id: 'rpt_limit',
      receivedAt: NOW.toISOString(),
      ipHash: 'a'.repeat(64),
      report: validReport(),
    };
    const { db, calls } = fakeDb(null, 1);
    const saved = await new D1ReportStore(db).saveIfUnderLimit(
      entry,
      '2026-12-25T11:00:00.000Z',
      3,
    );
    expect(saved).toBe('saved');
    expect(calls).toHaveLength(1);
    expect(calls[0]!.query).toMatch(/INSERT INTO reports/);
    expect(calls[0]!.query).toMatch(/SELECT COUNT\(\*\) FROM reports/);
    expect(calls[0]!.query).toMatch(/WHERE ip_hash = \? AND received_at >= \?/);
    expect(calls[0]!.values).toEqual([
      'rpt_limit',
      NOW.toISOString(),
      'a'.repeat(64),
      2,
      '1.0.0',
      'passed',
      'receiver',
      'G75_Pro',
      1,
      JSON.stringify(entry.report),
      'a'.repeat(64),
      '2026-12-25T11:00:00.000Z',
      3,
    ]);

    const { db: dbLimited, calls: limitedCalls } = fakeDb(null, 0);
    const limited = await new D1ReportStore(dbLimited).saveIfUnderLimit(
      entry,
      '2026-12-25T11:00:00.000Z',
      3,
    );
    expect(limited).toBe('limited');
    expect(limitedCalls).toHaveLength(1);
  });

  it('uses env.DB through the default dependency path in the handler', async () => {
    const { db, calls } = fakeDb({ count: 0 }, 1);
    const response = await handleCollectorRequest(reportRequest(), { ...ENV, DB: db }, {
      now: () => NOW,
      randomId: () => 'rpt_db',
      hashIp: async () => 'hashed',
    });
    expect(response.status).toBe(201);
    expect(calls).toHaveLength(1);
    expect(calls[0]!.query).toMatch(/INSERT INTO reports/);
    expect(calls[0]!.query).toMatch(/SELECT COUNT\(\*\) FROM reports/);
    expect(calls[0]!.values).toEqual([
      'rpt_db',
      NOW.toISOString(),
      'hashed',
      2,
      '1.0.0',
      'passed',
      'receiver',
      'G75_Pro',
      1,
      JSON.stringify(validReport()),
      'hashed',
      '2026-12-25T11:00:00.000Z',
      8,
    ]);

    const { db: dbLimited, calls: limitedCalls } = fakeDb({ count: 0 }, 0);
    const limited = await handleCollectorRequest(reportRequest(), { ...ENV, DB: dbLimited }, {
      now: () => NOW,
      randomId: () => 'rpt_db_2',
      hashIp: async () => 'hashed',
    });
    expect(limited.status).toBe(429);
    expect(limited.headers.get('retry-after')).toBe('3600');
    expect(limitedCalls).toHaveLength(1);
  });

  it('stores v2 lightingModeTest results and rejects v1 reports', async () => {
    const store = memoryStore();
    const withTest: SharedDiagnosticReport = {
      ...validReport(),
      lightingModeTest: {
        fromMode: 18,
        fromLightType: 1,
        toMode: 3,
        toLightType: 0,
        readbackMatched: true,
        answer: 'no',
        restored: true,
        restoreVerified: true,
        elapsedMs: 1450,
      },
    };
    const ok = await handleCollectorRequest(
      reportRequest(JSON.stringify(withTest)),
      ENV,
      deps(store),
    );
    expect(ok.status).toBe(201);
    expect(store.saved[0]!.report.lightingModeTest).toEqual(withTest.lightingModeTest);

    const v1 = { ...validReport(), schemaVersion: 1 };
    const rejected = await handleCollectorRequest(
      reportRequest(JSON.stringify(v1)),
      ENV,
      deps(store),
    );
    expect(rejected.status).toBe(400);
    expect((await bodyJson(rejected)).errors.join(' ')).toMatch(/schemaVersion/);
  });
});
