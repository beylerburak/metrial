import {
  ExternalLinkIcon,
  FolderTreeIcon,
  ForwardIcon,
  GaugeIcon,
  KeyRoundIcon,
  MailIcon,
  ReplyIcon,
  ShieldIcon,
  Trash2Icon,
} from "lucide-react"
import { useState, type ReactNode } from "react"

import { ConfirmDeleteDialog } from "@/components/shared/confirm-delete-dialog"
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
import { Badge } from "@/components/ui/badge"
import { useIsAdmin, useIsOperator } from "@/features/auth"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useMailMutations } from "../hooks/use-mail"
import { layoutMessages } from "../layout-messages"
import { mailMessages } from "../messages"
import { spamMessages } from "../spam-messages"
import type { SubscriptionSpam } from "../spam-types"
import type { Mailbox, MailboxCredentials, MailDomain } from "../types"
import { ToneBadge } from "./badges"
import { LayoutDialog } from "./layout-dialog"
import {
  AutoReplyDialog,
  CredentialsDialog,
  ForwardDialog,
  PasswordDialog,
  QuotaDialog,
} from "./mailbox-dialogs"
import { QuotaUsage } from "./quota-usage"
import { hasOwnSettings, mailboxParent, useSpamSummary } from "./spam/format"
import { SpamDialog } from "./spam/spam-dialog"
import { useOpenWebmail } from "../hooks/use-webmail-sso"
import { webmailOf } from "./webmail-link"

type Panel = {
  kind:
    | "quota"
    | "autoreply"
    | "forward"
    | "password"
    | "layout"
    | "spam"
    | "remove"
  id: number
}

type MailboxesTableProps = {
  mailboxes: Mailbox[]
  /** The subscription's domains; gives each mailbox its "Open webmail" action. */
  domains?: MailDomain[]
  /** Primary button of the "nothing yet" state. */
  emptyAction?: ReactNode
  /** The subscription's spam settings: adds the "Spam filter" column and menu item. */
  spam?: SubscriptionSpam
}

function usagePercent(m: Mailbox): number {
  return m.quota_mb > 0
    ? ((m.used_bytes ?? 0) / (m.quota_mb * 1024 * 1024)) * 100
    : 0
}

/** Mailboxes with usage bars and row actions (quota, auto-reply, password, delete). */
export function MailboxesTable({
  mailboxes,
  domains = [],
  emptyAction,
  spam,
}: MailboxesTableProps) {
  const t = useMessages(mailMessages).mailboxes
  const l = useMessages(layoutMessages)
  const isOperator = useIsOperator()
  const isAdmin = useIsAdmin()
  const s = useMessages(spamMessages)
  const sso = useOpenWebmail()
  const summary = useSpamSummary()
  const spamOf = (id: number) =>
    spam?.mailboxes.find((x) => x.mailbox_id === id)
  const [panel, setPanel] = useState<Panel | null>(null)
  const [credentials, setCredentials] = useState<MailboxCredentials | null>(
    null
  )
  const open = panel ? mailboxes.find((m) => m.id === panel.id) : undefined
  const close = () => setPanel(null)

  const columns: DataViewColumn<Mailbox>[] = [
    {
      id: "address",
      header: t.columns.address,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (m) => <PrimaryCell icon={MailIcon} title={m.address} />,
      sortValue: (m) => m.address,
    },
    // Admins and staff, and only while some mailbox uses the Plesk layout.
    ...(isOperator && mailboxes.some((m) => m.client_layout === "plesk")
      ? [
          {
            id: "layout",
            header: l.label,
            width: "max-content",
            hideBelow: "md",
            cell: (m: Mailbox) =>
              m.client_layout === "plesk" ? (
                <Badge size="sm" variant="purple">
                  {l.badge}
                </Badge>
              ) : (
                <MutedCell>—</MutedCell>
              ),
            sortValue: (m: Mailbox) => m.client_layout,
          } satisfies DataViewColumn<Mailbox>,
        ]
      : []),
    {
      id: "usage",
      header: t.columns.usage,
      width: "minmax(10rem,1fr)",
      hideBelow: "sm",
      cell: (m) => <QuotaUsage mailbox={m} />,
      sortValue: (m) => m.used_bytes,
    },
    {
      id: "autoreply",
      header: t.columns.autoreply,
      width: "max-content",
      hideBelow: "md",
      cell: (m) =>
        m.autoreply.enabled ? (
          <ToneBadge tone="success" size="sm">
            {t.autoreplyOn}
          </ToneBadge>
        ) : (
          <MutedCell>—</MutedCell>
        ),
      sortValue: (m) => m.autoreply.enabled,
    },
    ...(spam
      ? [
          {
            id: "spam",
            header: s.columns.mailbox,
            width: "max-content",
            hideBelow: "lg",
            cell: (m: Mailbox) => {
              const own = spamOf(m.id)
              if (!own) return <MutedCell>—</MutedCell>
              return hasOwnSettings(own.override) ? (
                <span className="flex items-center gap-2 text-sm whitespace-nowrap">
                  {summary(own.effective)}
                  <ToneBadge tone="info" size="sm">
                    {s.own}
                  </ToneBadge>
                </span>
              ) : (
                <MutedCell>{summary(own.effective)}</MutedCell>
              )
            },
            sortValue: (m: Mailbox) => {
              const own = spamOf(m.id)
              return own ? hasOwnSettings(own.override) : null
            },
          } satisfies DataViewColumn<Mailbox>,
        ]
      : []),
    {
      id: "created",
      header: t.columns.created,
      width: "max-content",
      align: "right",
      hideBelow: "lg",
      defaultHidden: true,
      cell: (m) => <DateCell value={m.created_at} />,
      sortValue: (m) => m.created_at,
    },
  ]

  const filters: DataViewFilter<Mailbox>[] = [
    {
      id: "usage",
      label: t.filter.usage,
      pinned: true,
      options: [
        { value: "ok", label: t.filter.usageOk },
        { value: "high", label: t.filter.usageHigh },
        { value: "full", label: t.filter.usageFull },
      ],
      value: (m) => {
        const p = usagePercent(m)
        return p >= 90 ? ["full", "high"] : p >= 75 ? "high" : "ok"
      },
    },
    {
      id: "autoreply",
      label: t.filter.autoreply,
      pinned: true,
      options: [
        { value: "on", label: t.autoreplyOn },
        { value: "off", label: t.autoreplyOff },
      ],
      value: (m) => (m.autoreply.enabled ? "on" : "off"),
    },
    {
      id: "quota",
      label: t.filter.quota,
      options: [
        { value: "unlimited", label: t.filter.quotaUnlimited },
        { value: "limited", label: t.filter.quotaLimited },
      ],
      value: (m) => (m.quota_mb > 0 ? "limited" : "unlimited"),
    },
    {
      id: "domain",
      label: t.filter.domain,
      options: (rows) => optionsFrom(rows, (m) => m.domain),
      value: (m) => m.domain,
    },
  ]

  return (
    <>
      <DataView
        id="mailboxes"
        urlPrefix="mb"
        rows={mailboxes}
        columns={columns}
        filters={filters}
        getRowId={(m) => m.id}
        rowLabel={(m) => m.address}
        search={(m) => m.address}
        searchPlaceholder={t.search}
        defaultSort={{ id: "address", desc: false }}
        pageSize={0}
        empty={{
          icon: <MailIcon />,
          title: t.emptyHero.title,
          description: t.emptyHero.description,
          action: emptyAction,
        }}
        rowActions={(m) => {
          const webmail = webmailOf(
            domains.find((d) => d.domain_id === m.domain_id)
          )
          const at = (kind: Panel["kind"]) => () => setPanel({ kind, id: m.id })
          return (
            <>
              <RowQuickAction
                label={t.quota}
                icon={GaugeIcon}
                onClick={at("quota")}
              />
              <RowActionsMenu
                label={t.menu(m.address)}
                actions={[
                  { label: t.quota, icon: GaugeIcon, onSelect: at("quota") },
                  {
                    label: t.autoreply,
                    icon: ReplyIcon,
                    onSelect: at("autoreply"),
                  },
                  {
                    label: t.forward,
                    icon: ForwardIcon,
                    onSelect: at("forward"),
                  },
                  {
                    label: t.password,
                    icon: KeyRoundIcon,
                    onSelect: at("password"),
                  },
                  ...(isAdmin
                    ? [
                        {
                          label: l.action,
                          icon: FolderTreeIcon,
                          onSelect: at("layout"),
                        },
                      ]
                    : []),
                  ...(spamOf(m.id)
                    ? [
                        {
                          label: s.edit,
                          icon: ShieldIcon,
                          onSelect: at("spam"),
                        },
                      ]
                    : []),
                  ...(webmail
                    ? [
                        {
                          label: t.webmail,
                          icon: ExternalLinkIcon,
                          onSelect: () => sso.open(m, webmail),
                        },
                      ]
                    : []),
                  {
                    label: t.remove,
                    icon: Trash2Icon,
                    destructive: true,
                    onSelect: at("remove"),
                  },
                ]}
              />
            </>
          )
        }}
      />
      {open ? (
        <>
          <QuotaDialog
            key={`quota-${open.id}-${open.updated_at}`}
            mailbox={open}
            open={panel?.kind === "quota"}
            onOpenChange={(next) => (next ? null : close())}
          />
          <AutoReplyDialog
            key={`autoreply-${open.id}-${open.updated_at}`}
            mailbox={open}
            open={panel?.kind === "autoreply"}
            onOpenChange={(next) => (next ? null : close())}
          />
          <ForwardDialog
            key={`forward-${open.id}-${open.updated_at}`}
            mailbox={open}
            open={panel?.kind === "forward"}
            onOpenChange={(next) => (next ? null : close())}
          />
          {isAdmin ? (
            <LayoutDialog
              key={`layout-${open.id}-${open.updated_at}`}
              mailbox={open}
              open={panel?.kind === "layout"}
              onOpenChange={(next) => (next ? null : close())}
            />
          ) : null}
          <PasswordDialog
            mailbox={open}
            open={panel?.kind === "password"}
            onOpenChange={(next) => (next ? null : close())}
            onChanged={setCredentials}
          />
          <MailboxSpamDialog
            spam={spam}
            mailboxId={open.id}
            open={panel?.kind === "spam"}
            onClose={close}
          />
          <RemoveMailboxDialog
            mailbox={open}
            open={panel?.kind === "remove"}
            onClose={close}
          />
        </>
      ) : null}
      <CredentialsDialog
        credentials={credentials}
        onClose={() => setCredentials(null)}
      />
    </>
  )
}

function RemoveMailboxDialog({
  mailbox,
  open,
  onClose,
}: {
  mailbox: Mailbox
  open: boolean
  onClose: () => void
}) {
  const t = useMessages(mailMessages).removeMailbox
  const { removeMailbox } = useMailMutations()
  const errorMessage = useErrorMessage()

  return (
    <ConfirmDeleteDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) {
          onClose()
          removeMailbox.reset()
        }
      }}
      title={t.title}
      description={t.description(mailbox.address)}
      consequences={t.consequences}
      confirmValue={mailbox.address}
      confirmLabel={t.confirm(mailbox.address)}
      submitLabel={t.submit}
      isPending={removeMailbox.isPending}
      error={removeMailbox.isError ? errorMessage(removeMailbox.error) : null}
      onConfirm={() =>
        removeMailbox.mutate(
          { id: mailbox.id, address: mailbox.address },
          { onSuccess: onClose }
        )
      }
    />
  )
}

function MailboxSpamDialog({
  spam,
  mailboxId,
  open,
  onClose,
}: {
  spam: SubscriptionSpam | undefined
  mailboxId: number
  open: boolean
  onClose: () => void
}) {
  const own = spam?.mailboxes.find((x) => x.mailbox_id === mailboxId)
  if (!spam || !own || !open) return null
  const domain = spam.domains.find((d) => d.domain_id === own.domain_id)
  return (
    <SpamDialog
      key={own.mailbox_id}
      target={{ kind: "mailbox", id: own.mailbox_id, name: own.address }}
      override={own.override}
      parent={mailboxParent(spam.server, domain?.override)}
      serverEnabled={spam.server.enabled}
      parentLists={
        domain
          ? {
              allow: domain.override.allow.length,
              deny: domain.override.deny.length,
            }
          : undefined
      }
      open
      onOpenChange={(next) => (next ? null : onClose())}
    />
  )
}
