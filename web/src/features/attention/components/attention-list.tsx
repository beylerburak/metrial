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
import { useRecordPath } from "@/features/subscriptions"
import { useLocalizedPath, useMessages } from "@/i18n"

import { attentionPath } from "../lib"
import { attentionMessages } from "../messages"
import type { Attention } from "../types"

type AttentionListProps = {
  /** The items; while undefined the `query` shows loading and error states. */
  items?: Attention[]
  query?: UseQueryResult<unknown>
  /** On one subscription's page every item is about that subscription. */
  scoped?: boolean
  /** Render nothing unless there is something to show (a subscription's Overview). */
  hideWhenEmpty?: boolean
  id?: string
  /** Rows before "Show more"; 0 (default) shows all. */
  pageSize?: number
}

/**
 * "Needs attention": open problems as a toolbar-less DataView, each row linking to its fix.
 * One component for the dashboard (whole server) and a subscription's Overview (`scoped`).
 */
export function AttentionList({
  items,
  query,
  scoped = false,
  hideWhenEmpty = false,
  id = "attention",
  pageSize = 0,
}: AttentionListProps) {
  const t = useMessages(attentionMessages)
  const localize = useLocalizedPath()
  const recordPath = useRecordPath()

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
          iconClassName={
            item.severity === "critical" ? "text-error" : "text-status-warning"
          }
          title={t.kinds[item.kind]?.(item) ?? t.other}
          subtitle={[
            item.label,
            !scoped &&
            item.subscription_domain &&
            item.subscription_domain !== item.label
              ? item.subscription_domain
              : null,
            item.error,
          ]
            .filter(Boolean)
            .join(" · ")}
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
          {item.severity === "critical" ? t.critical : t.warning}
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

  if (hideWhenEmpty && !(items && items.length > 0)) return null

  return (
    <section className="flex min-w-0 flex-col gap-3">
      <SectionHeader title={t.title} description={t.description} />
      <DataView
        id={id}
        query={
          items ? undefined : (query as UseQueryResult<Attention[]> | undefined)
        }
        rows={items}
        columns={columns}
        toolbar={false}
        pageSize={pageSize}
        getRowId={(item) =>
          `${item.kind}|${item.label}|${item.domain_id}|${item.deployment_id}|${item.notification_id}`
        }
        rowHref={(item) => localize(attentionPath(item, recordPath))}
        rowLabel={(item) =>
          `${item.label}: ${t.kinds[item.kind]?.(item) ?? t.other}`
        }
        empty={{
          icon: <CircleCheckIcon />,
          title: t.allClear,
          description: t.allClearHint,
        }}
      />
    </section>
  )
}
