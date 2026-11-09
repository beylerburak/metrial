/**
 * Is a name a registrable (apex) domain like `example.com` or `example.com.tr`, or a host
 * under one (`shop.example.com`)? Decides whether `www.<name>` is served by default.
 *
 * Mirrors `src/hosting/apex.rs`: keep `MULTI_LABEL_SUFFIXES` and `isApex` in sync with it
 * (and with `migrations/0037_www_and_exact_routes.sql`).
 */

/** Two-label public suffixes (same list as the server). */
// prettier-ignore
const MULTI_LABEL_SUFFIXES = new Set([
  // Turkey
  "com.tr", "net.tr", "org.tr", "gen.tr", "biz.tr", "info.tr", "web.tr", "av.tr", "bel.tr",
  "dr.tr", "edu.tr", "gov.tr", "k12.tr", "name.tr", "pol.tr", "tel.tr", "tsk.tr", "tv.tr",
  "kep.tr", "bbs.tr",
  // United Kingdom
  "co.uk", "org.uk", "me.uk", "ltd.uk", "plc.uk", "net.uk", "ac.uk", "gov.uk", "sch.uk",
  // Elsewhere
  "com.au", "net.au", "org.au", "edu.au", "gov.au", "id.au", "co.nz", "net.nz", "org.nz",
  "co.jp", "ne.jp", "or.jp", "ac.jp", "go.jp", "co.kr", "or.kr", "com.cn", "net.cn",
  "org.cn", "com.hk", "com.tw", "com.sg", "com.my", "co.id", "com.ph", "com.vn", "co.th",
  "co.in", "net.in", "org.in", "com.pk", "co.il", "com.sa", "com.eg", "co.za", "org.za",
  "com.ng", "co.ke", "com.br", "net.br", "org.br", "com.ar", "com.mx", "com.co", "com.pe",
  "com.ua", "com.pl", "net.pl", "co.at", "or.at", "com.cy", "com.gr", "com.es", "com.pt",
  "co.ro", "com.ro",
])

/** `example.com`, `example.com.tr`: what a registrar sells, so `www.<name>` is usual. */
export function isApex(name: string): boolean {
  const trimmed = name.trim().toLowerCase().replace(/\.+$/, "")
  const labels = trimmed.split(".")
  if (labels.length < 2 || labels.some((l) => l === "")) return false
  if (labels.length === 2) return !MULTI_LABEL_SUFFIXES.has(trimmed)
  const suffix = labels.slice(-2).join(".")
  return labels.length === 3 && MULTI_LABEL_SUFFIXES.has(suffix)
}

/** Whether a new domain of this kind serves `www.<name>` unless told otherwise. */
export function defaultWww(name: string, kind: string): boolean {
  return kind !== "subdomain" && isApex(name)
}
