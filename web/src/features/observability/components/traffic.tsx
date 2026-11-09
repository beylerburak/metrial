import { useState } from "react"
import { useQuery } from "@tanstack/react-query"
import { ActivityIcon, CpuIcon, LinkIcon } from "lucide-react"

import { Callout } from "@/components/shared/callout"

import {
  DashboardBackdrop,
  DashboardTile,
} from "@/components/shared/dashboard-tile"
import {
  DataView,
  MutedCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { QueryError } from "@/components/shared/query-error"
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { resources, stats } from "../api"
import { observabilityMessages } from "../messages"
import { Chart } from "./chart"

const MiB = 1048576

function bytes(value: number): string {
  if (value >= 1024 * MiB) return `${(value / 1024 / MiB).toFixed(1)} GiB`
  if (value >= MiB) return `${(value / MiB).toFixed(1)} MiB`
  if (value >= 1024) return `${(value / 1024).toFixed(1)} KiB`
  return `${value} B`
}

function percent(part: number, whole: number): string {
  return whole ? `${((part / whole) * 100).toFixed(1)}%` : "—"
}

const CODE_DOT = [
  "bg-gray-alpha-400",
  "bg-green-500",
  "bg-blue-500",
  "bg-amber-500",
  "bg-red-500",
]

/**
 * Traffic of the Monitoring tab, KPI tiles, the requests and
 * bandwidth charts, response codes and (per domain) unique IPs, top paths and referrers.
 */
export function Traffic({
  subscriptionId,
  domain,
  days,
}: {
  subscriptionId: number
  domain?: number
  days: number
}) {
  const t = useMessages(observabilityMessages)
  const [mountedAt] = useState(() => Date.now())
  const query = useQuery({
    queryKey: ["traffic", subscriptionId, domain, days],
    queryFn: () => stats(subscriptionId, days, domain),
    refetchInterval: 180000,
  })
  const data = query.data ?? []
  const hours = new Map<number, { requests: number; bytes: number }>()
  for (const row of data) {
    const key = new Date(row.hour).getTime()
    const old = hours.get(key) ?? { requests: 0, bytes: 0 }
    old.requests += row.requests
    old.bytes += row.bytes
    hours.set(key, old)
  }
  const currentHour =
    Math.floor((query.dataUpdatedAt || mountedAt) / 3600000) * 3600000
  const points = Array.from({ length: days * 24 }, (_, i) => {
    const at = currentHour - (days * 24 - 1 - i) * 3600000
    return {
      time: new Date(at).toISOString(),
      ...(hours.get(at) ?? { requests: 0, bytes: 0 }),
    }
  })
  const sum = (pick: (row: (typeof data)[number]) => number) =>
    data.reduce((n, r) => n + pick(r), 0)
  const total = sum((r) => r.requests)
  const traffic = sum((r) => r.bytes)
  const humans = sum((r) => r.humans)
  const bots = sum((r) => r.bots)
  const codes = [0, 1, 2, 3, 4].map((i) => sum((r) => r.statuses[i] ?? 0))
  const errors = codes[3] + codes[4]

  if (query.isError) return <QueryError error={query.error} />

  return (
    <div className="flex flex-col gap-4">
      <DashboardBackdrop className="grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
        <DashboardTile label={t.totalRequests} value={total.toLocaleString()} />
        <DashboardTile label={t.totalBandwidth} value={bytes(traffic)} />
        <DashboardTile
          label={t.humanShare}
          value={percent(humans, humans + bots)}
          hint={
            humans + bots
              ? `${bots.toLocaleString()} ${t.botsShort}`
              : undefined
          }
        />
        <DashboardTile label={t.errorRate} value={percent(errors, total)} />
      </DashboardBackdrop>

      <DashboardBackdrop className="grid gap-2 lg:grid-cols-2">
        <Chart
          label={t.requests}
          value={total.toLocaleString()}
          points={points.map((p) => ({ time: p.time, value: p.requests }))}
          empty={t.empty}
          scaleToggle
        />
        <Chart
          label={t.bandwidth}
          value={bytes(traffic)}
          points={points.map((p) => ({ time: p.time, value: p.bytes / MiB }))}
          format={(v) => (v >= 10 ? Math.round(v).toString() : v.toFixed(1))}
          empty={t.empty}
        />
      </DashboardBackdrop>

      <DashboardBackdrop className="grid gap-2 lg:grid-cols-2">
        <DashboardTile label={t.statusCodes}>
          <ValueTable
            head={t.code}
            rows={codes.map((count, i) => ({
              key: `${i + 1}xx`,
              dot: CODE_DOT[i],
              count,
            }))}
            valueHead={t.value}
          />
        </DashboardTile>
        {domain ? (
          <Chart
            label={t.unique}
            points={data.map((r) => ({ time: r.hour, value: r.unique_ips }))}
            empty={t.empty}
          />
        ) : (
          <DashboardTile label={t.visitors}>
            <ValueTable
              head={t.kindHead}
              valueHead={t.value}
              rows={[
                { key: t.humans, dot: "bg-green-500", count: humans },
                { key: t.bots, dot: "bg-gray-alpha-400", count: bots },
              ]}
              plain
            />
          </DashboardTile>
        )}
      </DashboardBackdrop>

      {domain ? (
        <DashboardBackdrop className="grid gap-2 lg:grid-cols-2">
          <TopList label={t.paths} data={data} field="paths" />
          <TopList label={t.referrers} data={data} field="referrers" />
        </DashboardBackdrop>
      ) : null}
    </div>
  )
}

/** Code/value rows inside a tile: dot + key, count on the right (a toolbar-less DataView). */
function ValueTable({
  head,
  valueHead,
  rows,
  plain = false,
}: {
  head: string
  valueHead: string
  rows: { key: string; dot: string; count: number }[]
  /** Key in foreground text instead of mono. */
  plain?: boolean
}) {
  const t = useMessages(observabilityMessages)
  const columns: DataViewColumn<(typeof rows)[number]>[] = [
    {
      id: "key",
      header: head,
      width: "minmax(0,1fr)",
      hideable: false,
      cell: (row) => (
        <span className="hstack items-center gap-2">
          <span aria-hidden className={cn("size-2 rounded-full", row.dot)} />
          <span
            className={
              plain ? "text-foreground" : "text-gray-alpha-700 tabular-nums"
            }
          >
            {row.key}
          </span>
        </span>
      ),
    },
    {
      id: "count",
      header: valueHead,
      width: "max-content",
      align: "right",
      cell: (row) => (
        <span className="tabular-nums">{row.count.toLocaleString()}</span>
      ),
    },
  ]
  return (
    <DataView
      id={`traffic-values-${head}`}
      className="mt-2"
      rows={rows}
      columns={columns}
      getRowId={(row) => row.key}
      toolbar={false}
      pageSize={0}
      empty={{ icon: <ActivityIcon />, title: t.empty }}
    />
  )
}

/** "Top called paths" tile: rows of path + count, five shown until "Show all". */
function TopList({
  label,
  data,
  field,
}: {
  label: string
  data: { paths: Record<string, number>; referrers: Record<string, number> }[]
  field: "paths" | "referrers"
}) {
  const t = useMessages(observabilityMessages)
  const [all, setAll] = useState(false)
  const totals: Record<string, number> = Object.create(null)
  for (const row of data)
    for (const [key, count] of Object.entries(row[field]))
      totals[key] = (totals[key] ?? 0) + count
  const rows = Object.entries(totals)
    .sort((a, b) => b[1] - a[1])
    .slice(0, 10)
  const shown = all ? rows : rows.slice(0, 5)
  const columns: DataViewColumn<[string, number]>[] = [
    {
      id: "key",
      header: label,
      width: "minmax(0,1fr)",
      hideable: false,
      cell: ([key]) => <MutedCell mono>{key}</MutedCell>,
    },
    {
      id: "count",
      header: t.value,
      width: "max-content",
      align: "right",
      cell: ([, count]) => (
        <span className="tabular-nums">{count.toLocaleString()}</span>
      ),
    },
  ]
  return (
    <DashboardTile label={label}>
      <DataView
        id={`traffic-${field}`}
        className="mt-2"
        rows={shown}
        columns={columns}
        getRowId={([key]) => key}
        toolbar={false}
        pageSize={0}
        empty={{ icon: <LinkIcon />, title: t.noPaths }}
      />
      {rows.length > 5 ? (
        <Button
          variant="outline"
          size="sm"
          className="mt-2 self-start"
          onClick={() => setAll(!all)}
        >
          {all ? t.showLess : t.showAll}
        </Button>
      ) : null}
    </DashboardTile>
  )
}

/** Resources of the Monitoring tab: current CPU/RAM tiles and their charts. */
export function Resources({ subscriptionId }: { subscriptionId: number }) {
  const t = useMessages(observabilityMessages)
  const query = useQuery({
    queryKey: ["resources", subscriptionId],
    queryFn: () => resources(subscriptionId),
    refetchInterval: 60000,
  })
  const data = query.data ?? []
  const last = data.at(-1)
  if (query.isError) return <QueryError error={query.error} />
  return (
    <div className="flex flex-col gap-4">
      {!last && query.isSuccess ? (
        <Callout icon={CpuIcon} lead={t.unavailable} />
      ) : null}
      <DashboardBackdrop className="grid gap-2 sm:grid-cols-2">
        <DashboardTile
          label={t.cpuNow}
          value={last ? `${last.cpu_percent.toFixed(1)}%` : "—"}
        />
        <DashboardTile
          label={t.memoryNow}
          value={last ? bytes(last.memory_bytes) : "—"}
        />
      </DashboardBackdrop>
      <DashboardBackdrop className="grid gap-2 lg:grid-cols-2">
        <Chart
          label={t.cpu}
          value={last ? `${last.cpu_percent.toFixed(1)}%` : undefined}
          points={data.map((p) => ({
            time: p.sampled_at,
            value: p.cpu_percent,
          }))}
          format={(v) => `${v.toFixed(v >= 10 ? 0 : 1)}%`}
          empty={t.empty}
        />
        <Chart
          label={t.memory}
          value={last ? bytes(last.memory_bytes) : undefined}
          points={data.map((p) => ({
            time: p.sampled_at,
            value: p.memory_bytes / MiB,
          }))}
          empty={t.empty}
        />
      </DashboardBackdrop>
    </div>
  )
}
