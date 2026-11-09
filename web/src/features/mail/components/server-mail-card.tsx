import { RefreshCwIcon } from "lucide-react"

import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionCard } from "@/components/shared/section-card"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { EditableSettingsRow, useSettings } from "@/features/settings"
import { useMessages } from "@/i18n"

import { useServerMail } from "../hooks/use-mail"
import { mailMessages } from "../messages"
import { RecordRow } from "./dns-peek"

const KEY = "mail_admin_email"

/**
 * The server's own mail (admin only, `/api/mail/server`): where root, postmaster, abuse, ... of
 * the host name go, and the SPF and DKIM records the host name needs (PHP mail() of sites
 * without mail here, cron output and bounces leave with it).
 */
export function ServerMailCard() {
  const t = useMessages(mailMessages).server.system
  const query = useServerMail()
  const settings = useSettings()
  const setting = settings.data?.settings.find((s) => s.key === KEY)

  return (
    <QueryBoundary query={query} skeleton="section">
      {(m) => (
        <>
          <SectionCard
            as="div"
            variant="bare"
            title={t.title}
            description={t.description}
          >
            <SettingsRows>
              <SettingsRow
                title={t.hostname}
                description={m.hostname ?? t.noHostname}
              />
              {setting ? (
                <EditableSettingsRow
                  title={t.adminEmail}
                  value={
                    setting.value ??
                    (m.admin_email ? t.firstAdmin(m.admin_email) : t.noAdmin)
                  }
                  settings={[setting]}
                  dialogDescription={t.adminEmailHint}
                />
              ) : null}
              <SettingsRow
                title={t.aliases}
                description={
                  <span className="font-mono text-xs">
                    {m.aliases.join(", ")}
                  </span>
                }
              />
            </SettingsRows>
          </SectionCard>
          {m.records.length > 0 ? (
            <SectionCard
              title={t.records}
              description={t.recordsHint}
              as="ul"
              actions={
                <Button
                  variant="outline"
                  size="sm"
                  disabled={query.isFetching}
                  onClick={() => void query.refetch()}
                >
                  {query.isFetching ? <Spinner /> : <RefreshCwIcon />}
                  {t.recheck}
                </Button>
              }
            >
              {m.records.map((r) => (
                <RecordRow key={`${r.name}-${r.type}`} record={r} />
              ))}
            </SectionCard>
          ) : null}
        </>
      )}
    </QueryBoundary>
  )
}
