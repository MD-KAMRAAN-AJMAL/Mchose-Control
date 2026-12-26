-- Cloudflare D1 schema for the optional MCHOSE diagnostics collector.
-- Apply with:
--   wrangler d1 execute mchose_diagnostics --remote --file=schema.sql
--
-- Only schema-validated reports (no serial numbers, keystrokes, macro names
-- or raw protocol dumps) are stored. The IP hash is used solely for rate
-- limiting; the raw client IP is never persisted.

CREATE TABLE IF NOT EXISTS reports (
  id TEXT PRIMARY KEY,
  received_at TEXT NOT NULL,
  ip_hash TEXT NOT NULL,
  schema_version INTEGER NOT NULL,
  site_version TEXT NOT NULL,
  status TEXT NOT NULL,
  transport TEXT NOT NULL,
  model_id TEXT NOT NULL,
  model_verified INTEGER NOT NULL,
  payload_json TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_reports_ip_received
  ON reports (ip_hash, received_at);

CREATE INDEX IF NOT EXISTS idx_reports_received
  ON reports (received_at);
