import { DownloadIcon, ScrollTextIcon, XIcon } from "lucide-react"
import { useEffect, useMemo, useState } from "react"

import { EmptyState } from "@/components/shared/empty-state"
import { Page } from "@/components/shared/page"
import { QueryError } from "@/components/shared/query-error"
import { SegmentedControl } from "@/components/shared/segmented-control"
import {
  PaneBar,
  PaneBody,
  PaneEmpty,
  ToolPanes,
} from "@/components/shared/tool-panes"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { Switch } from "@/components/ui/switch"
import { useSubscriptions } from "@/features/subscriptions"
import { useLocale, useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"
import { useErrorMessage } from "@/lib/use-error-message"

import { searchLogs } from "../api"
import { Histogram } from "../components/histogram"
import { LineDetail } from "../components/line-detail"
import { ResultsList, lineKeys } from "../components/results-list"
import { SearchBox } from "../components/search-box"
import { useLogSearch } from "../hooks/use-log-search"
import { logsMessages } from "../messages"
import type { LogLine, LogRange, LogSearchParams } from "../types"

const RANGES: LogRange[] = ["1h", "6h", "24h", "7d"]
const PAGE = 200

/** Waits for the typing to pause before a search runs. */
function useDebounced<T>(value: T, ms: number): T {
  const [debounced, setDebounced] = useState(value)
  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(value), ms)
    return () => window.clearTimeout(timer)
  }, [value, ms])
  return debounced
}

/** The shown lines as a raw log file, oldest first like the files themselves. */
function download(lines: LogLine[]) {
  const text = lines
    .toReversed()
    .map((l) => l.raw)
    .join("\n")
  const url = URL.createObjectURL(
    new Blob([`${text}\n`], { type: "text/plain" })
  )
  const link = document.createElement("a")
  link.href = url
  link.download = `metrial-logs-${new Date().toISOString().slice(0, 19).replaceAll(":", "-")}.log`
  link.click()
  URL.revokeObjectURL(url)
}

/**
 * Tools & Settings › System › Logs: search the web server logs of every site (admins and
 * staff). Search box with token suggestions, time range, live mode, a histogram whose bars
 * narrow the window, and the result list next to the selected line.
 */
export function LogsPage() {
  const t = useMessages(logsMessages)
  const locale = useLocale()
  const errorMessage = useErrorMessage()
  const subscriptions = useSubscriptions()

  const [text, setText] = useState("")
  const [range, setRange] = useState<LogRange>("24h")
  const [narrowed, setWindow] = useState<{ from: Date; to: Date } | null>(null)
  const [live, setLive] = useState(false)
  const [selected, setSelected] = useState<string | null>(null)
  const q = useDebounced(text, 300)

  const params: LogSearchParams = {
    q,
    range,
    limit: PAGE,
    ...(narrowed
      ? { from: narrowed.from.toISOString(), to: narrowed.to.toISOString() }
      : {}),
  }
  const search = useLogSearch(params, live)
  const data = search.data

  // Older pages are fetched on demand and belong to one search.
  const searchKey = JSON.stringify([q, range, narrowed?.from, narrowed?.to])
  const [older, setOlder] = useState<{
    key: string
    lines: LogLine[]
    next: string | null
    loading: boolean
  }>({ key: searchKey, lines: [], next: null, loading: false })
  const current = older.key === searchKey ? older : null
  const olderLines = useMemo(
    () => (!live && current ? current.lines : []),
    [live, current]
  )
  const nextBefore = current?.next ?? data?.next_before ?? null
  const lines = useMemo(
    () => [...(data?.lines ?? []), ...olderLines],
    [data?.lines, olderLines]
  )
  // A page does not follow a search that has moved on.
  const stale = search.isPlaceholderData

  async function loadOlder() {
    if (!nextBefore) return
    setOlder({
      key: searchKey,
      lines: olderLines,
      next: nextBefore,
      loading: true,
    })
    try {
      const page = await searchLogs({ ...params, before: nextBefore })
      setOlder({
        key: searchKey,
        lines: [...olderLines, ...page.lines],
        next: page.next_before,
        loading: false,
      })
    } catch {
      setOlder({
        key: searchKey,
        lines: olderLines,
        next: nextBefore,
        loading: false,
      })
    }
  }

  const sites = useMemo(
    () =>
      [
        ...new Set([
          ...(subscriptions.data ?? []).flatMap((s) => s.address ?? []),
          ...lines.map((l) => l.site),
        ]),
      ].sort(),
    [subscriptions.data, lines]
  )

  const keys = useMemo(() => lineKeys(lines), [lines])
  const selectedLine = selected ? (lines[keys.indexOf(selected)] ?? null) : null
  const timeLabel = (d: Date) =>
    d.toLocaleString(locale, {
      month: "short",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    })

  function setLiveMode(on: boolean) {
    setLive(on)
    if (on) setWindow(null)
  }

  const badRequest =
    search.error instanceof ApiError && search.error.status === 400
  const total = lines.length
  const isEmpty = !!data && total === 0
  const noLogs = isEmpty && !q.trim() && !narrowed

  return (
    <Page
      title={t.title}
      description={t.description}
      actions={
        <Button
          variant="outline"
          disabled={total === 0}
          title={t.exportHint}
          onClick={() => download(lines)}
        >
          <DownloadIcon aria-hidden />
          {t.export}
        </Button>
      }
    >
      <div className="stack gap-3">
        <div className="hstack flex-wrap items-center gap-3">
          <SearchBox value={text} onChange={setText} sites={sites} />
          <SegmentedControl
            aria-label={t.range}
            value={range}
            onValueChange={(next) => {
              setRange(next)
              setWindow(null)
            }}
            options={RANGES.map((value) => ({
              value,
              label: t.ranges[value],
            }))}
          />
          <label
            className="hstack cursor-pointer items-center gap-2 text-sm font-medium text-foreground"
            title={t.liveHint}
          >
            <Switch checked={live} onCheckedChange={setLiveMode} size="sm" />
            {t.live}
          </label>
        </div>

        {narrowed ? (
          <div className="hstack items-center gap-2">
            <Badge variant="secondary" size="lg">
              {t.narrowed(timeLabel(narrowed.from), timeLabel(narrowed.to))}
              <button
                type="button"
                aria-label={t.resetWindow}
                title={t.resetWindow}
                onClick={() => setWindow(null)}
                className="-mr-1 inline-flex size-4 cursor-pointer items-center justify-center rounded-full focus-ring hover:bg-gray-alpha-200"
              >
                <XIcon aria-hidden />
              </button>
            </Badge>
          </div>
        ) : null}

        {search.isError && !badRequest ? (
          <QueryError
            error={search.error}
            onRetry={() => void search.refetch()}
            retrying={search.isFetching}
          />
        ) : null}
        {badRequest ? (
          <p role="alert" className="m-0 text-sm text-error">
            {errorMessage(search.error)}
          </p>
        ) : null}
      </div>

      {search.isPending ? (
        <div className="stack gap-6" aria-busy>
          <Skeleton className="h-44 w-full rounded-2xl" />
          <Skeleton className="h-96 w-full rounded-xl" />
        </div>
      ) : noLogs ? (
        <EmptyState
          icon={ScrollTextIcon}
          title={t.noLogsTitle}
          description={t.noLogsDescription}
        />
      ) : data ? (
        <>
          <div className={stale ? "opacity-60 transition-opacity" : undefined}>
            <Histogram
              buckets={data.histogram}
              bucketSeconds={data.bucket_seconds}
              onSelect={(from, to) => {
                setLive(false)
                setWindow({ from, to })
              }}
            />
          </div>
          {isEmpty ? (
            <EmptyState
              icon={ScrollTextIcon}
              title={t.noMatchTitle}
              description={t.noMatchDescription}
              action={
                <Button
                  variant="outline"
                  onClick={() => {
                    setText("")
                    setWindow(null)
                  }}
                >
                  {t.clearSearch}
                </Button>
              }
            />
          ) : (
            <div className="stack gap-2">
              <ToolPanes
                height="h-[min(640px,calc(100dvh-24rem))]"
                left={
                  <>
                    <PaneBar title={t.results} />
                    <PaneBody
                      className={
                        stale ? "opacity-60 transition-opacity" : undefined
                      }
                    >
                      <ResultsList
                        lines={lines}
                        selected={selected}
                        onSelect={setSelected}
                        showDate={!narrowed && range === "7d"}
                        more={!live && nextBefore !== null}
                        loadingMore={current?.loading ?? false}
                        onLoadMore={() => void loadOlder()}
                      />
                    </PaneBody>
                  </>
                }
              >
                {selectedLine ? (
                  <LineDetail line={selectedLine} />
                ) : (
                  <PaneEmpty>{t.selectLine}</PaneEmpty>
                )}
              </ToolPanes>
              <p className="m-0 text-xs text-subtle">
                {t.footnote(
                  total,
                  (data.scanned_bytes / 1_048_576).toLocaleString(locale, {
                    maximumFractionDigits: 1,
                  })
                )}
                {data.truncated === "limit" && !live
                  ? ` · ${t.truncatedLimit}`
                  : null}
                {data.truncated === "scan_limit" ||
                data.truncated === "time_limit"
                  ? ` · ${t.truncatedScan}`
                  : null}
              </p>
            </div>
          )}
        </>
      ) : null}
    </Page>
  )
}
