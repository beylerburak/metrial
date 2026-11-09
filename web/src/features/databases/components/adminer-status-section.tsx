import { DatabaseZapIcon } from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { SectionCard } from "@/components/shared/section-card"
import { SettingsRow } from "@/components/shared/settings-rows"
import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"

import { useAdminerStatus } from "../hooks/use-adminer"
import { databasesMessages } from "../messages"
import type { AdminerStatus } from "../types"

type State = "ready" | "notInstalled" | "notRunning" | "notSetUp"

const VARIANTS: Record<State, "success" | "destructive" | "default"> = {
  ready: "success",
  notInstalled: "default",
  notRunning: "destructive",
  notSetUp: "default",
}

function phpmyadminState(status: AdminerStatus): State {
  if (!status.configured || !status.phpmyadmin_configured) return "notSetUp"
  if (!status.phpmyadmin_installed) return "notInstalled"
  return status.running ? "ready" : "notRunning"
}

function pgwebState(status: AdminerStatus): State {
  if (!status.pgweb_configured) return "notSetUp"
  return status.pgweb_installed ? "ready" : "notInstalled"
}

/** The database web UIs' state next to the database servers they open (admin only; the page is admin only). */
export function AdminerStatusSection() {
  const t = useMessages(databasesMessages).adminer
  const query = useAdminerStatus()
  const status = query.data
  if (!status) return null
  const phpmyadmin = phpmyadminState(status)
  const pgweb = pgwebState(status)
  const noneSetUp = !status.phpmyadmin_configured && !status.pgweb_configured

  return (
    <SectionCard
      as="div"
      variant="flat"
      title={t.title}
      description={t.description}
    >
      {noneSetUp ? (
        <Callout icon={DatabaseZapIcon} lead={t.notSetUp.lead} className="mb-1">
          {t.notSetUp.description}
        </Callout>
      ) : null}
      <SettingsRow
        title={t.labels.phpmyadmin}
        description={
          status.phpmyadmin_installed ? status.phpmyadmin_version : null
        }
        action={
          <Badge size="sm" variant={VARIANTS[phpmyadmin]}>
            {t.status[phpmyadmin]}
          </Badge>
        }
      />
      <SettingsRow
        title={t.labels.pgweb}
        description={
          status.pgweb_installed && status.pgweb_version
            ? `${status.pgweb_version} · ${t.pgwebNote}`
            : t.pgwebNote
        }
        action={
          <Badge size="sm" variant={VARIANTS[pgweb]}>
            {t.status[pgweb]}
          </Badge>
        }
      />
      {!noneSetUp ? (
        <SettingsRow
          title={t.labels.session}
          description={t.session(status.session_seconds)}
        />
      ) : null}
    </SectionCard>
  )
}
