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

function stripTrailingSlashes(value: string): string {
  return value.replace(/\/+$/, '');
}

/** Returns the normalized collector base URL, or null when not configured/invalid. */
export function configuredEndpoint(): string | null {
  const raw = readSiteConfig().endpoint;
  if (typeof raw !== 'string') return null;
  const trimmed = stripTrailingSlashes(raw.trim());
  if (trimmed.length === 0) return null;
  try {
    const url = new URL(trimmed);
    const loopback =
      url.hostname === 'localhost' ||
      url.hostname === '127.0.0.1' ||
      url.hostname === '[::1]';
    if (url.protocol !== 'https:' && !(url.protocol === 'http:' && loopback)) return null;
    if (url.username || url.password) return null;
    return `${url.origin}${stripTrailingSlashes(url.pathname)}`;
  } catch {
    return null;
  }
}

export function shareUrlFor(endpoint: string): string {
  return `${stripTrailingSlashes(endpoint)}/v1/reports`;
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

const COLLECTOR_STATUS_MESSAGES: Readonly<Record<number, string>> = {
  413: 'This report is too large to share. Use Copy report or Download report instead.',
  429: 'Too many shares from this network. Please wait a while and try again.',
  403: "Sharing isn't allowed from this page right now.",
  415: "The sharing service couldn't read this report. Please try again.",
  503: "Sharing isn't available right now. Please try again later.",
  400: "The sharing service couldn't accept this report. Please try again.",
};

const UNEXPECTED_SHARE_RESPONSE_MESSAGE =
  "The sharing service gave an unexpected answer. Please try again.";

async function collectorError(response: Response): Promise<string> {
  return (
    COLLECTOR_STATUS_MESSAGES[response.status] ??
    "The sharing service couldn't accept this report. Please try again later."
  );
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
  } catch {
    throw new Error("Couldn't reach the sharing service. Check your internet connection and try again.");
  }
  if (!response.ok) {
    throw new Error(await collectorError(response));
  }
  let payload: unknown;
  try {
    payload = await response.json();
  } catch {
    throw new Error(UNEXPECTED_SHARE_RESPONSE_MESSAGE);
  }
  const obj = payload as { ok?: unknown; id?: unknown; receivedAt?: unknown };
  if (obj.ok !== true || typeof obj.id !== 'string' || obj.id.length === 0) {
    throw new Error(UNEXPECTED_SHARE_RESPONSE_MESSAGE);
  }
  return {
    id: obj.id,
    receivedAt: typeof obj.receivedAt === 'string' ? obj.receivedAt : null,
  };
}
