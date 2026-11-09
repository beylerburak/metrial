import { ServerIcon } from "lucide-react"
import { Link } from "react-router"

import {
  DataView,
  MutedCell,
  PrimaryCell,
  optionsFrom,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { useLocale, useLocalizedPath, useMessages, INTL_LOCALES } from "@/i18n"

import { formatBytes } from "../lib/format"
import { importMessages } from "../messages"
import type { DiscoveredSubscription } from "../types"

const PLATFORM_FILTER = "~platform"

function ownerFilter(r: DiscoveredSubscription): string {
  return r.admin_owned ? PLATFORM_FILTER : r.customer_name
}

type StatusKey =
  "running" | "queued" | "imported" | "failed" | "cancelled" | "notImported"

function statusKey(row: DiscoveredSubscription): StatusKey {
  const run = row.last_run
  if (run && (run.status === "running" || run.status === "queued"))
    return run.status
  if (row.imported) return "imported"
  if (run?.status === "failed") return "failed"
  if (run?.status === "cancelled") return "cancelled"
  return "notImported"
}

function StatusBadges({ row }: { row: DiscoveredSubscription }) {
  const t = useMessages(importMessages).list.status
  const localize = useLocalizedPath()
  const run = row.last_run
  let badge
  if (run && (run.status === "running" || run.status === "queued")) {
    badge = (
      <Badge size="sm" variant="info">
        {run.status === "running" ? t.running : t.queued}
      </Badge>
    )
  } else if (row.imported) {
    badge = (
      <Badge size="sm" variant="success">
        {t.imported}
      </Badge>
    )
  } else if (run?.status === "failed") {
    badge = (
      <Badge size="sm" variant="destructive">
        {t.failed}
      </Badge>
    )
  } else if (run?.status === "cancelled") {
    badge = (
      <Badge size="sm" variant="default">
        {t.cancelled}
      </Badge>
    )
  } else {
    badge = (
      <Badge size="sm" variant="outline">
        {t.notImported}
      </Badge>
    )
  }
  return (
    <div className="flex items-center gap-1.5">
      {run ? (
        <Link
          to={localize(`/settings/import/runs/${run.id}`)}
          className="rounded-full focus-ring outline-none"
        >
          {badge}
        </Link>
      ) : (
        badge
      )}
      {!row.active ? (
        <Badge size="sm" variant="warning">
          {t.inactive}
        </Badge>
      ) : null}
      {!row.hosting ? (
        <Badge size="sm" variant="secondary">
          {t.noHosting}
        </Badge>
      ) : null}
    </div>
  )
}

/** Subscriptions found on the source: search, filters, row checkboxes; a row opens its plan. */
export function SubscriptionsTable({
  rows,
  onOpen,
  onImport,
}: {
  rows: DiscoveredSubscription[]
  onOpen: (key: string) => void
  onImport: (keys: string[]) => void
}) {
  const t = useMessages(importMessages).list
  const locale = INTL_LOCALES[useLocale()]
  /** Admin-owned rows are imported without a customer: show the platform label. */
  const owner = (r: DiscoveredSubscription) =>
    r.admin_owned ? t.platform : r.customer_name

  const selectable = (r: DiscoveredSubscription) =>
    (r.hosting || r.mailboxes > 0) &&
    !r.imported &&
    r.last_run?.status !== "running" &&
    r.last_run?.status !== "queued"

  const columns: DataViewColumn<DiscoveredSubscription>[] = [
    {
      id: "domain",
      header: t.columns.domain,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (r) => r.key,
      cell: (r) => (
        <PrimaryCell icon={ServerIcon} title={r.key} subtitle={owner(r)} />
      ),
    },
    {
      id: "customer",
      header: t.columns.customer,
      width: "minmax(8rem,1fr)",
      hideBelow: "xl",
      defaultHidden: true,
      sortValue: (r) => owner(r),
      cell: (r) => (
        <MutedCell>
          {r.admin_owned
            ? t.platform
            : `${r.customer_name} · ${r.customer_email}`}
        </MutedCell>
      ),
    },
    {
      id: "plan",
      header: t.columns.plan,
      width: "minmax(6rem,1fr)",
      hideBelow: "md",
      sortValue: (r) => r.plan,
      cell: (r) => <MutedCell>{r.plan ?? "—"}</MutedCell>,
    },
    {
      id: "size",
      header: t.columns.size,
      width: "max-content",
      align: "right",
      hideBelow: "lg",
      sortValue: (r) => r.size_bytes,
      cell: (r) => (
        <MutedCell className="tabular-nums">
          {formatBytes(r.size_bytes, locale)}
        </MutedCell>
      ),
    },
    {
      id: "databases",
      header: t.columns.databases,
      width: "max-content",
      align: "right",
      hideBelow: "xl",
      sortValue: (r) => r.databases,
      cell: (r) => (
        <MutedCell className="tabular-nums">{r.databases}</MutedCell>
      ),
    },
    {
      id: "mailboxes",
      header: t.columns.mailboxes,
      width: "max-content",
      align: "right",
      hideBelow: "xl",
      sortValue: (r) => r.mailboxes,
      cell: (r) => (
        <MutedCell className="tabular-nums">{r.mailboxes}</MutedCell>
      ),
    },
    {
      id: "php",
      header: t.columns.php,
      width: "max-content",
      hideBelow: "lg",
      defaultHidden: true,
      sortValue: (r) => r.php_version,
      cell: (r) => (
        <MutedCell className="tabular-nums">{r.php_version ?? "—"}</MutedCell>
      ),
    },
    {
      id: "status",
      header: t.columns.status,
      width: "max-content",
      sortValue: (r) => statusKey(r),
      cell: (r) => <StatusBadges row={r} />,
    },
  ]

  const filters: DataViewFilter<DiscoveredSubscription>[] = [
    {
      id: "status",
      label: t.filter.status,
      pinned: true,
      options: (
        [
          "notImported",
          "imported",
          "running",
          "queued",
          "failed",
          "cancelled",
          "inactive",
          "noHosting",
        ] as const
      ).map((value) => ({ value, label: t.status[value] })),
      value: (r) => [
        statusKey(r),
        ...(!r.active ? ["inactive"] : []),
        ...(!r.hosting ? ["noHosting"] : []),
      ],
    },
    {
      id: "plan",
      label: t.filter.plan,
      pinned: true,
      options: (list) => optionsFrom(list, (r) => r.plan),
      value: (r) => r.plan,
    },
    {
      id: "customer",
      label: t.filter.customer,
      // Admin-owned rows get a sentinel so a customer named "Platform" stays separate.
      options: (list) =>
        optionsFrom(list, ownerFilter, (v) =>
          v === PLATFORM_FILTER ? t.platform : v
        ),
      value: ownerFilter,
    },
    {
      id: "php",
      label: t.filter.php,
      options: (list) => optionsFrom(list, (r) => r.php_version),
      value: (r) => r.php_version,
    },
  ]

  return (
    <DataView
      id="import-subscriptions"
      rows={rows}
      columns={columns}
      filters={filters}
      getRowId={(r) => r.key}
      onRowClick={(r) => onOpen(r.key)}
      rowLabel={(r) => t.openPlan(r.key)}
      search={(r) =>
        [
          r.key,
          owner(r),
          r.customer_login,
          r.customer_email,
          r.plan ?? "",
        ].join(" ")
      }
      searchPlaceholder={t.search}
      defaultSort={{ id: "domain", desc: false }}
      empty={{
        icon: <ServerIcon />,
        title: t.empty.title,
        description: t.empty.description,
      }}
      canSelect={selectable}
      bulkActions={(selected) => {
        const keys = selected.map((r) => r.key)
        return (
          <Button
            size="sm"
            disabled={keys.length === 0}
            onClick={() => onImport(keys)}
          >
            {t.importN(keys.length)}
          </Button>
        )
      }}
    />
  )
}
