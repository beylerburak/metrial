import { CircleAlertIcon, InfoIcon, MailIcon, PlusIcon } from "lucide-react"
import { useState } from "react"
import { Link } from "react-router"

import { Callout } from "@/components/shared/callout"
import { EmptyState } from "@/components/shared/empty-state"
import { PageFootnote, inlineLinkClass } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionCard } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { useIsAdmin, useIsOperator } from "@/features/auth"
import { useLocalizedPath, useMessages } from "@/i18n"
import { hasRoom } from "@/lib/limits"

import { useMailMutations, useMailOverview } from "../hooks/use-mail"
import { useSubscriptionSpam } from "../hooks/use-spam"
import type { SubscriptionSpam } from "../spam-types"
import { useFormatBytes } from "../lib/use-format-bytes"
import { mailMessages } from "../messages"
import type { MailboxCredentials, MailOverview } from "../types"
import { AliasesCard } from "./aliases-card"
import { ClientDialog } from "./client-card"
import { DomainsCard } from "./domains-card"
import { CredentialsDialog, CreateMailboxDialog } from "./mailbox-dialogs"
import { MailboxesTable } from "./mailboxes-table"
import { SpamSection } from "./spam/spam-section"
import { WebmailButton } from "./webmail-link"

/** Mail tab of the subscription page. */
export function MailSection({ subscriptionId }: { subscriptionId: number }) {
  const query = useMailOverview(subscriptionId)
  return (
    <QueryBoundary query={query} skeleton="section">
      {(overview) => <Overview overview={overview} />}
    </QueryBoundary>
  )
}

function Overview({ overview: o }: { overview: MailOverview }) {
  const t = useMessages(mailMessages)
  const isOperator = useIsOperator()
  const isAdmin = useIsAdmin()
  const localize = useLocalizedPath()
  const { toggle } = useMailMutations()
  const enabled = o.domains.filter((d) => d.mail?.enabled)
  const firstRun = enabled.length === 0 && o.mailboxes.length === 0
  const candidate = o.domains.find((d) => d.supported)
  const spam = useSubscriptionSpam(o.subscription_id, !firstRun).data

  return (
    <div className="flex flex-col gap-8">
      {!o.server_enabled ? (
        isOperator ? (
          <Callout
            icon={InfoIcon}
            lead={t.serverOffTitle}
            action={
              // The mail server page is for full admins only.
              isAdmin ? (
                <Button variant="outline" size="sm" asChild>
                  <Link to={localize("/settings/mail")}>
                    {t.openMailServer}
                  </Link>
                </Button>
              ) : undefined
            }
          >
            {t.serverOffAdmin}
          </Callout>
        ) : (
          <Callout icon={InfoIcon} lead={t.serverOffCustomer} />
        )
      ) : null}
      {o.suspended ? (
        <Callout icon={CircleAlertIcon} lead={t.suspendedTitle}>
          {t.suspended}
        </Callout>
      ) : null}
      {firstRun ? (
        <>
          <EmptyState
            icon={MailIcon}
            title={t.firstRun.title}
            description={candidate ? t.firstRun.description : t.firstRun.none}
            action={
              candidate ? (
                <Button
                  disabled={toggle.isPending}
                  onClick={() =>
                    toggle.mutate({
                      domainId: candidate.domain_id,
                      enabled: true,
                    })
                  }
                >
                  <PlusIcon strokeWidth={1.5} />
                  {t.firstRun.enable(candidate.name)}
                </Button>
              ) : null
            }
          />
          {o.domains.length > 1 ? <DomainsCard domains={o.domains} /> : null}
        </>
      ) : (
        <>
          <DomainsCard domains={o.domains} />
          <MailboxesCard overview={o} spam={spam} />
          <AliasesCard aliases={o.aliases} domains={enabled} />
          {spam && spam.domains.length > 0 ? <SpamSection spam={spam} /> : null}
        </>
      )}
    </div>
  )
}

function MailboxesCard({
  overview: o,
  spam,
}: {
  overview: MailOverview
  spam?: SubscriptionSpam
}) {
  const t = useMessages(mailMessages).mailboxes
  const [createOpen, setCreateOpen] = useState(false)
  const [clientOpen, setClientOpen] = useState(false)
  const [credentials, setCredentials] = useState<MailboxCredentials | null>(
    null
  )
  const domains = o.domains.filter((d) => d.mail?.enabled)
  const used = o.mailboxes.length
  const full = !hasRoom(o.max_mailboxes, used)
  const formatBytes = useFormatBytes()
  const disk = o.disk_mb > 0 ? `${o.disk_mb} MB` : t.unlimitedDisk
  const diskFull = o.disk_mb > 0 && o.mail_used_bytes >= o.disk_mb * 1024 * 1024
  const blocked = full
    ? t.limitReached
    : domains.length === 0
      ? t.noDomain
      : diskFull
        ? t.diskFull
        : null

  const addButton = (size: "sm" | "default") => {
    const button = (
      <Button
        size={size}
        disabled={!!blocked}
        onClick={() => setCreateOpen(true)}
      >
        <PlusIcon strokeWidth={1.5} />
        {t.add}
      </Button>
    )
    return blocked ? (
      <Tooltip>
        <TooltipTrigger asChild>
          <span tabIndex={0}>{button}</span>
        </TooltipTrigger>
        <TooltipContent>{blocked}</TooltipContent>
      </Tooltip>
    ) : (
      button
    )
  }

  const empty = o.mailboxes.length === 0

  return (
    <SectionCard
      title={t.title}
      as="div"
      variant="bare"
      actions={
        <>
          <WebmailButton domains={o.domains} mailboxes={o.mailboxes} />
          {empty ? null : addButton("sm")}
        </>
      }
    >
      <MailboxesTable
        mailboxes={o.mailboxes}
        domains={o.domains}
        spam={spam}
        emptyAction={addButton("default")}
      />
      {empty ? null : (
        <PageFootnote className="mt-2">
          {t.footnote(
            used,
            o.max_mailboxes,
            t.usage(formatBytes(o.mail_used_bytes), disk)
          )}
          {" · "}
          <button
            type="button"
            className={inlineLinkClass}
            onClick={() => setClientOpen(true)}
          >
            {t.clientSettings}
          </button>
        </PageFootnote>
      )}
      {createOpen ? (
        <CreateMailboxDialog
          domains={domains}
          diskMb={o.disk_mb}
          open={createOpen}
          onOpenChange={setCreateOpen}
          onCreated={(c) => (c.password ? setCredentials(c) : null)}
        />
      ) : null}
      <ClientDialog
        domains={domains}
        open={clientOpen}
        onOpenChange={setClientOpen}
      />
      <CredentialsDialog
        credentials={credentials}
        onClose={() => setCredentials(null)}
      />
    </SectionCard>
  )
}
