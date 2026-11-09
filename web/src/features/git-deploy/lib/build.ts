import type { BuildSettingsInput, BuildVariable, EnvInput } from "../types"

export type VariableRow = {
  id: number
  key: string
  value: string
  secret: boolean
  /** A secret whose stored value the form never saw; an empty value keeps it. */
  stored: boolean
}

let nextId = 0

export function newVariableRow(): VariableRow {
  nextId += 1
  return { id: nextId, key: "", value: "", secret: false, stored: false }
}

/** Editable rows for the stored variables (secret values stay empty). */
export function rowsFrom(settings: { env: BuildVariable[] }): VariableRow[] {
  return settings.env.map((v) => ({
    ...newVariableRow(),
    key: v.key,
    value: v.value ?? "",
    secret: v.secret,
    stored: v.value === null,
  }))
}

/** Variables for a request; rows without a name are dropped, untouched secrets keep their value. */
export function toEnvInput(rows: VariableRow[]): EnvInput[] {
  return rows
    .filter((row) => row.key.trim() !== "")
    .map((row) =>
      row.stored && row.value === ""
        ? { key: row.key.trim(), secret: row.secret }
        : { key: row.key.trim(), value: row.value, secret: row.secret }
    )
}

export function toInput(
  command: string,
  publishDir: string,
  rows: VariableRow[]
): BuildSettingsInput {
  return {
    command: command.trim() === "" ? null : command.trim(),
    publish_dir: publishDir.trim() === "" ? "." : publishDir.trim(),
    env: toEnvInput(rows),
  }
}
