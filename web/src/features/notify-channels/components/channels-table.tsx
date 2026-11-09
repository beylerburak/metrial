import type { UseQueryResult } from "@tanstack/react-query"
import {
  BellRingIcon,
  GlobeIcon,
  MailIcon,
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
  DateCell,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { Button } from "@/components/ui/button"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  useRemoveChannel,
  useTestChannel,
  useUpdateChannel,
} from "../hooks/use-channels"
import { channelsMessages } from "../messages"
import type { NotificationChannel } from "../types"
import { ChannelDialog } from "./channel-dialog"

function target(channel: NotificationChannel): string {
  return channel.to ?? channel.url ?? channel.chat_id ?? ""
}

const KIND_ICONS = {
  email: MailIcon,
  webhook: GlobeIcon,
  telegram: SendIcon,
}

export function ChannelsTable({
  query,
  onCreate,
}: {
  query: UseQueryResult<NotificationChannel[]>
  onCreate: () => void
}) {
  const t = useMessages(channelsMessages)
  const errorMessage = useErrorMessage()
  const test = useTestChannel()
  const update = useUpdateChannel()
  const remove = useRemoveChannel()
  const [editing, setEditing] = useState<NotificationChannel | null>(null)
  const [removing, setRemoving] = useState<NotificationChannel | null>(null)

  function sendTest(channel: NotificationChannel) {
    test.mutate(channel.id, {
      onSuccess: () => toast.success(t.testSent(channel.name)),
      onError: (error) => toast.error(errorMessage(error)),
    })
  }

  const columns: DataViewColumn<NotificationChannel>[] = [
    {
      id: "name",
      header: t.columns.name,
      width: "minmax(12rem,2fr)",
      hideable: false,
      sortValue: (c) => c.name,
      cell: (c) => (
        <PrimaryCell
          icon={KIND_ICONS[c.kind]}
          title={c.name}
          subtitle={t.kinds[c.kind]}
        />
      ),
    },
    {
      id: "kind",
      header: t.columns.kind,
      width: "max-content",
      hideBelow: "lg",
      defaultHidden: true,
      sortValue: (c) => c.kind,
      cell: (c) => <MutedCell>{t.kinds[c.kind]}</MutedCell>,
    },
    {
      id: "target",
      header: t.columns.target,
      width: "minmax(10rem,2fr)",
      hideBelow: "md",
      sortValue: (c) => target(c),
      cell: (c) => (
        <span className="flex min-w-0 flex-col">
          <MutedCell mono>{target(c) || "—"}</MutedCell>
          {c.has_secret ? (
            <span className="truncate text-caption text-muted-foreground">
              {t.secretStored}
            </span>
          ) : null}
        </span>
      ),
    },
    {
      id: "status",
      header: t.columns.status,
      width: "minmax(8rem,1fr)",
      sortValue: (c) => c.enabled,
      cell: (c) => (
        <span className="flex min-w-0 flex-col items-start gap-1">
          <Switch
            size="sm"
            checked={c.enabled}
            aria-label={`${c.name}: ${c.enabled ? t.enabled : t.disabled}`}
            disabled={update.isPending}
            onCheckedChange={(enabled) =>
              update.mutate(
                { id: c.id, changes: { enabled } },
                { onError: (error) => toast.error(errorMessage(error)) }
              )
            }
          />
          {c.last_error ? (
            <span
              className="max-w-full truncate text-caption text-error"
              title={c.last_error}
            >
              {t.failing}: {c.last_error.slice(0, 60)}
            </span>
          ) : null}
        </span>
      ),
    },
    {
      id: "last",
      header: t.columns.lastDelivered,
      width: "max-content",
      hideBelow: "sm",
      sortValue: (c) => c.last_delivered_at,
      cell: (c) => (
        <DateCell value={c.last_delivered_at} relative empty={t.never} />
      ),
    },
  ]

  const filters: DataViewFilter<NotificationChannel>[] = [
    {
      id: "kind",
      label: t.columns.kind,
      pinned: true,
      options: (["email", "webhook", "telegram"] as const).map((value) => ({
        value,
        label: t.kinds[value],
      })),
      value: (c) => c.kind,
    },
    {
      id: "status",
      label: t.columns.status,
      pinned: true,
      options: [
        { value: "enabled", label: t.filter.enabled },
        { value: "disabled", label: t.filter.disabled },
        { value: "failing", label: t.filter.failing },
      ],
      value: (c) => [
        c.enabled ? "enabled" : "disabled",
        ...(c.last_error ? ["failing"] : []),
      ],
    },
  ]

  return (
    <>
      <DataView
        id="notification-channels"
        query={query}
        columns={columns}
        filters={filters}
        getRowId={(c) => c.id}
        rowLabel={(c) => c.name}
        onRowClick={setEditing}
        search={(c) => `${c.name} ${t.kinds[c.kind]} ${target(c)}`}
        searchPlaceholder={t.search}
        defaultSort={{ id: "name", desc: false }}
        empty={{
          icon: <BellRingIcon />,
          title: t.empty.title,
          description: t.empty.description,
          action: (
            <Button onClick={onCreate}>
              <PlusIcon />
              {t.add}
            </Button>
          ),
        }}
        rowActions={(c) => (
          <>
            <RowQuickAction
              label={t.test}
              icon={SendIcon}
              onClick={() => sendTest(c)}
            />
            <RowActionsMenu
              label={t.actionsFor(c.name)}
              actions={[
                { label: t.test, icon: SendIcon, onSelect: () => sendTest(c) },
                {
                  label: t.edit,
                  icon: PencilIcon,
                  onSelect: () => setEditing(c),
                },
                {
                  label: t.remove,
                  icon: Trash2Icon,
                  destructive: true,
                  onSelect: () => {
                    remove.reset()
                    setRemoving(c)
                  },
                },
              ]}
            />
          </>
        )}
      />
      <ChannelDialog
        open={editing !== null}
        channel={editing}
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
