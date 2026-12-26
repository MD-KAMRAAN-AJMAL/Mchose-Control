// Runtime configuration for the static site. Do not put secrets in this file.
//
// endpoint: URL of the optional diagnostics collector (Cloudflare Worker).
// Leave empty ("") to run in local-only mode. The Report page still shows
// results and Copy/Download JSON, while sharing stays unavailable.
window.MCHOSE_DIAGNOSTICS_CONFIG = {
  endpoint: "https://mchose-diagnostics-collector.notajju.workers.dev",
};
