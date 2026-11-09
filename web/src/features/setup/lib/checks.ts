import type { DnsState, PtrState } from "../types"

export type Level = "ok" | "warn" | "fail" | "info"

export const dnsLevel: Record<DnsState, Level> = {
  points_here: "ok",
  elsewhere: "fail",
  missing: "fail",
  unknown: "warn",
}

export const ptrLevel: Record<PtrState, Level> = {
  match: "ok",
  mismatch: "fail",
  missing: "fail",
  private_ip: "info",
  no_address: "warn",
  no_name: "warn",
}

/** RFC 1918, CGNAT/Tailscale, loopback, link-local and IPv6 ULA/link-local: for the NAT note. */
export function isPrivateAddress(value: string): boolean {
  const ip = value.trim().toLowerCase()
  if (!ip) return false
  if (ip.includes(":")) {
    return /^(f[cd]|fe[89ab]|::1$)/.test(ip)
  }
  const o = ip.split(".").map(Number)
  if (o.length !== 4 || o.some((n) => Number.isNaN(n))) return false
  return (
    o[0] === 10 ||
    o[0] === 127 ||
    (o[0] === 172 && o[1] >= 16 && o[1] <= 31) ||
    (o[0] === 192 && o[1] === 168) ||
    (o[0] === 169 && o[1] === 254) ||
    (o[0] === 100 && o[1] >= 64 && o[1] <= 127)
  )
}
