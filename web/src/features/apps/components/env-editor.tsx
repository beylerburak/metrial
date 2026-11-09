import { EyeIcon, EyeOffIcon, PlusIcon, Trash2Icon } from "lucide-react"
import { useState } from "react"

import { CopyButton } from "@/components/shared/copy-button"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@/components/ui/input-group"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { appsMessages } from "../messages"
import type { EnvVar } from "../types"

/** One editor row; `stored` marks a secret whose value stays on the server. */
export type EnvRow = {
  id: number
  key: string
  value: string
  secret: boolean
  stored: boolean
}

let nextId = 1

export function toRows(env: EnvVar[]): EnvRow[] {
  return env.map((v) => ({
    id: nextId++,
    key: v.key,
    value: v.value ?? "",
    secret: v.secret,
    stored: v.secret && v.value === null,
  }))
}

/** The API payload: empty secrets that are already stored keep their value (`null`). */
export function toEnv(rows: EnvRow[]): EnvVar[] {
  return rows
    .filter((r) => r.key.trim() !== "")
    .map((r) => ({
      key: r.key.trim(),
      value: r.secret && r.stored && r.value === "" ? null : r.value,
      secret: r.secret,
    }))
}

type EnvEditorProps = {
  rows: EnvRow[]
  onChange: (rows: EnvRow[]) => void
}

const GRID =
  "grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)_auto_auto] items-center gap-2"

/**
 * Key/value editor for environment variables: uppercase column header, mono
 * key/value fields, reveal (secret) or copy (plain) inside the value field, one outline "Add".
 * Secret values are masked and never shown again once saved.
 */
export function EnvEditor({ rows, onChange }: EnvEditorProps) {
  const t = useMessages(appsMessages)
  const p = t.peek
  const [revealed, setRevealed] = useState<Set<number>>(new Set())
  const update = (id: number, patch: Partial<EnvRow>) =>
    onChange(rows.map((r) => (r.id === id ? { ...r, ...patch } : r)))
  const toggleReveal = (id: number) =>
    setRevealed((current) => {
      const next = new Set(current)
      if (!next.delete(id)) next.add(id)
      return next
    })

  return (
    <div className="flex flex-col gap-2">
      {rows.length > 0 ? (
        <div className={cn(GRID, "text-xs text-secondary uppercase")}>
          <span>{p.envKey}</span>
          <span>{p.envValue}</span>
          <span>{p.secret}</span>
          <span className="sr-only">{t.columns.actions}</span>
        </div>
      ) : (
        <p className="text-sm text-secondary">{p.noVars}</p>
      )}
      {rows.map((r, i) => {
        const visible = !r.secret || revealed.has(r.id)
        return (
          <div key={r.id} className={GRID}>
            <Input
              aria-label={`${p.envKey} ${i + 1}`}
              value={r.key}
              onChange={(e) =>
                update(r.id, {
                  key: e.target.value.toUpperCase().replace(/[^A-Z0-9_]/g, "_"),
                })
              }
              className="font-mono"
              placeholder="NODE_ENV"
              autoComplete="off"
              spellCheck={false}
            />
            <InputGroup>
              <InputGroupInput
                aria-label={`${p.envValue} ${r.key || i + 1}`}
                type={visible ? "text" : "password"}
                value={r.value}
                onChange={(e) => update(r.id, { value: e.target.value })}
                className="font-mono"
                placeholder={r.stored ? p.secretKept : ""}
                autoComplete={r.secret ? "new-password" : "off"}
                spellCheck={false}
              />
              {r.value !== "" ? (
                <InputGroupAddon align="inline-end">
                  {r.secret ? (
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-2xs"
                      aria-label={visible ? p.hideValue : p.revealValue}
                      onClick={() => toggleReveal(r.id)}
                    >
                      {visible ? <EyeOffIcon /> : <EyeIcon />}
                    </Button>
                  ) : (
                    <CopyButton
                      value={r.value}
                      label={p.copyValue}
                      copiedLabel={p.copiedValue}
                    />
                  )}
                </InputGroupAddon>
              ) : null}
            </InputGroup>
            <div className="flex justify-center">
              <Switch
                size="sm"
                aria-label={`${p.secret}: ${r.key || i + 1}`}
                checked={r.secret}
                onCheckedChange={(checked) =>
                  update(r.id, {
                    secret: checked,
                    // Turning a stored secret into a plain value needs the value again.
                    stored: checked ? r.stored : false,
                  })
                }
              />
            </div>
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              aria-label={p.removeVar(r.key)}
              onClick={() => onChange(rows.filter((x) => x.id !== r.id))}
            >
              <Trash2Icon />
            </Button>
          </div>
        )
      })}
      <div>
        <Button
          type="button"
          variant="outline"
          size="sm"
          onClick={() =>
            onChange([
              ...rows,
              {
                id: nextId++,
                key: "",
                value: "",
                secret: false,
                stored: false,
              },
            ])
          }
        >
          <PlusIcon />
          {p.addVar}
        </Button>
      </div>
    </div>
  )
}
