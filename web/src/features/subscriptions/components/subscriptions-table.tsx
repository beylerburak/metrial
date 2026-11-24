import type { UseQueryResult } from "@tanstack/react-query"
import {
  ArrowLeftRightIcon,
  CirclePauseIcon,
  CirclePlayIcon,
  GlobeIcon,
  PencilIcon,
  ServerIcon,
  Trash2Icon,
} from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { OpenCreateButton } from "@/components/shared/create-side-peek"
import {
  DataView,
  DateCell,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  optionsFrom,
  type DataViewColumn,
  type DataViewFilter,
  type DataViewGrouping,
} from "@/components/shared/data-view"
import { Badge } from "@/components/ui/badge"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { useIsAdmin, useIsOperator } from "@/features/auth"
import { commonMessages, useLocalizedPath, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useSubscriptionStatus } from "../hooks/use-change-subscription-status"
import { displayStatus, expiringInDays } from "../lib/status"
import { subscriptionsMessages } from "../messages"
import type { Subscription } from "../types"
import { DeleteSubscriptionDialog } from "./delete-subscription-dialog"
import { EditSubscriptionPeek } from "./edit-subscription-peek"
import { SubscriptionStatusBadge } from "./subscription-status-badge"

/**
 * Customer filter values: customer ids, plus a non-numeric sentinel for platform-owned rows so
 * a customer named "Platform" never collides with it.
 */
const PLATFORM_FILTER = "platform"

type SubscriptionsTableProps = {
  /** The list page passes its query (loading and error states); embedded lists pass rows. */
  query?: UseQueryResult<Subscription[]>
  subscriptions?: Subscription[]
  /** On a customer's page the customer is implied. */
  hideCustomer?: boolean
  /** Search, filters and column settings; off for short embedded lists. */
  toolbar?: boolean
  /** Shown when there are no subscriptions at all. */
  emptyText?: string
}

/** The tags in use as filter options. */
function tagOptions(rows: Subscription[]) {
  return [...new Set(rows.flatMap((s) => s.tags))]
    .sort((a, b) => a.localeCompare(b))
    .map((tag) => ({ value: tag, label: tag }))
}

export function SubscriptionsTable({
  query,
  subscriptions,
  hideCustomer = false,
  toolbar = true,
  emptyText,
}: SubscriptionsTableProps) {
  const t = useMessages(subscriptionsMessages)
  const isOperator = useIsOperator()
  const isAdmin = useIsAdmin()
  const common = useMessages(commonMessages)
  const localize = useLocalizedPath()
  const errorMessage = useErrorMessage()
  const status = useSubscriptionStatus()
  const [editing, setEditing] = useState<Subscription | null>(null)
  const [deleting, setDeleting] = useState<Subscription | null>(null)
  const { columns: c, filter: f } = t
  const ownerName = (s: Subscription) => s.customer_name ?? t.platform

  const columns: DataViewColumn<Subscription>[] = [
    {
      id: "domain",
      header: c.domain,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (s) => (
        <PrimaryCell
          icon={GlobeIcon}
          title={s.domain}
          subtitle={
            hideCustomer ? s.plan_name : `${ownerName(s)} · ${s.plan_name}`
          }
        />
      ),
      sortValue: (s) => s.domain,
    },
    ...(hideCustomer
      ? []
      : [
          {
            id: "customer",
            header: c.customer,
            defaultHidden: true,
            cell: (s: Subscription) =>
              s.customer_name ?? (
                <MutedCell>
                  <span title={t.platformHint}>{t.platform}</span>
                </MutedCell>
              ),
            sortValue: (s: Subscription) => ownerName(s),
          },
        ]),
    {
      id: "plan",
      header: c.plan,
      defaultHidden: true,
      cell: (s) => s.plan_name,
      sortValue: (s) => s.plan_name,
    },
    {
      id: "tags",
      header: c.tags,
      width: "minmax(6rem,1fr)",
      hideBelow: "md",
      cell: (s) =>
        s.tags.length > 0 ? (
          <span className="flex flex-wrap gap-1">
            {s.tags.map((tag) => (
              <Badge key={tag} variant="secondary" size="sm">
                {tag}
              </Badge>
            ))}
          </span>
        ) : (
          <MutedCell>—</MutedCell>
        ),
    },
    {
      id: "status",
      header: c.status,
      width: "max-content",
      cell: (s) => <SubscriptionStatusBadge subscription={s} />,
      sortValue: (s) => displayStatus(s),
    },
    {
      id: "ends",
      header: c.endsAt,
      width: "max-content",
      hideBelow: "sm",
      cell: (s) => {
        const left = expiringInDays(s)
        return (
          <span className="flex flex-col leading-[18px]">
            <DateCell value={s.ends_at} day empty={t.noEnd} />
            {left !== null ? (
              <span className="text-[13px] text-error">{t.endsIn(left)}</span>
            ) : null}
          </span>
        )
      },
      sortValue: (s) => s.ends_at,
    },
    {
      id: "sysUser",
      header: c.sysUser,
      width: "max-content",
      hideBelow: "lg",
      cell: (s) => <MutedCell mono>{s.sys_user}</MutedCell>,
      sortValue: (s) => s.sys_user,
    },
    {
      id: "created",
      header: c.createdAt,
      width: "max-content",
      align: "right",
      hideBelow: "md",
      cell: (s) => <DateCell value={s.created_at} />,
      sortValue: (s) => s.created_at,
    },
  ]

  const filters: DataViewFilter<Subscription>[] = [
    {
      id: "status",
      label: f.label,
      pinned: true,
      options: (["active", "expiring", "suspended", "expired"] as const).map(
        (value) => ({ value, label: f[value] })
      ),
      value: (s) => [
        displayStatus(s),
        ...(expiringInDays(s) !== null ? ["expiring"] : []),
      ],
    },
    {
      id: "plan",
      label: f.plan,
      pinned: true,
      options: (rows) => optionsFrom(rows, (s) => s.plan_name),
      value: (s) => s.plan_name,
    },
    ...(hideCustomer
      ? []
      : [
          {
            id: "customer",
            label: f.customer,
            pinned: true,
            options: (rows: Subscription[]) => {
              const names = new Map(
                rows.map((s) => [String(s.customer_id), s.customer_name])
              )
              const customers = optionsFrom(
                rows,
                (s) => (s.customer_id === null ? null : String(s.customer_id)),
                (id) => names.get(id) ?? id
              )
              return rows.some((s) => s.customer_id === null)
                ? [{ value: PLATFORM_FILTER, label: f.platform }, ...customers]
                : customers
            },
            value: (s: Subscription) =>
              s.customer_id === null ? PLATFORM_FILTER : String(s.customer_id),
          },
        ]),
    {
      id: "tag",
      label: t.tags.filter,
      pinned: true,
      options: (rows) => tagOptions(rows),
      value: (s) => s.tags,
    },
    {
      id: "php",
      label: f.php,
      options: [
        { value: "on", label: f.phpOn },
        { value: "off", label: f.phpOff },
      ],
      value: (s) => (s.php_enabled ? "on" : "off"),
    },
  ]

  const groupings: DataViewGrouping<Subscription>[] = [
    {
      id: "tag",
      label: t.tags.filter,
      noneLabel: t.tags.none,
      value: (s) => s.tags.map((tag) => ({ key: tag, label: tag })),
    },
  ]

  function changeStatus(s: Subscription, action: "suspend" | "resume") {
    status.mutate(
      { id: s.id, action },
      { onError: (error) => toast.error(errorMessage(error)) }
    )
  }

  return (
    <>
      <DataView
        id={hideCustomer ? "customer-subscriptions" : "subscriptions"}
        urlPrefix={hideCustomer ? "subs" : undefined}
        query={query}
        rows={subscriptions}
        columns={columns}
        filters={filters}
        groupings={groupings}
        toolbar={toolbar}
        getRowId={(s) => s.id}
        rowHref={(s) => localize(`/subscriptions/${s.id}`)}
        rowLabel={(s) => s.domain}
        search={(s) =>
          `${s.domain} ${ownerName(s)} ${s.plan_name} ${s.sys_user} ${s.tags.join(" ")}`
        }
        searchPlaceholder={t.search}
        defaultSort={{ id: "domain", desc: false }}
        empty={{
          icon: <ServerIcon />,
          title: t.empty.title,
          description: emptyText ?? t.empty.description,
          action:
            isOperator && !hideCustomer ? (
              <OpenCreateButton label={t.add} />
            ) : undefined,
        }}
        rowActions={
          !isOperator
            ? undefined
            : (s) => {
                const shown = displayStatus(s)
                return (
                  <>
                    <RowQuickAction
                      label={shown === "expired" ? t.detail.renew : common.edit}
                      icon={PencilIcon}
                      onClick={() => setEditing(s)}
                    />
                    <RowActionsMenu
                      label={t.actionsFor(s.domain)}
                      actions={[
                        {
                          label:
                            shown === "expired" ? t.detail.renew : common.edit,
                          icon: PencilIcon,
                          onSelect: () => setEditing(s),
                        },
                        {
                          // Customer ↔ platform; the edit peek's owner picker.
                          label: t.detail.changeOwner,
                          icon: ArrowLeftRightIcon,
                          onSelect: () => setEditing(s),
                        },
                        shown === "active"
                          ? {
                              label: t.detail.suspend,
                              icon: CirclePauseIcon,
                              onSelect: () => changeStatus(s, "suspend"),
                            }
                          : {
                              label: t.detail.resume,
                              icon: CirclePlayIcon,
                              // Expired ones need a new end date first ("Extend term").
                              disabled: shown === "expired",
                              onSelect: () => changeStatus(s, "resume"),
                            },
                        // Deleting is for full admins only.
                        ...(isAdmin
                          ? [
                              {
                                label: common.delete,
                                icon: Trash2Icon,
                                destructive: true,
                                onSelect: () => setDeleting(s),
                              },
                            ]
                          : []),
                      ]}
                    />
                  </>
                )
              }
        }
      />
      {isOperator ? (
        <>
          <EditSubscriptionPeek
            subscription={editing}
            onClose={() => setEditing(null)}
          />
          {isAdmin && deleting ? (
            <DeleteSubscriptionDialog
              key={deleting.id}
              subscription={deleting}
              open
              onOpenChange={(open) => !open && setDeleting(null)}
            />
          ) : null}
        </>
      ) : null}
    </>
  )
}
