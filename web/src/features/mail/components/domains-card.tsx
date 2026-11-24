import {
  CircleAlertIcon,
  CircleCheckIcon,
  GlobeIcon,
  ArrowRightToLineIcon,
  InboxIcon,
  KeyRoundIcon,
  LoaderCircleIcon,
  NetworkIcon,
  ShieldAlertIcon,
  Trash2Icon,
  Undo2Icon,
} from "lucide-react"
import { useState, type ReactNode } from "react"

import { ConfirmDeleteDialog } from "@/components/shared/confirm-delete-dialog"
import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import {
  RowActionsMenu,
  type RowAction,
} from "@/components/shared/row-actions-menu"
import { Badge } from "@/components/ui/badge"
import { Field, FieldLabel } from "@/components/ui/field"
import { Switch } from "@/components/ui/switch"
import { Textarea } from "@/components/ui/textarea"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { useIsOperator } from "@/features/auth"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useMailDns, useMailMutations } from "../hooks/use-mail"
import { splitTargets } from "../lib/use-format-bytes"
import { mailMessages } from "../messages"
import { migrationMessages } from "../migration-messages"
import type { MailDomain } from "../types"
import { MailDnsPeek } from "./dns-peek"
import { FormDialog } from "./form-dialog"
import { CutoverDialog, RollbackDialog } from "./migration/cutover-dialogs"
import { StateBadge } from "./migration/state-badge"
import { webmailOf } from "./webmail-link"

type PanelKind =
  "dns" | "catchAll" | "dkim" | "disable" | "remove" | "cutover" | "rollback"
type Panel = { kind: PanelKind; id: number }

/**
 * Mail status strip of the subscription's domains, one slim row each: domain, mailbox count,
 * DNS and webmail-certificate badges (tooltips carry the full text; the DNS badge opens the
 * records peek), the "…" menu and the mail switch.
 */
export function DomainsCard({ domains }: { domains: MailDomain[] }) {
  const t = useMessages(mailMessages).domains
  const { toggle } = useMailMutations()
  // DKIM keys, switching mail off and removing it change the server-wide mail setup.
  const isOperator = useIsOperator()
  const [panel, setPanel] = useState<Panel | null>(null)
  const open = panel ? domains.find((d) => d.domain_id === panel.id) : undefined
  const close = () => setPanel(null)

  const m = useMessages(migrationMessages)

  function actions(d: MailDomain): RowAction[] {
    const at = (kind: PanelKind) => () => setPanel({ kind, id: d.domain_id })
    if (!d.mail) return []
    const list: RowAction[] = []
    if (d.mail.enabled) {
      list.push({ label: t.dns, icon: NetworkIcon, onSelect: at("dns") })
    }
    list.push({ label: t.catchAll, icon: InboxIcon, onSelect: at("catchAll") })
    if (isOperator && d.migration?.state === "remote") {
      const ready = d.mail.enabled && d.mail.mailboxes > 0
      list.push({
        label: m.remote.cutover,
        icon: ArrowRightToLineIcon,
        disabled: !ready,
        onSelect: at("cutover"),
      })
    }
    if (isOperator && d.migration?.state === "local") {
      list.push({
        label: m.remote.rollback,
        icon: Undo2Icon,
        onSelect: at("rollback"),
      })
    }
    if (isOperator) {
      list.push(
        { label: t.dkim, icon: KeyRoundIcon, onSelect: at("dkim") },
        {
          label: t.remove,
          icon: Trash2Icon,
          destructive: true,
          onSelect: at("remove"),
        }
      )
    }
    return list
  }

  return (
    <>
      <ul
        aria-label={t.title}
        className="m-0 list-none divide-y divide-gray-alpha-150 rounded-xl border border-gray-alpha-150 p-0"
      >
        {domains.map((d) => {
          const on = d.mail?.enabled ?? false
          return (
            <DomainRow
              key={d.domain_id}
              domain={d}
              menu={actions(d)}
              onDns={() => setPanel({ kind: "dns", id: d.domain_id })}
              toggle={
                <Switch
                  checked={on}
                  aria-label={t.switchLabel(d.name)}
                  title={on && !isOperator ? t.adminOnly : undefined}
                  disabled={
                    !d.supported || toggle.isPending || (on && !isOperator)
                  }
                  onCheckedChange={(next) =>
                    next
                      ? toggle.mutate({ domainId: d.domain_id, enabled: true })
                      : setPanel({ kind: "disable", id: d.domain_id })
                  }
                />
              }
            />
          )
        })}
      </ul>
      {open?.mail ? (
        <>
          <MailDnsPeek
            domain={open}
            open={panel?.kind === "dns"}
            onOpenChange={(next) => (next ? null : close())}
          />
          {panel?.kind === "catchAll" ? (
            <CatchAllDialog domain={open} onClose={close} />
          ) : null}
          <DkimDialog
            domain={open}
            open={panel?.kind === "dkim"}
            onClose={close}
          />
          <DisableDialog
            domain={open}
            open={panel?.kind === "disable"}
            onClose={close}
          />
          <RemoveMailDialog
            domain={open}
            open={panel?.kind === "remove"}
            onClose={close}
          />
        </>
      ) : null}
      <CutoverDialog
        target={
          panel?.kind === "cutover" && open?.migration
            ? { id: open.migration.id, name: open.name }
            : null
        }
        onClose={close}
      />
      <RollbackDialog
        target={
          panel?.kind === "rollback" && open?.migration
            ? { id: open.migration.id, name: open.name }
            : null
        }
        onClose={close}
      />
    </>
  )
}

function DomainRow({
  domain: d,
  menu,
  onDns,
  toggle,
}: {
  domain: MailDomain
  menu: RowAction[]
  onDns: () => void
  toggle: ReactNode
}) {
  const t = useMessages(mailMessages).domains
  const on = d.mail?.enabled ?? false
  const webmail = webmailOf(d)
  const [status, long] = !d.supported
    ? [t.unsupportedShort, t.summaryUnsupported]
    : !d.mail
      ? [t.noneShort, t.summaryNone]
      : !on
        ? [t.offShort, t.summaryOff]
        : [null, null]

  return (
    <li className="flex min-h-14 flex-wrap items-center gap-x-3 gap-y-2 px-4 py-2">
      <div className="flex min-w-0 flex-[1_1_14rem] items-center gap-2.5">
        <GlobeIcon
          strokeWidth={1.5}
          className="size-[18px] shrink-0 text-secondary"
        />
        <div className="flex min-w-0 flex-col">
          <span className="truncate text-sm font-medium text-foreground">
            {d.name}
          </span>
          <span
            className="truncate text-[13px] leading-[18px] text-secondary"
            title={long ?? undefined}
          >
            {status ??
              t.summary(d.mail?.mailboxes ?? 0, d.mail?.catch_all ?? [])}
          </span>
        </div>
      </div>
      <div className="ml-auto flex shrink-0 flex-wrap items-center gap-1.5">
        {d.migration ? <MigrationBadge migration={d.migration} /> : null}
        {on ? <DnsStatusBadge domain={d} onOpen={onDns} /> : null}
        {webmail && !webmail.https ? (
          <Tooltip>
            <TooltipTrigger asChild>
              <Badge variant="warning" size="sm" tabIndex={0}>
                <ShieldAlertIcon strokeWidth={1.5} />
                {t.webmail.noHttps}
              </Badge>
            </TooltipTrigger>
            <TooltipContent className="max-w-72">
              {t.webmail.noCertificate(webmail.host)}
            </TooltipContent>
          </Tooltip>
        ) : null}
        <div className="flex items-center gap-1 pl-1.5">
          {menu.length > 0 ? (
            <RowActionsMenu label={t.menu(d.name)} actions={menu} />
          ) : (
            <span className="size-9" aria-hidden />
          )}
          {toggle}
        </div>
      </div>
    </li>
  )
}

const DNS_VARIANTS = {
  ok: "success",
  partial: "warning",
  mismatch: "destructive",
  missing: "destructive",
  checking: "secondary",
  failed: "secondary",
} as const

/** Live DNS state of a mail domain as a small badge; a click opens the records peek. */
function DnsStatusBadge({
  domain,
  onOpen,
}: {
  domain: MailDomain
  onOpen: () => void
}) {
  const t = useMessages(mailMessages).domains
  const dns = useMailDns(domain.domain_id)
  const dnsText = useMessages(mailMessages).dns
  const differing = (dns.data?.records ?? []).filter(
    (r) =>
      !r.optional &&
      (r.status === "mismatch" || r.status === "missing") &&
      r.detail
  )
  const state = dns.data?.status ?? (dns.isError ? "failed" : "checking")
  const Icon =
    state === "ok"
      ? CircleCheckIcon
      : state === "checking"
        ? LoaderCircleIcon
        : CircleAlertIcon

  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Badge asChild variant={DNS_VARIANTS[state]} size="sm" interactive>
          <button type="button" onClick={onOpen}>
            <Icon
              strokeWidth={1.5}
              className={state === "checking" ? "animate-spin" : undefined}
            />
            {t.dnsBadge[state]}
          </button>
        </Badge>
      </TooltipTrigger>
      <TooltipContent className="max-w-80">
        <p>{t.dnsHint[state]}</p>
        {differing.length > 0 ? (
          <div className="mt-1.5 flex flex-col gap-1">
            <span className="font-medium">{dnsText.differs}</span>
            <ul className="flex list-disc flex-col gap-0.5 pl-4">
              {differing.slice(0, 4).map((r) => (
                <li key={`${r.name}-${r.type}-${r.purpose}`}>
                  <span className="font-medium">{r.type}</span>{" "}
                  {r.detail ?? r.name}
                </li>
              ))}
            </ul>
            {differing.length > 4 ? (
              <span>{dnsText.moreDiffers(differing.length - 4)}</span>
            ) : null}
          </div>
        ) : null}
      </TooltipContent>
    </Tooltip>
  )
}

type DialogProps = { domain: MailDomain; open: boolean; onClose: () => void }

function CatchAllDialog({ domain, onClose }: Omit<DialogProps, "open">) {
  const t = useMessages(mailMessages).catchAll
  const { catchAll } = useMailMutations()
  const errorMessage = useErrorMessage()
  const [targets, setTargets] = useState(
    domain.mail?.catch_all.join("\n") ?? ""
  )

  return (
    <FormDialog
      open
      onOpenChange={(next) => (next ? null : onClose())}
      title={t.title}
      description={t.description(domain.name)}
      submitLabel={t.submit}
      isPending={catchAll.isPending}
      error={catchAll.isError ? errorMessage(catchAll.error) : null}
      onSubmit={() =>
        catchAll.mutate(
          { domainId: domain.domain_id, targets: splitTargets(targets) },
          { onSuccess: onClose }
        )
      }
    >
      <Field>
        <FieldLabel htmlFor="catch-all">{t.targets}</FieldLabel>
        <Textarea
          id="catch-all"
          value={targets}
          onChange={(e) => setTargets(e.target.value)}

          rows={3}
          placeholder={`info@${domain.name}`}
          spellCheck={false}
          autoFocus
        />
      </Field>
    </FormDialog>
  )
}

function DkimDialog({ domain, open, onClose }: DialogProps) {
  const t = useMessages(mailMessages).dkim
  const { dkim } = useMailMutations()
  const errorMessage = useErrorMessage()
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={(next) => (next ? null : onClose())}
      title={t.title}
      description={t.description(domain.name)}
      submitLabel={t.submit}
      isPending={dkim.isPending}
      error={dkim.isError ? errorMessage(dkim.error) : null}
      onConfirm={() => dkim.mutate(domain.domain_id, { onSuccess: onClose })}
    />
  )
}

function DisableDialog({ domain, open, onClose }: DialogProps) {
  const t = useMessages(mailMessages).disable
  const { toggle } = useMailMutations()
  const errorMessage = useErrorMessage()
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={(next) => (next ? null : onClose())}
      title={t.title}
      description={t.description(domain.name)}
      submitLabel={t.submit}
      destructive
      isPending={toggle.isPending}
      error={toggle.isError ? errorMessage(toggle.error) : null}
      onConfirm={() =>
        toggle.mutate(
          { domainId: domain.domain_id, enabled: false },
          { onSuccess: onClose }
        )
      }
    />
  )
}

function RemoveMailDialog({ domain, open, onClose }: DialogProps) {
  const t = useMessages(mailMessages).removeMail
  const { removeMail } = useMailMutations()
  const errorMessage = useErrorMessage()
  return (
    <ConfirmDeleteDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) {
          onClose()
          removeMail.reset()
        }
      }}
      title={t.title}
      description={t.description(domain.name)}
      consequences={t.consequences}
      confirmValue={domain.name}
      confirmLabel={t.confirm(domain.name)}
      submitLabel={t.submit}
      isPending={removeMail.isPending}
      error={removeMail.isError ? errorMessage(removeMail.error) : null}
      onConfirm={() =>
        removeMail.mutate(
          { domainId: domain.domain_id, name: domain.name },
          { onSuccess: onClose }
        )
      }
    />
  )
}

/** Where the domain's mail is while it moves from an old server; customers see only this. */
function MigrationBadge({
  migration,
}: {
  migration: NonNullable<MailDomain["migration"]>
}) {
  const t = useMessages(migrationMessages)
  const text =
    migration.state === "syncing" || migration.state === "final"
      ? (migration.progress ?? null)
      : migration.last_sync_error
        ? t.badge.error(migration.last_sync_error)
        : null
  const badge = <StateBadge state={migration.state} />
  if (!text) return badge
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span tabIndex={0}>{badge}</span>
      </TooltipTrigger>
      <TooltipContent className="max-w-72">{text}</TooltipContent>
    </Tooltip>
  )
}
