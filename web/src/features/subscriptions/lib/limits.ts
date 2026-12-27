import type { OwnLimits } from "../types"

const MB_PER_GB = 1024

/** What the limits dialog holds: text as typed; empty = the plan's, else unlimited. */
export type LimitsForm = { memory: string; cpu: string; disk: string }

/** At most two decimals, without trailing zeros. */
const short = (n: number) => String(Math.round(n * 100) / 100)

/** The own limits as the dialog shows them: memory in MB, CPU in cores, disk in GB. */
export function toLimitsForm(own: OwnLimits, hasPlan: boolean): LimitsForm {
  // Without a plan 0 and "not set" mean the same: unlimited, an empty field.
  const text = (value: number | null, divisor: number) =>
    value === null || (value === 0 && !hasPlan) ? "" : short(value / divisor)
  return {
    memory: text(own.memory_mb, 1),
    cpu: text(own.cpu_percent, 100),
    disk: text(own.disk_mb, MB_PER_GB),
  }
}

/**
 * The payload for the changed fields only, so a value the dialog rounds (or another surface set)
 * stays as it is; null when nothing changed.
 */
export function toLimitChanges(
  form: LimitsForm,
  initial: LimitsForm
): Partial<OwnLimits> | null {
  const read = (text: string, factor: number) => {
    if (text.trim() === "") return null
    const value = Number(text)
    // A small positive value must not round down to 0, which means unlimited.
    return value > 0 ? Math.max(1, Math.round(value * factor)) : 0
  }
  const changes: Partial<OwnLimits> = {}
  if (form.memory !== initial.memory) changes.memory_mb = read(form.memory, 1)
  if (form.cpu !== initial.cpu) changes.cpu_percent = read(form.cpu, 100)
  if (form.disk !== initial.disk) changes.disk_mb = read(form.disk, MB_PER_GB)
  return Object.keys(changes).length > 0 ? changes : null
}
