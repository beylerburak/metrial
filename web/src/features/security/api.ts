import { apiRequest } from "@/lib/api-client"
import type {
  Firewall,
  FirewallView,
  BanView,
  BruteForce,
  Overview,
  Protection,
  BasicAuth,
  BlockRuleView,
  NewBlockRule,
  HtaccessPreview,
  NewRewriteRule,
  RewriteRuleView,
} from "./types"
export const getOverview = () => apiRequest<Overview>("/security/overview")
export const getFirewall = () => apiRequest<FirewallView>("/firewall")
export const applyFirewall = (body: Firewall) =>
  apiRequest<FirewallView>("/firewall", { method: "PUT", body })
export const confirmFirewall = (generation: string) =>
  apiRequest<FirewallView>("/firewall/confirm", {
    method: "POST",
    body: { generation },
  })
export const getBans = () => apiRequest<BanView>("/bans")
export const configureBans = (body: BruteForce) =>
  apiRequest<BanView>("/bans/config", { method: "PUT", body })
export const addBan = (ip: string, seconds: number) =>
  apiRequest<BanView>("/bans", { method: "POST", body: { ip, seconds } })
export const removeBan = (ip: string) =>
  apiRequest<BanView>("/bans", { method: "DELETE", body: { ip } })
export const getProtection = (id: number) =>
  apiRequest<Protection>(`/domains/${id}/protection`)
export const setProtection = (id: number, body: Protection) =>
  apiRequest<Protection>(`/domains/${id}/protection`, { method: "PUT", body })
export const getBasicAuth = (id: number) =>
  apiRequest<BasicAuth | null>(`/domains/${id}/protection/auth`)
export const setBasicAuth = (
  id: number,
  body: BasicAuth & { password: string }
) =>
  apiRequest<BasicAuth>(`/domains/${id}/protection/auth`, {
    method: "PUT",
    body,
  })
export const removeBasicAuth = (id: number) =>
  apiRequest<null>(`/domains/${id}/protection/auth`, { method: "DELETE" })
export const getBlockRules = (id: number) =>
  apiRequest<BlockRuleView[]>(`/domains/${id}/protection/blocks`)
export const addBlockRule = (id: number, body: NewBlockRule) =>
  apiRequest<BlockRuleView>(`/domains/${id}/protection/blocks`, {
    method: "POST",
    body,
  })
export const removeBlockRule = (id: number, rule: number) =>
  apiRequest<BlockRuleView[]>(`/domains/${id}/protection/blocks/${rule}`, {
    method: "DELETE",
  })
export const getRewriteRules = (id: number) =>
  apiRequest<RewriteRuleView[]>(`/domains/${id}/protection/rewrites`)
export const addRewriteRule = (id: number, body: NewRewriteRule) =>
  apiRequest<RewriteRuleView>(`/domains/${id}/protection/rewrites`, {
    method: "POST",
    body,
  })
export const removeRewriteRule = (id: number, rule: number) =>
  apiRequest<RewriteRuleView[]>(`/domains/${id}/protection/rewrites/${rule}`, {
    method: "DELETE",
  })
export const importHtaccess = (id: number, apply: boolean) =>
  apiRequest<HtaccessPreview>(`/domains/${id}/protection/rewrites/import`, {
    method: "POST",
    body: { apply },
  })
