import type { UseQueryResult } from "@tanstack/react-query"
import {
  LogInIcon,
  PencilIcon,
  Trash2Icon,
  UserIcon,
  UsersIcon,
} from "lucide-react"
import { useMemo, useState } from "react"
import { useNavigate } from "react-router"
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
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { useImpersonate, useIsAdmin } from "@/features/auth"
import { useSubscriptions } from "@/features/subscriptions"
import { commonMessages, useLocalizedPath, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { customersMessages } from "../messages"
import type { Customer } from "../types"
import { DeleteCustomerDialog, EditCustomerPeek } from "./customer-dialogs"

export function CustomersTable({
  query,
}: {
  query: UseQueryResult<Customer[]>
}) {
  const t = useMessages(customersMessages)
  const common = useMessages(commonMessages)
  const localize = useLocalizedPath()
  const navigate = useNavigate()
  const errorMessage = useErrorMessage()
  const impersonate = useImpersonate()
  // Staff manage customers but cannot delete them.
  const isAdmin = useIsAdmin()
  const subscriptions = useSubscriptions().data
  const [editing, setEditing] = useState<Customer | null>(null)
  const [deleting, setDeleting] = useState<Customer | null>(null)
  const { columns: c, filters: f } = t

  // The list API has no counts; the subscriptions list (cached app-wide) gives them.
  const counts = useMemo(() => {
    const map = new Map<number, number>()
    for (const s of subscriptions ?? []) {
      // Platform-owned subscriptions belong to no customer.
      if (s.customer_id === null) continue
      map.set(s.customer_id, (map.get(s.customer_id) ?? 0) + 1)
    }
    return map
  }, [subscriptions])
  const count = (customer: Customer) => counts.get(customer.id) ?? 0

  const columns: DataViewColumn<Customer>[] = [
    {
      id: "name",
      header: c.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (x) => (
        <PrimaryCell icon={UserIcon} title={x.name} subtitle={x.email} />
      ),
      sortValue: (x) => x.name,
    },
    {
      id: "company",
      header: c.company,
      hideBelow: "md",
      cell: (x) => (x.company ? x.company : <MutedCell>—</MutedCell>),
      sortValue: (x) => x.company,
    },
    {
      id: "subscriptions",
      header: c.subscriptions,
      width: "max-content",
      align: "right",
      className: "tabular-nums",
      cell: (x) =>
        subscriptions ? (
          count(x) || <MutedCell>0</MutedCell>
        ) : (
          <MutedCell>…</MutedCell>
        ),
      sortValue: (x) => count(x),
    },
    {
      id: "phone",
      header: c.phone,
      width: "max-content",
      hideBelow: "lg",
      className: "tabular-nums",
      cell: (x) => <MutedCell>{x.phone ?? "—"}</MutedCell>,
    },
    {
      id: "created",
      header: c.createdAt,
      width: "max-content",
      align: "right",
      hideBelow: "sm",
      cell: (x) => <DateCell value={x.created_at} />,
      sortValue: (x) => x.created_at,
    },
  ]

  const filters: DataViewFilter<Customer>[] = [
    {
      id: "subs",
      label: f.hasSubscriptions,
      pinned: true,
      single: true,
      options: [
        { value: "yes", label: f.withSubscriptions },
        { value: "no", label: f.withoutSubscriptions },
      ],
      value: (x) => (count(x) > 0 ? "yes" : "no"),
    },
    {
      id: "company",
      label: f.company,
      options: (rows) => optionsFrom(rows, (x) => x.company),
      value: (x) => x.company,
    },
  ]

  return (
    <>
      <DataView
        id="customers"
        query={query}
        columns={columns}
        filters={filters}
        getRowId={(x) => x.id}
        rowHref={(x) => localize(`/customers/${x.id}`)}
        rowLabel={(x) => x.name}
        search={(x) =>
          [x.name, x.email, x.company, x.phone].filter(Boolean).join(" ")
        }
        searchPlaceholder={t.search}
        defaultSort={{ id: "name", desc: false }}
        empty={{
          icon: <UsersIcon />,
          title: t.empty.title,
          description: t.empty.description,
          action: <OpenCreateButton label={t.add} />,
        }}
        rowActions={(x) => (
          <>
            <RowQuickAction
              label={common.edit}
              icon={PencilIcon}
              onClick={() => setEditing(x)}
            />
            <RowActionsMenu
              label={t.actionsFor(x.name)}
              actions={[
                {
                  label: t.impersonate.action,
                  icon: LogInIcon,
                  disabled: impersonate.isPending,
                  onSelect: () =>
                    impersonate.mutate(x.id, {
                      onSuccess: () =>
                        void navigate(localize("/subscriptions")),
                      onError: (error) =>
                        toast.error(
                          errorMessage(error, { 400: t.impersonate.failed })
                        ),
                    }),
                },
                {
                  label: common.edit,
                  icon: PencilIcon,
                  onSelect: () => setEditing(x),
                },
                ...(isAdmin
                  ? [
                      {
                        label: common.delete,
                        icon: Trash2Icon,
                        destructive: true,
                        onSelect: () => setDeleting(x),
                      },
                    ]
                  : []),
              ]}
            />
          </>
        )}
      />
      <EditCustomerPeek customer={editing} onClose={() => setEditing(null)} />
      {isAdmin ? (
        <DeleteCustomerDialog
          customer={deleting}
          onClose={() => setDeleting(null)}
        />
      ) : null}
    </>
  )
}
