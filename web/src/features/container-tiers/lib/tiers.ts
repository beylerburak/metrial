import type { ContainerTier } from "../types"

/** Mirrors `STANDARD_CAPS` in src/hosting/container/tier.rs. */
export const STANDARD_CAPS = [
  "AUDIT_WRITE",
  "CHOWN",
  "DAC_OVERRIDE",
  "FOWNER",
  "FSETID",
  "KILL",
  "MKNOD",
  "NET_ADMIN",
  "NET_BIND_SERVICE",
  "NET_RAW",
  "SETFCAP",
  "SETGID",
  "SETPCAP",
  "SETUID",
]

/** Mirrors `EXTENDED_CAPS`. */
export const EXTENDED_CAPS = ["SYS_ADMIN", "SYS_CHROOT", "SYS_PTRACE"]

/** Mirrors `EXTENDED_DEVICES` (at their own path inside the container). */
export const EXTENDED_DEVICES = ["/dev/net/tun", "/dev/fuse"]

const RANK: Record<ContainerTier, number> = {
  standard: 0,
  extended: 1,
  trusted: 2,
}

export function isTier(value: unknown): value is ContainerTier {
  return typeof value === "string" && value in RANK
}

/** Whether `need` fits under `ceiling`. */
export function tierAllows(ceiling: ContainerTier, need: ContainerTier) {
  return RANK[need] <= RANK[ceiling]
}

export function maxTier(a: ContainerTier, b: ContainerTier): ContainerTier {
  return RANK[a] >= RANK[b] ? a : b
}

/** The tier a capability needs (`CAP_` prefix optional). */
export function capTier(cap: string): ContainerTier {
  const c = cap.trim().toUpperCase().replace(/^CAP_/, "")
  if (STANDARD_CAPS.includes(c)) return "standard"
  if (EXTENDED_CAPS.includes(c)) return "extended"
  return "trusted"
}

/** The tier a `HOST[:CONTAINER[:PERMS]]` device needs. */
export function deviceTier(device: string): ContainerTier {
  const [host, second] = device.trim().split(":")
  const container = second?.startsWith("/") ? second : host
  return EXTENDED_DEVICES.includes(host) && host === container
    ? "extended"
    : "trusted"
}

/** What container settings need: the server computes the same in `Security::required`. */
export function requiredTier({
  capAdd,
  devices,
  unmask,
}: {
  capAdd: string[]
  devices: string[]
  unmask: boolean
}): ContainerTier {
  let tier: ContainerTier = unmask ? "extended" : "standard"
  for (const c of capAdd) tier = maxTier(tier, capTier(c))
  for (const d of devices) tier = maxTier(tier, deviceTier(d))
  return tier
}
