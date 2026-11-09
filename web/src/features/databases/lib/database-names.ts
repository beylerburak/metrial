import type { ServerDatabase } from "../types"

/** Names shown before "and N more". */
const NAMES_SHOWN = 8

/** `name (domain)` for at most eight databases, then `more(rest)`. */
export function databaseLabels(
  databases: ServerDatabase[],
  more: (n: number) => string
): string[] {
  const shown = databases
    .slice(0, NAMES_SHOWN)
    .map((d) => `${d.name} (${d.domain})`)
  return databases.length > NAMES_SHOWN
    ? [...shown, more(databases.length - NAMES_SHOWN)]
    : shown
}

/** The same, as one comma-separated line. */
export function databaseNames(
  databases: ServerDatabase[],
  more: (n: number) => string
): string {
  return databaseLabels(databases, more).join(", ")
}
