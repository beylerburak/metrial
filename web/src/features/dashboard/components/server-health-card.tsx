import { ServerCogIcon } from "lucide-react"

import {
  CountChip,
  DashboardTile,
  DashboardTileFooter,
} from "@/components/shared/dashboard-tile"
import { LoadingSkeleton } from "@/components/shared/loading-skeleton"
import { QueryError } from "@/components/shared/query-error"
import { INTL_LOCALES, useLocale, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { useServerStatus } from "../hooks/use-dashboard"
import { formatBytes, formatUptime, percentOf } from "../lib/format"
import { dashboardMessages } from "../messages"
import type { ServerStatus } from "../types"
import { Meter } from "./meter"

/** Host facts, load/memory/disk meters and (in the footer) the managed services. */
export function ServerHealthCard() {
  const query = useServerStatus()
  const t = useMessages(dashboardMessages).health

  return (
    <DashboardTile
      title={t.title}
      value={
        query.data ? (
          <span className="text-md">
            {query.data.hostname}
            <span className="ml-2 text-sm font-normal text-secondary">
              {query.data.os}
            </span>
          </span>
        ) : undefined
      }
      className="min-w-0"
    >
      {query.isPending ? (
        <LoadingSkeleton kind="lines" rows={3} />
      ) : query.isError ? (
        <QueryError
          error={query.error}
          onRetry={() => void query.refetch()}
          retrying={query.isFetching}
        />
      ) : (
        <HealthBody status={query.data} />
      )}
    </DashboardTile>
  )
}

function HealthBody({ status: s }: { status: ServerStatus }) {
  const t = useMessages(dashboardMessages)
  const h = t.health
  const locale = INTL_LOCALES[useLocale()]
  const bytes = (n: number) => formatBytes(n, locale)
  const load = s.load[0].toLocaleString(locale, {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  })
  const m = s.memory
  const devMode = s.services.every((svc) => svc.state === "unknown")
  const running = s.services.filter((svc) => svc.state === "active").length

  return (
    <>
      <div className="flex flex-1 flex-col gap-5">
        <Meter
          label={h.load}
          percent={percentOf(s.load[0], s.cpus)}
          value={h.loadValue(load, s.cpus)}
        />
        <Meter
          label={h.memory}
          percent={percentOf(m.used_bytes, m.total_bytes)}
          value={h.of(bytes(m.used_bytes), bytes(m.total_bytes))}
        />
        {s.disks.map((d) => (
          <Meter
            key={d.mount}
            label={h.disk(d.mount)}
            percent={percentOf(d.used_bytes, d.total_bytes)}
            value={h.of(bytes(d.used_bytes), bytes(d.total_bytes))}
          />
        ))}
        <p className="mt-auto flex flex-wrap justify-between gap-x-4 gap-y-1 pt-1 text-xs text-secondary">
          <span>
            {h.panel(s.panel.version, bytes(s.panel.rss_bytes))}
            <br />
            {h.build(s.panel.commit, s.panel.build_date)}
          </span>
          <span>{h.uptime(formatUptime(s.uptime_seconds, h.duration))}</span>
        </p>
      </div>

      <DashboardTileFooter
        icon={ServerCogIcon}
        title={t.tiles.servicesTitle}
        description={t.tiles.servicesDescription}
        badge={
          s.services.length > 0 ? (
            <CountChip>
              {devMode ? s.services.length : `${running}/${s.services.length}`}
            </CountChip>
          ) : undefined
        }
        showLabel={t.tiles.show}
        hideLabel={t.tiles.hide}
      >
        {s.services.length === 0 ? (
          <p className="text-sm text-secondary">{h.noServices}</p>
        ) : (
          <ul className="flex flex-col divide-y divide-gray-alpha-150">
            {s.services.map((svc) => (
              <li
                key={svc.name}
                className="flex items-center gap-3 py-2 text-sm first:pt-0 last:pb-0"
              >
                <span className="min-w-0 flex-1 truncate font-medium text-foreground">
                  {svc.name}
                  {svc.version ? (
                    <span className="ml-2 text-xs font-normal text-secondary tabular-nums">
                      {svc.version}
                    </span>
                  ) : null}
                </span>
                <ServiceState state={svc.state} />
              </li>
            ))}
          </ul>
        )}
        {devMode ? (
          <p className="mt-3 text-xs text-secondary">{h.devMode}</p>
        ) : null}
      </DashboardTileFooter>
    </>
  )
}

const DOT: Record<string, string> = {
  active: "bg-status-good",
  failed: "bg-status-critical",
  activating: "bg-status-warning",
  deactivating: "bg-status-warning",
  reloading: "bg-status-warning",
}

/** Dot + word: the state never rests on color alone. */
function ServiceState({ state }: { state: string }) {
  const t = useMessages(dashboardMessages).health

  return (
    <span className="inline-flex shrink-0 items-center gap-1.5 text-xs text-secondary">
      <span
        aria-hidden
        className={cn(
          "size-2 rounded-full",
          DOT[state] ?? "border border-gray-alpha-300 bg-gray-alpha-150"
        )}
      />
      {t.states[state] ?? state}
    </span>
  )
}
