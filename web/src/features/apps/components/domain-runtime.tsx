import {
  PlayIcon,
  RotateCwIcon,
  ScrollTextIcon,
  SettingsIcon,
  SquareIcon,
} from "lucide-react"
import { useMemo } from "react"

import { Badge } from "@/components/ui/badge"
import type { RowAction } from "@/components/shared/row-actions-menu"
import { useMessages } from "@/i18n"

import { useAppMutations, useApps } from "../hooks/use-apps"
import { formatMemory, formatUptime } from "../lib/format"
import { appsMessages } from "../messages"
import { isApp, type App } from "../types"
import { AppLogsPeek } from "./app-logs-peek"
import { AppPeek } from "./app-peek"
import { AppStateBadge, RuntimeBadge } from "./badges"
import { StackNote } from "./stack-note"

export type RuntimePanel = "runtime" | "logs"

/**
 * The runtime of every domain of a subscription, by domain id (redirects have none). The
 * Domains tab shows it as a column of the hostnames list.
 */
export function useDomainRuntimes(subscriptionId: number) {
  const query = useApps(subscriptionId)
  const byDomain = useMemo(
    () => new Map((query.data ?? []).map((app) => [app.domain_id, app])),
    [query.data]
  )
  return { query, byDomain }
}

/** Runtime column: the runtime badge, and for Node.js and container apps the live state and port. */
export function RuntimeCell({ app }: { app: App }) {
  const t = useMessages(appsMessages)
  const s = app.status
  const node = isApp(app.runtime)
  const details =
    node && s?.live && s.state === "active"
      ? [
          app.port !== null ? `:${app.port}` : null,
          s.uptime_secs !== null ? t.uptime(formatUptime(s.uptime_secs)) : null,
          s.memory_bytes !== null ? formatMemory(s.memory_bytes) : null,
          s.restarts > 0 ? t.restarts(s.restarts) : null,
        ].filter(Boolean)
      : node && app.port !== null
        ? [`:${app.port}`]
        : []
  if (app.stack) {
    return (
      <div className="flex min-w-0 flex-col items-start gap-0.5">
        <Badge variant="purple" size="sm">
          {t.stackBadge(app.stack.stack)}
        </Badge>
        <span className="max-w-full truncate text-xs text-secondary">
          {app.stack.service}:{app.stack.container_port}
          {app.stack.paths > 0 ? ` · ${t.stackPaths(app.stack.paths)}` : null}
        </span>
      </div>
    )
  }
  if (node && app.processes.length > 0) {
    details.push(t.processes.count(app.processes.length))
  }
  return (
    <div className="flex min-w-0 flex-col items-start gap-0.5">
      <div className="flex items-center gap-1">
        <RuntimeBadge runtime={app.runtime} />
        {node && s ? <AppStateBadge status={s} /> : null}
      </div>
      {details.length ? (
        <span className="max-w-full truncate text-xs text-secondary">
          {details.join(" · ")}
        </span>
      ) : null}
    </div>
  )
}

/** Row menu items for a domain's runtime: configure, and start/restart/stop/logs for apps. */
export function useRuntimeActions(subscriptionId: number, suspended: boolean) {
  const t = useMessages(appsMessages)
  const { control } = useAppMutations(subscriptionId)
  return (app: App, open: (panel: RuntimePanel) => void): RowAction[] => {
    const verb = (v: "start" | "stop" | "restart") => () =>
      control.mutate({ domainId: app.domain_id, verb: v })
    const actions: RowAction[] = [
      {
        label: t.actions.configure,
        icon: SettingsIcon,
        onSelect: () => open("runtime"),
      },
    ]
    if (isApp(app.runtime) && !app.stack) {
      actions.push(
        {
          label: t.actions.start,
          icon: PlayIcon,
          disabled: suspended || control.isPending,
          onSelect: verb("start"),
        },
        {
          label: t.actions.restart,
          icon: RotateCwIcon,
          disabled: suspended || control.isPending,
          onSelect: verb("restart"),
        },
        {
          label: t.actions.stop,
          icon: SquareIcon,
          disabled: control.isPending,
          onSelect: verb("stop"),
        },
        {
          label: t.actions.logs,
          icon: ScrollTextIcon,
          onSelect: () => open("logs"),
        }
      )
    }
    return actions
  }
}

/** The runtime peek (configure) and the logs peek of one domain. */
export function RuntimePeeks({
  app,
  home,
  panel,
  generation,
  onClose,
}: {
  app: App
  home: string
  panel: RuntimePanel | null
  /** Bump to reset the configure form each time it opens. */
  generation: number
  onClose: () => void
}) {
  if (app.stack) {
    return (
      <StackNote
        app={app}
        open={panel === "runtime"}
        onOpenChange={(next) => (next ? null : onClose())}
      />
    )
  }
  return (
    <>
      <AppPeek
        key={`configure-${generation}`}
        app={app}
        home={home}
        open={panel === "runtime"}
        onOpenChange={(next) => (next ? null : onClose())}
      />
      <AppLogsPeek
        app={app}
        open={panel === "logs"}
        onOpenChange={(next) => (next ? null : onClose())}
      />
    </>
  )
}
