import type { RunStatus } from "../types"

/** Run is still in flight: the UI polls while any run is. */
export function isActive(status: RunStatus): boolean {
  return status === "queued" || status === "running"
}

/** Bytes as MB/GB with one decimal ("612 MB", "1.4 GB"); locale decides the separator. */
export function formatBytes(bytes: number, locale: string): string {
  const mb = bytes / (1024 * 1024)
  const numbers = new Intl.NumberFormat(locale, { maximumFractionDigits: 1 })
  if (mb >= 1024) return `${numbers.format(mb / 1024)} GB`
  if (mb < 1) return "<1 MB"
  return `${new Intl.NumberFormat(locale, { maximumFractionDigits: 0 }).format(mb)} MB`
}

/** Where the panel's key goes on the source server. */
export function authorizedKeysPath(username: string): string {
  return username === "root"
    ? "/root/.ssh/authorized_keys"
    : `/home/${username}/.ssh/authorized_keys`
}

/** One-line command that adds the key (single quotes in the key cannot occur in OpenSSH keys). */
export function authorizeCommand(publicKey: string, username: string): string {
  return `echo '${publicKey}' >> ${authorizedKeysPath(username)}`
}
