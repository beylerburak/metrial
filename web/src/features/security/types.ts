export type Rule = {
  port: number
  protocol: string
  cidr: string
  action: string
}
export type Firewall = {
  enabled: boolean
  mail: boolean
  panel_port: number
  panel_allowlist: string[]
  rules: Rule[]
}
export type FirewallView = {
  settings: Firewall
  active: boolean
  pending: string | null
  deadline: number | null
}
export type BruteForce = {
  enabled: boolean
  threshold: number
  window_seconds: number
  ban_seconds: number
  allowlist: string[]
}
export type BanView = {
  settings: BruteForce
  bans: { ip: string; source: string; expires_at: string }[]
}
export type Overview = {
  score: number
  checks: { key: string; passed: boolean; count: number; fix: string }[]
}
export type ProtectionLevel = "off" | "normal" | "strict" | "custom"
export type Protection = {
  level: ProtectionLevel
  rate: number | null
  burst: number | null
  allow: string[]
  deny: string[]
  headers: boolean
  csp: string | null
  block_exploits: boolean
  block_xmlrpc: boolean
}
export type BasicAuth = { paths: string[]; username: string }
export type BlockMatch = "exact" | "prefix"
export type NewBlockRule = {
  path: string
  match: BlockMatch
  extension?: string
  status: 403 | 404
}
export type BlockRuleView = {
  id: number
  path: string
  match: BlockMatch
  extension: string | null
  status: number
  note: string
  created_at: string
}
export type RewriteMatch = "exact" | "prefix" | "regex"
export type RewriteAction = "rewrite" | "redirect"
export type RedirectStatus = 301 | 302 | 307 | 308
export type NewRewriteRule = {
  match: RewriteMatch
  pattern: string
  action: RewriteAction
  target: string
  status?: RedirectStatus
  keep_query: boolean
  position?: number
}
export type RewriteRuleView = {
  id: number
  position: number
  match: RewriteMatch
  pattern: string
  action: RewriteAction
  target: string
  status: number | null
  keep_query: boolean
  note: string
  created_at: string
}
export type TranslatedRewrite = {
  match: RewriteMatch
  pattern: string
  action: RewriteAction
  target: string
  status?: number
  keep_query: boolean
  note: string
}
export type TranslatedBlock = {
  path: string
  match: BlockMatch
  extension?: string
  status: number
  note: string
}
export type HtaccessPreview = {
  domain: string
  files: string[]
  blocks: TranslatedBlock[]
  rewrites: TranslatedRewrite[]
  skipped: string[]
  review: string[]
  applied: boolean
  added_blocks: number
  added_rewrites: number
}
