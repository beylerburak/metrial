import type { FileEntry } from "../types"

/** `drwxr-xr-x` */
export function modeString(entry: Pick<FileEntry, "kind" | "mode">): string {
  const kind =
    entry.kind === "directory" ? "d" : entry.kind === "symlink" ? "l" : "-"
  const bits = [...Array(9)]
    .map((_, i) => (entry.mode & (0o400 >> i) ? "rwx"[i % 3] : "-"))
    .join("")
  return kind + bits
}

/** `644` */
export function modeOctal(mode: number): string {
  return (mode & 0o777).toString(8).padStart(3, "0")
}

export function formatBytes(bytes: number, locale: string): string {
  const units = ["B", "KB", "MB", "GB", "TB"]
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit++
  }
  const number = new Intl.NumberFormat(locale, {
    maximumFractionDigits: unit === 0 ? 0 : 1,
  }).format(value)
  return `${number} ${units[unit]}`
}
