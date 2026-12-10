import { Spinner } from "@/components/ui/spinner"
import { Button } from "@/components/ui/button"
import { useLocale, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { logsMessages } from "../messages"
import type { LogLine } from "../types"
import { StatusBadge } from "./status-badge"

/** Identity of a line in the list (lines have no id: the file's own text is unique enough). */
export function lineKey(line: LogLine): string {
  return `${line.time}|${line.site}|${line.kind}|${line.raw}`
}

/** One line per entry: time, status, method and path (the message of an error log line), site. */
export function ResultsList({
  lines,
  selected,
  onSelect,
  showDate,
  more,
  loadingMore,
  onLoadMore,
}: {
  lines: LogLine[]
  selected: string | null
  onSelect: (key: string) => void
  /** Show the day too (ranges longer than a day). */
  showDate: boolean
  more: boolean
  loadingMore: boolean
  onLoadMore: () => void
}) {
  const t = useMessages(logsMessages)
  const locale = useLocale()
  const time = (iso: string) => {
    const d = new Date(iso)
    const clock = d.toLocaleTimeString(locale, {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
      hour12: false,
    })
    return showDate
      ? `${d.toLocaleDateString(locale, { month: "short", day: "2-digit" })} ${clock}`
      : clock
  }

  return (
    <ul className="m-0 flex list-none flex-col p-0" aria-label={t.results}>
      {lines.map((line) => {
        const key = lineKey(line)
        const isSelected = key === selected
        return (
          <li key={key} className="border-b border-gray-alpha-100">
            <button
              type="button"
              aria-current={isSelected ? "true" : undefined}
              onClick={() => onSelect(key)}
              className={cn(
                "stack w-full min-w-0 cursor-pointer gap-0.5 px-3 py-2 text-left focus-ring hover:bg-gray-alpha-50",
                isSelected && "bg-gray-alpha-100 hover:bg-gray-alpha-100"
              )}
            >
              <span className="hstack min-w-0 items-center gap-2">
                <time
                  dateTime={line.time}
                  className="shrink-0 text-xs text-secondary tabular-nums"
                >
                  {time(line.time)}
                </time>
                <StatusBadge line={line} />
                {line.kind === "access" && line.method ? (
                  <span className="shrink-0 text-xs font-medium text-secondary">
                    {line.method}
                  </span>
                ) : null}
                <span className="min-w-0 flex-1 truncate font-mono text-xs text-foreground">
                  {line.kind === "error"
                    ? (line.message ?? line.raw)
                    : (line.path ?? line.raw)}
                </span>
              </span>
              <span className="truncate text-xs text-subtle">{line.site}</span>
            </button>
          </li>
        )
      })}
      {more ? (
        <li className="p-3">
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="w-full"
            disabled={loadingMore}
            onClick={onLoadMore}
          >
            {loadingMore ? <Spinner /> : null}
            {loadingMore ? t.loadingOlder : t.loadOlder}
          </Button>
        </li>
      ) : null}
    </ul>
  )
}
