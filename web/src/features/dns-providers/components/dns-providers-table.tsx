import type { UseQueryResult } from "@tanstack/react-query"
import {
  CloudIcon,
  PencilIcon,
  PlusIcon,
  SendIcon,
  Trash2Icon,
} from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import {
  DataView,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  useRemoveDnsProvider,
  useTestDnsProvider,
} from "../hooks/use-dns-providers"
import { dnsProvidersMessages } from "../messages"
import type { DnsProvider } from "../types"
import { DnsProviderDialog } from "./dns-provider-dialog"

export function DnsProvidersTable({
  query,
  onCreate,
}: {
  query: UseQueryResult<DnsProvider[]>
  onCreate: () => void
}) {
  const t = useMessages(dnsProvidersMessages)
  const errorMessage = useErrorMessage()
  const test = useTestDnsProvider()
  const remove = useRemoveDnsProvider()
  const [editing, setEditing] = useState<DnsProvider | null>(null)
  const [removing, setRemoving] = useState<DnsProvider | null>(null)

  function runTest(p: DnsProvider) {
    test.mutate(p.id, {
      onSuccess: (r) =>
        r.ok
          ? toast.success(t.testOk(p.name))
          : toast.error(t.testFailed(p.name, r.message)),
      onError: (error) => toast.error(errorMessage(error)),
    })
  }

  const columns: DataViewColumn<DnsProvider>[] = [
    {
      id: "name",
      header: t.columns.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (p) => p.name,
      cell: (p) => (
        <PrimaryCell
          icon={CloudIcon}
          title={p.name}
          subtitle={t.kinds[p.kind] ?? p.kind}
        />
      ),
    },
    {
      id: "kind",
      header: t.columns.kind,
      width: "max-content",
      hideBelow: "md",
      sortValue: (p) => p.kind,
      cell: (p) => <MutedCell>{t.kinds[p.kind] ?? p.kind}</MutedCell>,
    },
    {
      id: "credentials",
      header: t.columns.credentials,
      width: "max-content",
      sortValue: (p) => p.has_credentials,
      cell: (p) =>
        p.has_credentials ? (
          <Badge size="sm" variant="success">
            {t.stored}
          </Badge>
        ) : (
          <MutedCell>{t.none}</MutedCell>
        ),
    },
    {
      id: "domains",
      header: t.columns.domains,
      width: "max-content",
      align: "right",
      hideBelow: "sm",
      sortValue: (p) => p.domains,
      cell: (p) => <MutedCell className="tabular-nums">{p.domains}</MutedCell>,
    },
  ]

  const filters: DataViewFilter<DnsProvider>[] = [
    {
      id: "kind",
      label: t.columns.kind,
      pinned: true,
      options: (["cloudflare", "manual"] as const).map((value) => ({
        value,
        label: t.kinds[value],
      })),
      value: (p) => p.kind,
    },
    {
      id: "credentials",
      label: t.columns.credentials,
      options: [
        { value: "stored", label: t.stored },
        { value: "none", label: t.none },
      ],
      value: (p) => (p.has_credentials ? "stored" : "none"),
    },
  ]

  return (
    <>
      <DataView
        id="dns-providers"
        query={query}
        columns={columns}
        filters={filters}
        getRowId={(p) => p.id}
        rowLabel={(p) => p.name}
        onRowClick={setEditing}
        search={(p) => `${p.name} ${t.kinds[p.kind] ?? p.kind}`}
        searchPlaceholder={t.search}
        defaultSort={{ id: "name", desc: false }}
        empty={{
          icon: <CloudIcon />,
          title: t.empty.title,
          description: t.empty.description,
          action: (
            <Button onClick={onCreate}>
              <PlusIcon />
              {t.add}
            </Button>
          ),
        }}
        rowActions={(p) => (
          <>
            <RowQuickAction
              label={t.edit}
              icon={PencilIcon}
              onClick={() => setEditing(p)}
            />
            <RowActionsMenu
              label={t.actionsFor(p.name)}
              actions={[
                ...(p.kind === "cloudflare"
                  ? [
                      {
                        label: t.test,
                        icon: SendIcon,
                        onSelect: () => runTest(p),
                      },
                    ]
                  : []),
                {
                  label: t.edit,
                  icon: PencilIcon,
                  onSelect: () => setEditing(p),
                },
                {
                  label: t.remove,
                  icon: Trash2Icon,
                  destructive: true,
                  onSelect: () => {
                    remove.reset()
                    setRemoving(p)
                  },
                },
              ]}
            />
          </>
        )}
      />
      <DnsProviderDialog
        open={editing !== null}
        provider={editing}
        onClose={() => setEditing(null)}
      />
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(open) => !open && setRemoving(null)}
        title={t.removeDialog.title(removing?.name ?? "")}
        description={t.removeDialog.description}
        submitLabel={t.removeDialog.submit}
        destructive
        isPending={remove.isPending}
        error={remove.isError ? errorMessage(remove.error) : null}
        onConfirm={() =>
          removing &&
          remove.mutate(removing.id, { onSuccess: () => setRemoving(null) })
        }
      />
    </>
  )
}
