/**
 * Optional diagnostics sharing client.
 *
 * Sharing is off by default: an endpoint is supplied at deploy time through
 * `public/config.js` (no secrets in the static bundle). Nothing is sent until
 * the user ticks the explicit consent box and presses the share button.
 */

import type { SharedDiagnosticReport } from '../../shared/report';
import { serializeSharedReport } from './diagnostics';

export interface DiagnosticsConfig {
  endpoint?: string;
}

export function readSiteConfig(): DiagnosticsConfig {
  if (typeof window === 'undefined') return {};
  return window.MCHOSE_DIAGNOSTICS_CONFIG ?? {};
}

/** Returns the normalized collector base URL, or null when not configured/invalid. */
export function configuredEndpoint(): string | null {
  const raw = readSiteConfig().endpoint;
  if (typeof raw !== 'string') return null;
  const trimmed = raw.trim().replace(/\/+$/, '');
  if (trimmed.length === 0) return null;
  try {
    const url = new URL(trimmed);
    const loopback =
      url.hostname === 'localhost' ||
      url.hostname === '127.0.0.1' ||
      url.hostname === '[::1]' ||
      url.hostname === '::1';
    if (url.protocol !== 'https:' && !(url.protocol === 'http:' && loopback)) return null;
    if (url.username || url.password) return null;
    return `${url.origin}${url.pathname.replace(/\/+$/, '')}`;
  } catch {
    return null;
  }
}

export function shareUrlFor(endpoint: string): string {
  return `${endpoint.replace(/\/+$/, '')}/v1/reports`;
}

export function endpointHost(endpoint: string): string {
  try {
    return new URL(endpoint).host;
  } catch {
    return endpoint;
  }
}

export interface ShareSuccess {
  id: string;
  receivedAt: string | null;
}

export type ShareFetch = (
  input: string,
  init: RequestInit,
) => Promise<Response>;

const MAX_ERROR_CHARS = 240;

function shortMessage(value: unknown, fallback: string): string {
  if (typeof value === 'string' && value.trim().length > 0) {
    return value.trim().slice(0, MAX_ERROR_CHARS);
  }
  return fallback;
}

async function collectorError(response: Response): Promise<string> {
  let detail: string | null = null;
  try {
    const payload = (await response.json()) as { error?: unknown; errors?: unknown };
    if (typeof payload.error === 'string') detail = payload.error;
    else if (Array.isArray(payload.errors) && typeof payload.errors[0] === 'string') {
      detail = payload.errors[0];
    }
  } catch {
    // Non-JSON error bodies fall back to the status-specific message below.
  }
  if (response.status === 413) {
    return 'Report exceeds the collector size limit (16 KiB).';
  }
  if (response.status === 429) {
    return detail
      ? `Collector rate limit reached: ${detail}`
      : 'Collector rate limit reached. Wait a while before sharing again.';
  }
  if (response.status === 403) {
    return detail
      ? `Collector refused this site origin: ${detail}`
      : 'Collector refused this site origin.';
  }
  if (response.status === 415) return 'Collector requires application/json.';
  if (response.status === 503) {
    return detail
      ? `Collector storage is unavailable: ${detail}`
      : 'Collector storage is not configured.';
  }
  if (response.status === 400) {
    return detail ? `Collector rejected the report: ${detail}` : 'Collector rejected the report.';
  }
  return detail
    ? `Collector error (HTTP ${response.status}): ${detail}`
    : `Collector error (HTTP ${response.status}).`;
}

export async function submitSharedReport(
  endpoint: string,
  report: SharedDiagnosticReport,
  fetchImpl: ShareFetch = (input, init) => fetch(input, init),
  signal?: AbortSignal,
): Promise<ShareSuccess> {
  const body = serializeSharedReport(report);
  let response: Response;
  try {
    response = await fetchImpl(shareUrlFor(endpoint), {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body,
      credentials: 'omit',
      mode: 'cors',
      ...(signal ? { signal } : {}),
    });
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    throw new Error(`Could not reach the diagnostics collector: ${shortMessage(message, 'network error')}`);
  }
  if (!response.ok) {
    throw new Error(await collectorError(response));
  }
  let payload: unknown;
  try {
    payload = await response.json();
  } catch {
    throw new Error('Collector returned a non-JSON response.');
  }
  const obj = payload as { ok?: unknown; id?: unknown; receivedAt?: unknown };
  if (obj.ok !== true || typeof obj.id !== 'string' || obj.id.length === 0) {
    throw new Error('Collector returned an unexpected response.');
  }
  return {
    id: obj.id,
    receivedAt: typeof obj.receivedAt === 'string' ? obj.receivedAt : null,
  };
}
