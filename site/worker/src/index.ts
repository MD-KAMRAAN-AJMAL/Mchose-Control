/**
 * Minimal Cloudflare Worker collector for MCHOSE read-only diagnostics.
 *
 * Security properties:
 *  - Only POST /v1/reports with application/json is accepted for writes.
 *  - The shared schema validator enforces exact keys, value ranges and
 *    bounded report size (16 KiB) before anything is persisted.
 *  - Browser CORS is restricted to explicitly configured site origins.
 *  - Requests are rate limited per hashed client IP; raw IP addresses are
 *    never written to storage.
 *  - No authentication bypass or arbitrary KV keys: only validated reports
 *    are stored through the configured ReportStore.
 */

import {
  MAX_REPORT_BODY_BYTES,
  REPORT_SCHEMA_VERSION,
  validateSharedReport,
  type SharedDiagnosticReport,
} from '../../shared/report';

export interface D1PreparedStatementLike {
  bind(...values: unknown[]): D1PreparedStatementLike;
  first<T = Record<string, unknown>>(): Promise<T | null>;
  run(): Promise<unknown>;
}

export interface D1DatabaseLike {
  prepare(query: string): D1PreparedStatementLike;
}

export interface WorkerEnv {
  DB?: D1DatabaseLike;
  /** Exact allowed site origin, for example https://user.github.io */
  SITE_ORIGIN?: string;
  /** Optional comma-separated list; combined with SITE_ORIGIN. */
  ALLOWED_ORIGINS?: string;
  RATE_LIMIT_MAX?: string;
  RATE_LIMIT_WINDOW_SECONDS?: string;
  IP_HASH_SALT?: string;
}

export interface StoredReportInput {
  id: string;
  receivedAt: string;
  ipHash: string;
  report: SharedDiagnosticReport;
}

export interface ReportStore {
  save(entry: StoredReportInput): Promise<void>;
  countRecentByIpHash(ipHash: string, sinceIso: string): Promise<number>;
}

export interface WorkerDeps {
  now?: () => Date;
  store?: ReportStore;
  randomId?: () => string;
  /** Override the hashing function in tests; production uses SHA-256. */
  hashIp?: (ip: string) => Promise<string>;
}

export class D1ReportStore implements ReportStore {
  private readonly db: D1DatabaseLike;

  constructor(db: D1DatabaseLike) {
    this.db = db;
  }

  async save(entry: StoredReportInput): Promise<void> {
    await this.db
      .prepare(
        `INSERT INTO reports (
          id, received_at, ip_hash, schema_version, site_version, status,
          transport, model_id, model_verified, payload_json
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .bind(
        entry.id,
        entry.receivedAt,
        entry.ipHash,
        entry.report.schemaVersion,
        entry.report.siteVersion,
        entry.report.status,
        entry.report.transport,
        entry.report.model.id,
        entry.report.model.verified ? 1 : 0,
        JSON.stringify(entry.report),
      )
      .run();
  }

  async countRecentByIpHash(ipHash: string, sinceIso: string): Promise<number> {
    const row = await this.db
      .prepare(
        `SELECT COUNT(*) AS count FROM reports
         WHERE ip_hash = ? AND received_at >= ?`,
      )
      .bind(ipHash, sinceIso)
      .first<{ count?: number | string }>();
    return Number(row?.count ?? 0);
  }
}

function defaultNow(): Date {
  return new Date();
}

function defaultRandomId(): string {
  return crypto.randomUUID();
}

function jsonResponse(
  status: number,
  body: Record<string, unknown>,
  extraHeaders: HeadersInit = {},
): Response {
  const headers = new Headers(extraHeaders);
  headers.set('content-type', 'application/json; charset=utf-8');
  headers.set('cache-control', 'no-store');
  headers.set('x-content-type-options', 'nosniff');
  return new Response(JSON.stringify(body), { status, headers });
}

function parseBoundedInt(raw: string | undefined, fallback: number, min: number, max: number): number {
  if (raw === undefined || raw.trim() === '') return fallback;
  const parsed = Number(raw);
  if (!Number.isFinite(parsed)) return fallback;
  return Math.min(max, Math.max(min, Math.floor(parsed)));
}

export function allowedOrigins(env: WorkerEnv): string[] {
  const combined = [env.ALLOWED_ORIGINS ?? '', env.SITE_ORIGIN ?? ''].join(',');
  const seen = new Set<string>();
  for (const part of combined.split(',')) {
    const trimmed = part.trim().replace(/\/+$/, '');
    if (trimmed.length > 0) seen.add(trimmed);
  }
  return [...seen];
}

function corsHeaders(origin: string | null, allowed: readonly string[]): Headers {
  const headers = new Headers();
  headers.set('vary', 'Origin');
  if (origin !== null && allowed.includes(origin)) {
    headers.set('access-control-allow-origin', origin);
  }
  return headers;
}

type BodyReadResult = { ok: true; text: string } | { ok: false };

async function readBodyLimited(request: Request, maxBytes: number): Promise<BodyReadResult> {
  const lengthHeader = request.headers.get('content-length');
  if (lengthHeader !== null) {
    const declared = Number(lengthHeader);
    if (Number.isFinite(declared) && declared > maxBytes) return { ok: false };
  }
  if (!request.body) return { ok: true, text: '' };
  const reader = request.body.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      if (!value) continue;
      total += value.byteLength;
      if (total > maxBytes) {
        try {
          await reader.cancel();
        } catch {
          // The stream may already be closed by the runtime.
        }
        return { ok: false };
      }
      chunks.push(value);
    }
  } finally {
    try {
      reader.releaseLock();
    } catch {
      // Ignore release errors after cancellation.
    }
  }
  const merged = new Uint8Array(total);
  let cursor = 0;
  for (const chunk of chunks) {
    merged.set(chunk, cursor);
    cursor += chunk.byteLength;
  }
  return { ok: true, text: new TextDecoder().decode(merged) };
}

async function sha256Hex(value: string): Promise<string> {
  const bytes = new TextEncoder().encode(value);
  const digest = await crypto.subtle.digest('SHA-256', bytes);
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, '0')).join('');
}

function clientIp(request: Request): string {
  return (
    request.headers.get('cf-connecting-ip') ??
    request.headers.get('x-forwarded-for')?.split(',')[0]?.trim() ??
    'unknown'
  );
}

export async function handleCollectorRequest(
  request: Request,
  env: WorkerEnv,
  deps: WorkerDeps = {},
): Promise<Response> {
  const url = new URL(request.url);
  const path = url.pathname.length > 1 ? url.pathname.replace(/\/+$/, '') : url.pathname;
  const origin = request.headers.get('origin');
  const allowed = allowedOrigins(env);
  const originAllowed = origin === null || allowed.includes(origin);
  const baseHeaders = corsHeaders(origin, allowed);

  const method = request.method.toUpperCase();

  if (method === 'OPTIONS') {
    if (!originAllowed) {
      return jsonResponse(403, { ok: false, error: 'Origin not allowed.' }, baseHeaders);
    }
    baseHeaders.set('access-control-allow-methods', 'POST, OPTIONS');
    baseHeaders.set('access-control-allow-headers', 'content-type');
    baseHeaders.set('access-control-max-age', '86400');
    return new Response(null, { status: 204, headers: baseHeaders });
  }

  if (!originAllowed) {
    return jsonResponse(403, { ok: false, error: 'Origin not allowed.' }, baseHeaders);
  }

  if (path === '/health' && method === 'GET') {
    const store = deps.store ?? (env.DB ? new D1ReportStore(env.DB) : null);
    return jsonResponse(200, {
      ok: true,
      service: 'mchose-diagnostics-collector',
      schemaVersion: REPORT_SCHEMA_VERSION,
      storage: store !== null,
    }, baseHeaders);
  }

  if (path !== '/v1/reports') {
    return jsonResponse(404, { ok: false, error: 'Not found.' }, baseHeaders);
  }

  if (method !== 'POST') {
    baseHeaders.set('allow', 'POST, OPTIONS');
    return jsonResponse(405, { ok: false, error: 'Only POST is accepted for reports.' }, baseHeaders);
  }

  const contentType = (request.headers.get('content-type') ?? '').split(';')[0]!.trim().toLowerCase();
  if (contentType !== 'application/json') {
    return jsonResponse(415, { ok: false, error: 'Content-Type must be application/json.' }, baseHeaders);
  }

  const body = await readBodyLimited(request, MAX_REPORT_BODY_BYTES);
  if (!body.ok) {
    return jsonResponse(
      413,
      { ok: false, error: `Report body exceeds ${MAX_REPORT_BODY_BYTES} bytes.` },
      baseHeaders,
    );
  }

  let parsed: unknown;
  try {
    parsed = JSON.parse(body.text);
  } catch {
    return jsonResponse(400, { ok: false, error: 'Request body must be valid JSON.' }, baseHeaders);
  }
  const validated = validateSharedReport(parsed);
  if (!validated.ok) {
    return jsonResponse(
      400,
      {
        ok: false,
        error: 'Report failed schema validation.',
        errors: validated.errors.slice(0, 12),
      },
      baseHeaders,
    );
  }

  const store = deps.store ?? (env.DB ? new D1ReportStore(env.DB) : null);
  if (!store) {
    return jsonResponse(503, { ok: false, error: 'Collector storage is not configured.' }, baseHeaders);
  }

  const now = deps.now ?? defaultNow;
  const current = now();
  const rateMax = parseBoundedInt(env.RATE_LIMIT_MAX, 8, 1, 1000);
  const windowSeconds = parseBoundedInt(env.RATE_LIMIT_WINDOW_SECONDS, 3600, 1, 604800);
  const salt = env.IP_HASH_SALT && env.IP_HASH_SALT.length > 0 ? env.IP_HASH_SALT : 'mchose-diagnostics';
  let ipHash: string;
  try {
    ipHash = deps.hashIp
      ? await deps.hashIp(clientIp(request))
      : await sha256Hex(`${salt}:${clientIp(request)}`);
  } catch {
    return jsonResponse(503, { ok: false, error: 'Collector could not process the request.' }, baseHeaders);
  }

  try {
    const sinceIso = new Date(current.getTime() - windowSeconds * 1000).toISOString();
    const recent = await store.countRecentByIpHash(ipHash, sinceIso);
    if (recent >= rateMax) {
      const limitedHeaders = new Headers(baseHeaders);
      limitedHeaders.set('retry-after', String(windowSeconds));
      return jsonResponse(
        429,
        { ok: false, error: 'Rate limit exceeded. Try again later.' },
        limitedHeaders,
      );
    }

    const id = (deps.randomId ?? defaultRandomId)();
    const receivedAt = current.toISOString();
    await store.save({
      id,
      receivedAt,
      ipHash,
      report: validated.report,
    });
    return jsonResponse(201, { ok: true, id, receivedAt }, baseHeaders);
  } catch (error) {
    const message = error instanceof Error ? error.message : 'unknown storage error';
    console.error(`diagnostics collector storage failure: ${message}`);
    return jsonResponse(503, { ok: false, error: 'Collector storage failed.' }, baseHeaders);
  }
}

export default {
  async fetch(request: Request, env: WorkerEnv): Promise<Response> {
    return handleCollectorRequest(request, env);
  },
};
