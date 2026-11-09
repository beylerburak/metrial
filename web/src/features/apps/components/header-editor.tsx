import { PlusIcon, Trash2Icon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { appsMessages } from "../messages"
import type { ResponseHeader } from "../types"

/** One editor row (the id keeps React keys stable while rows are removed). */
export type HeaderRow = { id: number; name: string; value: string }

let nextId = 1

export function toHeaderRows(headers: ResponseHeader[]): HeaderRow[] {
  return headers.map((h) => ({ id: nextId++, ...h }))
}

/** The API payload: rows without a name or value are dropped. */
export function toHeaders(rows: HeaderRow[]): ResponseHeader[] {
  return rows
    .filter((r) => r.name !== "" && r.value.trim() !== "")
    .map((r) => ({ name: r.name, value: r.value.trim() }))
}

type HeaderEditorProps = {
  rows: HeaderRow[]
  onChange: (rows: HeaderRow[]) => void
  /** Allowlisted header names from the server. */
  names: string[]
}

const GRID =
  "grid grid-cols-[minmax(0,5fr)_minmax(0,6fr)_auto] items-center gap-2"

/** Name/value list like the environment editor; names come from the server's allowlist. */
export function HeaderEditor({ rows, onChange, names }: HeaderEditorProps) {
  const t = useMessages(appsMessages)
  const p = t.peek
  const update = (id: number, patch: Partial<HeaderRow>) =>
    onChange(rows.map((r) => (r.id === id ? { ...r, ...patch } : r)))
  const used = new Set(rows.map((r) => r.name))
  const free = names.filter((n) => !used.has(n))

  return (
    <div className="flex flex-col gap-2">
      {rows.length > 0 ? (
        <div className={cn(GRID, "text-xs text-secondary uppercase")}>
          <span>{p.headerName}</span>
          <span>{p.headerValue}</span>
          <span className="sr-only">{t.columns.actions}</span>
        </div>
      ) : (
        <p className="text-sm text-secondary">{p.noHeaders}</p>
      )}
      {rows.map((r, i) => (
        <div key={r.id} className={GRID}>
          <Select
            value={r.name}
            onValueChange={(name) => update(r.id, { name })}
          >
            <SelectTrigger
              aria-label={`${p.headerName} ${i + 1}`}
              className="w-full min-w-0"
            >
              <SelectValue placeholder={p.headerPick} />
            </SelectTrigger>
            <SelectContent>
              {names
                .filter((n) => n === r.name || !used.has(n))
                .map((n) => (
                  <SelectItem key={n} value={n}>
                    {n}
                  </SelectItem>
                ))}
            </SelectContent>
          </Select>
          <Input
            aria-label={`${p.headerValue} ${r.name || i + 1}`}
            value={r.value}
            onChange={(e) => update(r.id, { value: e.target.value })}
            className="font-mono"
            placeholder={PLACEHOLDERS[r.name] ?? ""}
            autoComplete="off"
            spellCheck={false}
          />
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label={p.removeHeader(r.name)}
            onClick={() => onChange(rows.filter((x) => x.id !== r.id))}
          >
            <Trash2Icon />
          </Button>
        </div>
      ))}
      <div>
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={free.length === 0}
          onClick={() =>
            onChange([
              ...rows,
              { id: nextId++, name: free[0] ?? "", value: "" },
            ])
          }
        >
          <PlusIcon />
          {p.addHeader}
        </Button>
      </div>
    </div>
  )
}

/** Example values, shown as placeholders. */
const PLACEHOLDERS: Record<string, string> = {
  "Content-Security-Policy": "default-src 'self'",
  "Content-Security-Policy-Report-Only": "default-src 'self'",
  "Cross-Origin-Embedder-Policy": "require-corp",
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Resource-Policy": "same-origin",
  "Origin-Agent-Cluster": "?1",
  "Permissions-Policy": "camera=(), microphone=(), geolocation=()",
  "Referrer-Policy": "strict-origin-when-cross-origin",
  "Strict-Transport-Security": "max-age=31536000; includeSubDomains",
  "X-Content-Type-Options": "nosniff",
  "X-Frame-Options": "SAMEORIGIN",
  "X-Permitted-Cross-Domain-Policies": "none",
  "X-Robots-Tag": "noindex, nofollow",
}
