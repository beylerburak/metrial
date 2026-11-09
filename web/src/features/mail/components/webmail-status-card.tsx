import { InfoIcon } from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionCard } from "@/components/shared/section-card"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { useWebmailStatus } from "../hooks/use-mail"
import { mailMessages } from "../messages"
import type { WebmailStatus } from "../types"

/** Server-level Roundcube status (admin only: it reads `/api/mail/webmail`). */
export function WebmailStatusCard() {
  const query = useWebmailStatus()
  return (
    <QueryBoundary query={query} skeleton="section">
      {(status) => <Status status={status} />}
    </QueryBoundary>
  )
}

function Status({ status: s }: { status: WebmailStatus }) {
  const t = useMessages(mailMessages).server.webmail
  const [label, variant, hint] = !s.installed
    ? ([t.notInstalled, "default", t.unavailable] as const)
    : !s.enabled
      ? ([t.disabled, "info", t.disabledHint] as const)
      : s.running
        ? ([t.running, "success", null] as const)
        : ([t.stopped, "destructive", t.notRunning] as const)

  return (
    <SectionCard
      as="div"
      variant="bare"
      title={t.title}
      description={t.description}
    >
      {hint ? <Callout icon={InfoIcon} lead={hint} /> : null}
      {/* Not installed: the callout says it all, no rows of empty values. */}
      {s.installed ? (
        <SettingsRows>
          <SettingsRow
            title={t.status}
            action={
              <Badge size="sm" variant={variant}>
                {label}
              </Badge>
            }
          />
          {s.version ? (
            <SettingsRow
              title={t.version}
              description={
                <>
                  {s.version}
                  {s.package ? (
                    <span className="ml-2 text-xs text-gray-alpha-700 tabular-nums">
                      {s.package}
                    </span>
                  ) : null}
                </>
              }
            />
          ) : null}
          <SettingsRow
            title={t.domains}
            description={<span className="tabular-nums">{s.domains}</span>}
          />
        </SettingsRows>
      ) : null}
    </SectionCard>
  )
}
