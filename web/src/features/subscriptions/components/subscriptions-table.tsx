import type { UseQueryResult } from "@tanstack/react-query"
import {
  ArrowLeftRightIcon,
  CirclePauseIcon,
  CirclePlayIcon,
  CircleAlertIcon,
  GaugeIcon,
  OctagonAlertIcon,
  PencilIcon,
  ServerIcon,
  Trash2Icon,
} from "lucide-react"
import { useMemo, useState } from "react"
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
import { SiteMark } from "@/components/shared/site-mark"
import { Badge } from "@/components/ui/badge"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { attentionMessages, useAttention } from "@/features/attention"
import type { Attention } from "@/features/attention"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { useIsAdmin, useIsOperator } from "@/features/auth"
import { DeploymentStatusBadge } from "@/features/git-deploy"
import { commonMessages, useLocalizedPath, useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"
import { useErrorMessage } from "@/lib/use-error-message"

import { useSubscriptionStatus } from "../hooks/use-change-subscription-status"
import { shortRepository } from "../lib/repository"
import { displayStatus, expiringInDays } from "../lib/status"
import { subscriptionsMessages } from "../messages"
import type { ProjectRow, Subscription } from "../types"
import { DeleteSubscriptionDialog } from "./delete-subscription-dialog"
import { EditSubscriptionPeek } from "./edit-subscription-peek"
import { LimitsDialog } from "./limits-dialog"
import { SubscriptionStatusBadge } from "./subscription-status-badge"

/**
 * Customer filter values: customer ids, plus a non-numeric sentinel for rows without a
 * customer.
 */
const NO_CUSTOMER_FILTER = "none"

type SubscriptionsTableProps = {
  /** The list page passes its query (loading and error states); embedded lists pass rows. */
  query?: UseQueryResult<ProjectRow[]>
  subscriptions?: ProjectRow[]
  /** On a customer's page the customer is implied. */
  hideCustomer?: boolean
  /** The own view: no customer, plan or term; where it deploys from and its limits instead. */
  own?: boolean
  /** Search, filters and column settings; off for short embedded lists. */
  toolbar?: boolean
  /** Shown when there are no subscriptions at all. */
  emptyText?: string
}

/** The worst severity of a row's attention items; null when it has none. */
function worstSeverity(s: Subscription): "critical" | "warning" | null {
  if (!s.attention) return null
  if (s.attention.critical > 0) return "critical"
  return s.attention.warning > 0 ? "warning" : null
}

/** The tags in use as filter options. */
function tagOptions(rows: ProjectRow[]) {
  return [...new Set(rows.flatMap((s) => s.tags))]
    .sort((a, b) => a.localeCompare(b))
    .map((tag) => ({ value: tag, label: tag }))
}

export function SubscriptionsTable({
  query,
  subscriptions,
  hideCustomer = false,
  own = false,
  toolbar = true,
  emptyText,
}: SubscriptionsTableProps) {
  const t = useMessages(subscriptionsMessages)
  const isOperator = useIsOperator()
  const isAdmin = useIsAdmin()
  const common = useMessages(commonMessages)
  const localize = useLocalizedPath()
  const errorMessage = useErrorMessage()
  const { formatMegabytes, formatNumber } = useFormatters()
  const status = useSubscriptionStatus()
  const [editing, setEditing] = useState<Subscription | null>(null)
  const [deleting, setDeleting] = useState<Subscription | null>(null)
  const [limiting, setLimiting] = useState<number | null>(null)
  const { columns: c, filter: f } = t
  const attentionText = useMessages(attentionMessages)
  // Admins and staff get the item labels for the tooltip from the server-wide list (shared with
  // the header status pill); customers see counts only. A customer's page shows no column.
  const showAttention = !hideCustomer
  const items = useAttention(isOperator && showAttention).data?.items
  const itemsBySubscription = useMemo(() => {
    const map = new Map<number, Attention[]>()
    for (const item of items ?? []) {
      if (item.subscription_id === null) continue
      map.set(item.subscription_id, [
        ...(map.get(item.subscription_id) ?? []),
        item,
      ])
    }
    return map
  }, [items])

  function attentionTooltip(s: Subscription) {
    const own = itemsBySubscription.get(s.id)
    if (own && own.length > 0) {
      return own.map((item) => {
        const text =
          attentionText.kinds[item.kind]?.(item) ?? attentionText.other
        return item.label !== s.domain ? `${text} (${item.label})` : text
      })
    }
    const a = s.attention
    return [
      ...(a && a.critical > 0 ? [t.attentionCell.critical(a.critical)] : []),
      ...(a && a.warning > 0 ? [t.attentionCell.warning(a.warning)] : []),
    ]
  }
  const ownerName = (s: Subscription) => s.customer_name ?? t.noCustomer

  const repository = (s: ProjectRow) =>
    s.git_url
      ? [shortRepository(s.git_url), s.git_branch].filter(Boolean).join(" · ")
      : null
  const limitsText = (s: ProjectRow) =>
    [
      ...(s.memory_mb > 0 ? [formatMegabytes(s.memory_mb)] : []),
      ...(s.cpu_percent > 0
        ? [
            t.limits.cores(
              formatNumber(s.cpu_percent / 100),
              s.cpu_percent === 100
            ),
          ]
        : []),
    ].join(" · ") || t.limits.unlimited

  const columns: DataViewColumn<ProjectRow>[] = [
    {
      id: "domain",
      header: c.domain,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (s) => (
        <PrimaryCell
          media={
            <SiteMark domain={s.domain} dimmed={s.status !== "active"} tinted />
          }
          title={s.domain}
          subtitle={
            own ? repository(s) : hideCustomer ? undefined : ownerName(s)
          }
        />
      ),
      sortValue: (s) => s.domain,
    },
    ...(hideCustomer || own
      ? []
      : [
          {
            id: "customer",
            header: c.customer,
            defaultHidden: true,
            cell: (s: ProjectRow) =>
              s.customer_name ?? (
                <MutedCell>
                  <span title={t.noCustomerHint}>{t.noCustomer}</span>
                </MutedCell>
              ),
            sortValue: (s: ProjectRow) => ownerName(s),
          },
        ]),
    ...(own
      ? []
      : [
          {
            id: "plan",
            header: c.plan,
            width: "max-content",
            hideBelow: "sm",
            cell: (s) => s.plan_name ?? <MutedCell>—</MutedCell>,
            sortValue: (s) => s.plan_name,
          } satisfies DataViewColumn<ProjectRow>,
        ]),
    {
      id: "deployment",
      header: c.deployment,
      width: "max-content",
      hideBelow: "sm",
      defaultHidden: !own,
      cell: (s) =>
        s.deployment_status ? (
          <span className="inline-flex items-center gap-2">
            <DeploymentStatusBadge status={s.deployment_status} />
            <span className="text-secondary">
              <DateCell value={s.deployed_at} relative />
            </span>
          </span>
        ) : (
          <MutedCell>—</MutedCell>
        ),
      sortValue: (s) => s.deployed_at,
    },
    {
      id: "limits",
      header: c.limits,
      width: "max-content",
      hideBelow: "md",
      defaultHidden: !own,
      cell: (s) => <MutedCell mono>{limitsText(s)}</MutedCell>,
      sortValue: (s) => s.memory_mb || Number.MAX_SAFE_INTEGER,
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
      cell: (s) => <SubscriptionStatusBadge subscription={s} compact />,
      sortValue: (s) => displayStatus(s),
    },
    ...(showAttention
      ? [
          {
            id: "attention",
            header: c.attention,
            width: "max-content",
            cell: (s: ProjectRow) => {
              const worst = worstSeverity(s)
              if (!s.attention || worst === null) return null
              const Icon =
                worst === "critical" ? OctagonAlertIcon : CircleAlertIcon
              return (
                <Tooltip>
                  <TooltipTrigger asChild>
                    <span className="inline-flex">
                      <Badge
                        variant={
                          worst === "critical" ? "destructive" : "warning"
                        }
                        size="sm"
                      >
                        <Icon aria-hidden strokeWidth={1.5} />
                        {s.attention.critical + s.attention.warning}
                      </Badge>
                    </span>
                  </TooltipTrigger>
                  <TooltipContent>
                    <ul className="flex flex-col gap-0.5">
                      {attentionTooltip(s).map((line) => (
                        <li key={line}>{line}</li>
                      ))}
                    </ul>
                  </TooltipContent>
                </Tooltip>
              )
            },
            sortValue: (s: ProjectRow) =>
              (s.attention?.critical ?? 0) * 1000 + (s.attention?.warning ?? 0),
          } satisfies DataViewColumn<ProjectRow>,
        ]
      : []),
    ...(own
      ? []
      : [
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
                    <span className="text-[13px] text-error">
                      {t.endsIn(left)}
                    </span>
                  ) : null}
                </span>
              )
            },
            sortValue: (s) => s.ends_at,
          } satisfies DataViewColumn<ProjectRow>,
        ]),
    {
      id: "sysUser",
      header: c.sysUser,
      width: "max-content",
      defaultHidden: true,
      cell: (s) => <MutedCell mono>{s.sys_user}</MutedCell>,
      sortValue: (s) => s.sys_user,
    },
    {
      id: "created",
      header: c.createdAt,
      width: "max-content",
      align: "right",
      defaultHidden: true,
      cell: (s) => <DateCell value={s.created_at} />,
      sortValue: (s) => s.created_at,
    },
  ]

  const filters: DataViewFilter<ProjectRow>[] = [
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
    ...(showAttention
      ? [
          {
            id: "attention",
            label: f.attention,
            pinned: true,
            options: [
              { value: "any", label: f.attentionAny },
              { value: "critical", label: f.attentionCritical },
              { value: "warning", label: f.attentionWarning },
            ],
            // Rows without items match no option; the others match "any" and their worst.
            value: (s: ProjectRow) => {
              const worst = worstSeverity(s)
              return worst ? ["any", worst] : []
            },
          } satisfies DataViewFilter<ProjectRow>,
        ]
      : []),
    ...(own
      ? []
      : [
          {
            id: "plan",
            label: f.plan,
            pinned: true,
            options: (rows) => optionsFrom(rows, (s) => s.plan_name),
            value: (s) => s.plan_name,
          } satisfies DataViewFilter<ProjectRow>,
        ]),
    ...(hideCustomer || own
      ? []
      : [
          {
            id: "customer",
            label: f.customer,
            pinned: true,
            options: (rows: ProjectRow[]) => {
              const names = new Map(
                rows.map((s) => [String(s.customer_id), s.customer_name])
              )
              const customers = optionsFrom(
                rows,
                (s) => (s.customer_id === null ? null : String(s.customer_id)),
                (id) => names.get(id) ?? id
              )
              return rows.some((s) => s.customer_id === null)
                ? [
                    { value: NO_CUSTOMER_FILTER, label: f.noCustomer },
                    ...customers,
                  ]
                : customers
            },
            value: (s: ProjectRow) =>
              s.customer_id === null
                ? NO_CUSTOMER_FILTER
                : String(s.customer_id),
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

  const groupings: DataViewGrouping<ProjectRow>[] = [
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
        id={
          own
            ? "own-projects"
            : hideCustomer
              ? "customer-subscriptions"
              : "subscriptions"
        }
        urlPrefix={hideCustomer ? "subs" : undefined}
        query={query}
        rows={subscriptions}
        columns={columns}
        filters={filters}
        groupings={groupings}
        toolbar={toolbar}
        getRowId={(s) => s.id}
        rowHref={(s) => localize(`/projects/${s.id}`)}
        rowLabel={(s) => s.domain}
        search={(s) =>
          [
            s.domain,
            own ? s.git_url : ownerName(s),
            own ? null : s.plan_name,
            s.sys_user,
            ...s.tags,
          ]
            .filter(Boolean)
            .join(" ")
        }
        searchPlaceholder={own ? t.own.search : t.search}
        defaultSort={{ id: "domain", desc: false }}
        empty={{
          icon: <ServerIcon />,
          title: own ? t.own.emptyTitle : t.empty.title,
          description:
            emptyText ?? (own ? t.own.emptyDescription : t.empty.description),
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
                // An own project has no owner, plan or term to edit; its limits instead. An
                // expired one still needs a new end date.
                const primary =
                  own && shown !== "expired"
                    ? {
                        label: t.limits.title,
                        icon: GaugeIcon,
                        open: () => setLimiting(s.id),
                      }
                    : {
                        label:
                          shown === "expired" ? t.detail.renew : common.edit,
                        icon: PencilIcon,
                        open: () => setEditing(s),
                      }
                return (
                  <>
                    <RowQuickAction
                      label={primary.label}
                      icon={primary.icon}
                      onClick={primary.open}
                    />
                    <RowActionsMenu
                      label={t.actionsFor(s.domain)}
                      actions={[
                        {
                          label: primary.label,
                          icon: primary.icon,
                          onSelect: primary.open,
                        },
                        {
                          // Customer ↔ no customer; the edit peek's owner picker.
                          label: own
                            ? t.detail.giveToCustomer
                            : t.detail.changeOwner,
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
          {limiting !== null ? (
            <LimitsDialog
              key={limiting}
              projectId={limiting}
              onClose={() => setLimiting(null)}
            />
          ) : null}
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
