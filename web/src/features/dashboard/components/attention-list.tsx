import type { UseQueryResult } from "@tanstack/react-query"
import {
  CircleCheckIcon,
  OctagonAlertIcon,
  TriangleAlertIcon,
} from "lucide-react"

import {
  DataView,
  DateCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { SectionHeader } from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { useLocalizedPath, useMessages } from "@/i18n"

import { dashboardMessages } from "../messages"
import type { Attention, Overview } from "../types"

/** Where an item is fixed (`/activity` is the action log for admins and staff alike). */
function attentionPath(a: Attention): string {
  if (a.kind === "subscription.provision_failed") {
    return "/activity?action=subscription.create"
  }
  if (a.subscription_id === null) return "/activity"
  if (a.kind.startsWith("certificate.")) {
    return `/subscriptions/${a.subscription_id}?tab=domains`
  }
  if (a.kind === "backup.failed") {
    return `/subscriptions/${a.subscription_id}?tab=backups`
  }
  return `/subscriptions/${a.subscription_id}`
}

/** "Needs attention": open problems as a toolbar-less DataView, each row linking to its fix. */
export function AttentionList({ query }: { query: UseQueryResult<Overview> }) {
  const t = useMessages(dashboardMessages)
  const localize = useLocalizedPath()
  const a = t.attention
  const items = query.data?.attention

  const columns: DataViewColumn<Attention>[] = [
    {
      id: "type",
      header: t.columns.type,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (item) => (
        <PrimaryCell
          icon={
            item.severity === "critical" ? OctagonAlertIcon : TriangleAlertIcon
          }
          title={a.kinds[item.kind]?.(item.days_left) ?? a.other}
          subtitle={item.error ? `${item.label} · ${item.error}` : item.label}
        />
      ),
    },
    {
      id: "severity",
      header: t.columns.severity,
      width: "max-content",
      cell: (item) => (
        <Badge
          variant={item.severity === "critical" ? "destructive" : "warning"}
          size="sm"
        >
          {item.severity === "critical" ? a.critical : a.warning}
        </Badge>
      ),
    },
    {
      id: "when",
      header: t.columns.when,
      width: "max-content",
      align: "right",
      hideBelow: "sm",
      cell: (item) => (
        <DateCell
          value={item.at && !item.kind.endsWith(".expiring") ? item.at : null}
          relative
        />
      ),
    },
  ]

  return (
    <section className="flex min-w-0 flex-col gap-3">
      <SectionHeader title={a.title} description={a.description} />
      <DataView
        id="attention"
        query={
          items ? undefined : (query as unknown as UseQueryResult<Attention[]>)
        }
        rows={items}
        columns={columns}
        toolbar={false}
        pageSize={0}
        getRowId={(item) =>
          `${item.kind}|${item.label}|${item.domain_id}|${item.deployment_id}|${item.notification_id}`
        }
        rowHref={(item) => localize(attentionPath(item))}
        rowLabel={(item) =>
          `${item.label}: ${a.kinds[item.kind]?.(item.days_left) ?? a.other}`
        }
        empty={{
          icon: <CircleCheckIcon />,
          title: a.allClear,
          description: a.allClearHint,
        }}
      />
    </section>
  )
}
