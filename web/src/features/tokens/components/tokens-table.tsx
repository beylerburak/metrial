import type { UseQueryResult } from "@tanstack/react-query"
import { KeyRoundIcon, PlusIcon, Trash2Icon } from "lucide-react"
import { useState } from "react"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import {
  DataView,
  DateCell,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Switch } from "@/components/ui/switch"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { useCustomers } from "@/features/customers"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { useFormatters } from "@/lib/use-formatters"

import { useRevokeToken, useSetTokenEnabled } from "../hooks/use-tokens"
import { tokensMessages } from "../messages"
import type { ApiToken } from "../types"

/** API keys list: name over key hint, scope, dates, an Enabled switch and a `…` menu. */
export function TokensTable({
  query,
  onCreate,
}: {
  query: UseQueryResult<ApiToken[]>
  onCreate: () => void
}) {
  const t = useMessages(tokensMessages)
  const { formatDateTime } = useFormatters()
  const errorMessage = useErrorMessage()
  const tokens = query.data ?? []
  const customers = useCustomers({
    enabled: tokens.some((token) => token.customer_id !== null),
  })
  const revoke = useRevokeToken()
  const toggle = useSetTokenEnabled()
  const [revoking, setRevoking] = useState<ApiToken | null>(null)
  // Expiry is judged against the time the page was opened.
  const [now] = useState(() => Date.now())
  const isExpired = (token: ApiToken) =>
    token.expires_at !== null && Date.parse(token.expires_at) <= now

  function scope(token: ApiToken) {
    if (token.customer_id === null) return t.admin
    const customer = customers.data?.find((c) => c.id === token.customer_id)
    return t.customer(customer?.name ?? `#${token.customer_id}`)
  }

  const columns: DataViewColumn<ApiToken>[] = [
    {
      id: "name",
      header: t.columns.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (token) => (
        <PrimaryCell
          icon={KeyRoundIcon}
          title={token.name}
          subtitle={token.hint ? `••••••${token.hint}` : undefined}
        />
      ),
      sortValue: (token) => token.name,
    },
    {
      id: "scope",
      header: t.columns.scope,
      width: "minmax(8rem,1fr)",
      hideBelow: "md",
      cell: (token) => <MutedCell>{scope(token)}</MutedCell>,
      sortValue: (token) => scope(token),
    },
    {
      id: "owner",
      header: t.columns.owner,
      width: "minmax(11rem,1.2fr)",
      hideBelow: "lg",
      // The panel user (admin or staff) who created the token; older tokens have none.
      cell: (token) => <MutedCell>{token.user_email ?? "—"}</MutedCell>,
      sortValue: (token) => token.user_email ?? "",
    },
    {
      id: "created",
      header: t.columns.created,
      width: "max-content",
      hideBelow: "lg",
      cell: (token) => <DateCell value={token.created_at} />,
      sortValue: (token) => token.created_at,
    },
    {
      id: "lastUsed",
      header: t.columns.lastUsed,
      width: "max-content",
      hideBelow: "sm",
      cell: (token) => (
        <DateCell value={token.last_used_at} relative empty={t.never} />
      ),
      sortValue: (token) => token.last_used_at,
    },
    {
      id: "expires",
      header: t.columns.expires,
      width: "max-content",
      hideBelow: "lg",
      cell: (token) =>
        token.expires_at && isExpired(token) ? (
          <Badge
            variant="destructive"
            size="sm"
            title={formatDateTime(token.expires_at)}
          >
            {t.expired}
          </Badge>
        ) : (
          <DateCell value={token.expires_at} empty={t.never} />
        ),
      sortValue: (token) => token.expires_at,
    },
    {
      id: "enabled",
      header: t.columns.enabled,
      width: "max-content",
      cell: (token) => (
        <Tooltip>
          {/* A wrapper: the trigger's data-state would replace the Switch's own. */}
          <TooltipTrigger asChild>
            <span className="inline-flex">
              <Switch
                checked={token.enabled}
                aria-label={t.enabledFor(token.name)}
                onCheckedChange={(enabled) =>
                  toggle.mutate({ name: token.name, enabled })
                }
              />
            </span>
          </TooltipTrigger>
          <TooltipContent>
            {token.enabled ? t.disable : t.enable}
          </TooltipContent>
        </Tooltip>
      ),
      sortValue: (token) => token.enabled,
    },
  ]

  const filters: DataViewFilter<ApiToken>[] = [
    {
      id: "scope",
      label: t.filter.scope,
      pinned: true,
      options: (rows) => [
        ...(rows.some((r) => r.customer_id === null)
          ? [{ value: "admin", label: t.admin }]
          : []),
        ...(rows.some((r) => r.customer_id !== null)
          ? [{ value: "customer", label: t.filter.customer }]
          : []),
      ],
      value: (token) => (token.customer_id === null ? "admin" : "customer"),
    },
    {
      id: "status",
      label: t.filter.status,
      pinned: true,
      options: [
        { value: "enabled", label: t.filter.enabled },
        { value: "disabled", label: t.filter.disabled },
        { value: "expired", label: t.filter.expired },
      ],
      value: (token) => [
        token.enabled ? "enabled" : "disabled",
        ...(isExpired(token) ? ["expired"] : []),
      ],
    },
  ]

  return (
    <>
      <DataView
        id="tokens"
        query={query}
        columns={columns}
        filters={filters}
        getRowId={(token) => token.id}
        rowLabel={(token) => token.name}
        search={(token) =>
          `${token.name} ${scope(token)} ${token.user_email ?? ""}`
        }
        searchPlaceholder={t.search}
        defaultSort={{ id: "name", desc: false }}
        empty={{
          icon: <KeyRoundIcon />,
          title: t.empty.title,
          description: t.empty.description,
          action: (
            <Button onClick={onCreate}>
              <PlusIcon />
              {t.add}
            </Button>
          ),
        }}
        rowActions={(token) => (
          <RowActionsMenu
            label={t.actionsFor(token.name)}
            actions={[
              {
                label: t.revoke,
                icon: Trash2Icon,
                destructive: true,
                onSelect: () => {
                  revoke.reset()
                  setRevoking(token)
                },
              },
            ]}
          />
        )}
      />
      <ConfirmDialog
        open={revoking !== null}
        onOpenChange={(open) => !open && setRevoking(null)}
        title={t.revokeDialog.title(revoking?.name ?? "")}
        description={t.revokeDialog.description}
        submitLabel={t.revokeDialog.submit}
        destructive
        isPending={revoke.isPending}
        error={revoke.isError ? errorMessage(revoke.error) : null}
        onConfirm={() =>
          revoking &&
          revoke.mutate(revoking.name, { onSuccess: () => setRevoking(null) })
        }
      />
    </>
  )
}
