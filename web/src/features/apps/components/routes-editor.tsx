import { PlusIcon, Trash2Icon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { appsMessages } from "../messages"
import type { ProcessRoute } from "../types"

export type RouteRow = {
  id: number
  path: string
  strip: boolean
  exact: boolean
}

let nextId = 1

/** `= /health` (the server's shorthand) is shown as path `/health` with Exact on. */
function splitExact(path: string): { path: string; exact: boolean } {
  const trimmed = path.trim()
  return trimmed.startsWith("=")
    ? { path: trimmed.slice(1).trim(), exact: true }
    : { path: trimmed, exact: false }
}

export function toRouteRows(routes: ProcessRoute[]): RouteRow[] {
  return routes.map((r) => {
    const split = splitExact(r.path)
    const exact = split.exact || Boolean(r.exact)
    return {
      id: nextId++,
      path: split.path,
      strip: exact ? false : r.strip_prefix,
      exact,
    }
  })
}

/** Rows to the API shape; empty paths are dropped, exact routes never strip. */
export function toProcessRoutes(rows: RouteRow[]): ProcessRoute[] {
  return rows
    .filter((r) => r.path.trim() !== "")
    .map((r) => {
      const split = splitExact(r.path)
      const exact = r.exact || split.exact
      return { path: split.path, strip_prefix: exact ? false : r.strip, exact }
    })
}

const GRID = "grid grid-cols-[minmax(0,1fr)_auto_auto_auto] items-center gap-2"

/**
 * Paths nginx sends to a process: path field, "exact" and "strip prefix" switches, remove.
 * Exact routes match only that path, so their strip switch is off and disabled.
 */
export function RoutesEditor({
  rows,
  onChange,
  disabled,
}: {
  rows: RouteRow[]
  onChange: (rows: RouteRow[]) => void
  disabled?: boolean
}) {
  const t = useMessages(appsMessages)
  const d = t.processes.dialog
  const update = (id: number, patch: Partial<RouteRow>) =>
    onChange(rows.map((r) => (r.id === id ? { ...r, ...patch } : r)))

  return (
    <div className="flex flex-col gap-2">
      {rows.length > 0 ? (
        <div className={cn(GRID, "text-xs text-secondary uppercase")}>
          <span>{d.routePath}</span>
          <span title={d.exactHint}>{d.exact}</span>
          <span>{d.stripPrefix}</span>
          <span className="sr-only">{t.columns.actions}</span>
        </div>
      ) : null}
      {rows.map((r, i) => (
        <div key={r.id} className={GRID}>
          <Input
            aria-label={`${d.routePath} ${i + 1}`}
            value={r.path}
            onChange={(e) => {
              // Typing the `= /health` shorthand switches Exact on (and strip off).
              const value = e.target.value
              update(
                r.id,
                value.trim().startsWith("=")
                  ? { path: value, exact: true, strip: false }
                  : { path: value },
              )
            }}
            className="font-mono"
            placeholder={r.exact ? "/health" : "/api/"}
            autoComplete="off"
            spellCheck={false}
            disabled={disabled}
          />
          <div className="flex justify-center">
            <Switch
              size="sm"
              aria-label={`${d.exact}: ${r.path || i + 1}`}
              title={d.exactHint}
              checked={r.exact}
              onCheckedChange={(checked) =>
                update(
                  r.id,
                  checked ? { exact: true, strip: false } : { exact: false }
                )
              }
              disabled={disabled}
            />
          </div>
          <div className="flex justify-center">
            <Switch
              size="sm"
              aria-label={`${d.stripPrefix}: ${r.path || i + 1}`}
              checked={r.strip}
              onCheckedChange={(checked) => update(r.id, { strip: checked })}
              disabled={disabled || r.exact}
            />
          </div>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label={d.removeRoute(r.path)}
            disabled={disabled}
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
          disabled={disabled}
          onClick={() =>
            onChange([
              ...rows,
              { id: nextId++, path: "", strip: false, exact: false },
            ])
          }
        >
          <PlusIcon />
          {d.addRoute}
        </Button>
      </div>
    </div>
  )
}
