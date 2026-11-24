import { InfoIcon, ShieldIcon, SlidersHorizontalIcon } from "lucide-react"
import { useState } from "react"
import { Link } from "react-router"

import { Callout } from "@/components/shared/callout"
import {
  DataView,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { SectionCard } from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { useIsAdmin, useIsOperator } from "@/features/auth"
import { useLocalizedPath, useMessages } from "@/i18n"

import { spamMessages } from "../../spam-messages"
import type { DomainSpam, SpamCounts, SubscriptionSpam } from "../../spam-types"
import { hasOwnSettings, useSpamNumber, useSpamSummary } from "./format"
import { SpamDialog } from "./spam-dialog"

/** Mail tab › Spam filter: each mail domain's effective setting, lists and 24 h counters. */
export function SpamSection({ spam }: { spam: SubscriptionSpam }) {
  const t = useMessages(spamMessages)
  const isOperator = useIsOperator()
  const isAdmin = useIsAdmin()
  const localize = useLocalizedPath()
  const summary = useSpamSummary()
  const num = useSpamNumber()
  const [editing, setEditing] = useState<number | null>(null)
  const open = spam.domains.find((d) => d.domain_id === editing)

  const count = (pick: (c: SpamCounts) => number) => (d: DomainSpam) =>
    d.day ? (
      <span className="text-sm whitespace-nowrap text-foreground tabular-nums">
        {num(pick(d.day))}
      </span>
    ) : (
      <MutedCell>—</MutedCell>
    )

  const columns: DataViewColumn<DomainSpam>[] = [
    {
      id: "domain",
      header: t.columns.domain,
      width: "minmax(14rem,2fr)",
      hideable: false,
      cell: (d) => (
        <PrimaryCell
          icon={ShieldIcon}
          title={d.domain}
          subtitle={summary(d.effective)}
        />
      ),
      sortValue: (d) => d.domain,
    },
    {
      id: "settings",
      header: t.columns.settings,
      width: "max-content",
      hideBelow: "sm",
      cell: (d) =>
        hasOwnSettings(d.override) ? (
          <Badge size="sm" variant="info">
            {t.own}
          </Badge>
        ) : (
          <Badge size="sm" variant="secondary">
            {t.inheritedServer}
          </Badge>
        ),
      sortValue: (d) => hasOwnSettings(d.override),
    },
    {
      id: "lists",
      header: t.columns.lists,
      width: "max-content",
      hideBelow: "md",
      cell: (d) => (
        <MutedCell>
          {t.lists(d.override.allow.length, d.override.deny.length)}
        </MutedCell>
      ),
      sortValue: (d) => d.override.allow.length + d.override.deny.length,
    },
    ...(spam.installed
      ? ([
          {
            id: "scanned",
            header: t.columns.scanned,
            width: "max-content",
            align: "right",
            hideBelow: "md",
            cell: count((c) => c.scanned),
            sortValue: (d) => d.day?.scanned ?? 0,
          },
          {
            id: "junked",
            header: t.columns.junked,
            width: "max-content",
            align: "right",
            hideBelow: "lg",
            cell: count((c) => c.junk),
            sortValue: (d) => d.day?.junk ?? 0,
          },
          {
            id: "rejected",
            header: t.columns.rejected,
            width: "max-content",
            align: "right",
            hideBelow: "lg",
            cell: count((c) => c.reject),
            sortValue: (d) => d.day?.reject ?? 0,
          },
        ] satisfies DataViewColumn<DomainSpam>[])
      : []),
  ]

  return (
    <SectionCard
      as="div"
      variant="bare"
      title={t.title}
      description={t.description}
    >
      {!spam.installed ? (
        <Callout
          icon={InfoIcon}
          lead={t.notInstalled}
          className="mb-2"
          action={
            isAdmin ? (
              <Button variant="outline" size="sm" asChild>
                <Link to={localize("/settings/mail")}>{t.openMailServer}</Link>
              </Button>
            ) : null
          }
        >
          {isOperator ? t.notInstalledAdmin : null}
        </Callout>
      ) : null}
      <DataView
        id="mail-spam"
        urlPrefix="spam"
        rows={spam.domains}
        columns={columns}
        getRowId={(d) => d.domain_id}
        rowLabel={(d) => d.domain}
        onRowClick={(d) => setEditing(d.domain_id)}
        toolbar={false}
        pageSize={0}
        defaultSort={{ id: "domain", desc: false }}
        empty={{ icon: <ShieldIcon />, title: t.title, description: t.empty }}
        rowActions={(d) => (
          <>
            <RowQuickAction
              label={t.edit}
              icon={SlidersHorizontalIcon}
              onClick={() => setEditing(d.domain_id)}
            />
            <RowActionsMenu
              label={t.menu(d.domain)}
              actions={[
                {
                  label: t.edit,
                  icon: SlidersHorizontalIcon,
                  onSelect: () => setEditing(d.domain_id),
                },
              ]}
            />
          </>
        )}
      />
      {open ? (
        <SpamDialog
          key={open.domain_id}
          target={{ kind: "domain", id: open.domain_id, name: open.domain }}
          override={open.override}
          parent={spam.server}
          serverEnabled={spam.server.enabled}
          open
          onOpenChange={(next) => (next ? null : setEditing(null))}
        />
      ) : null}
    </SectionCard>
  )
}
