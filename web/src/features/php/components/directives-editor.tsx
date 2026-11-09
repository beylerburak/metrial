import { PlusIcon, Trash2Icon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"

import { phpMessages } from "../messages"

export type DirectiveRow = { id: number; key: string; value: string }

let nextId = 1

export function newDirectiveRow(key = "", value = ""): DirectiveRow {
  return { id: nextId++, key, value }
}

/** `key = value` lines (the API's `directives` text) to editable rows. */
export function parseDirectives(text: string): DirectiveRow[] {
  return text
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line !== "")
    .map((line) => {
      const at = line.indexOf("=")
      return at < 0
        ? newDirectiveRow(line, "")
        : newDirectiveRow(line.slice(0, at).trim(), line.slice(at + 1).trim())
    })
}

/** Rows back to `key = value` lines; rows without a key are dropped. */
export function serializeDirectives(rows: DirectiveRow[]): string {
  return rows
    .filter((row) => row.key.trim() !== "")
    .map((row) => `${row.key.trim()} = ${row.value.trim()}`)
    .join("\n")
}

/** Key/value list of additional directives, like environment variables. */
export function DirectivesEditor({
  rows,
  allowed,
  onChange,
  error,
}: {
  rows: DirectiveRow[]
  allowed: string[]
  onChange: (rows: DirectiveRow[]) => void
  /** Server message for the directives field; rows whose key it names are marked. */
  error?: string | null
}) {
  const t = useMessages(phpMessages)

  const named = error ? rows.some((r) => r.key && error.includes(r.key)) : false
  const invalidRow = (row: DirectiveRow) =>
    !!error && (named ? !!row.key && error.includes(row.key) : true)

  function update(id: number, patch: Partial<DirectiveRow>) {
    onChange(rows.map((row) => (row.id === id ? { ...row, ...patch } : row)))
  }

  return (
    <div className="flex flex-col gap-2">
      <datalist id="php-directive-keys">
        {allowed.map((key) => (
          <option key={key} value={key} />
        ))}
      </datalist>
      {rows.length === 0 ? (
        <p className="py-2 text-sm text-secondary">{t.directivesEmpty}</p>
      ) : null}
      {rows.map((row) => (
        <div
          key={row.id}
          className="grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)_2.25rem] items-center gap-2"
        >
          <Input
            aria-label={t.directiveKey}
            aria-invalid={invalidRow(row) || undefined}
            list="php-directive-keys"
            value={row.key}
            placeholder="max_input_time"
            className="font-mono"
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
            onChange={(e) => update(row.id, { key: e.target.value })}
          />
          <Input
            aria-label={t.directiveValue}
            aria-invalid={invalidRow(row) || undefined}
            value={row.value}
            placeholder="120"
            className="font-mono"
            autoComplete="off"
            spellCheck={false}
            onChange={(e) => update(row.id, { value: e.target.value })}
          />
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label={t.directiveRemove(row.key)}
            onClick={() => onChange(rows.filter((r) => r.id !== row.id))}
          >
            <Trash2Icon strokeWidth={1.5} />
          </Button>
        </div>
      ))}
    </div>
  )
}

/** The "+ Add" button of the directives section header. */
export function AddDirectiveButton({ onClick }: { onClick: () => void }) {
  const t = useMessages(phpMessages)
  return (
    <Button type="button" variant="outline" size="sm" onClick={onClick}>
      <PlusIcon strokeWidth={1.5} />
      {t.directiveAdd}
    </Button>
  )
}
