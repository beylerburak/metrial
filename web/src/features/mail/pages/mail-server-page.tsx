import {
  ArrowLeftRightIcon,
  MailWarningIcon,
  SendIcon,
  ServerIcon,
} from "lucide-react"
import { Link, useSearchParams } from "react-router"

import { Callout } from "@/components/shared/callout"
import { Page } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionCard } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { ServicesTable, useServices } from "@/features/services"
import { MailHostnameCard } from "@/features/settings"
import { useLocalizedPath, useMessages } from "@/i18n"

import { ServerMailCard } from "../components/server-mail-card"
import { WebmailStatusCard } from "../components/webmail-status-card"
import { HostsSection } from "../components/migration/hosts-section"
import { RemoteSection } from "../components/migration/remote-section"
import { SourcesSection } from "../components/migration/sources-section"
import { LegacyAuthCard } from "../components/relays/legacy-auth-card"
import { RelaysSection } from "../components/relays/relays-section"
import { SpamServerSection } from "../components/spam/spam-server-section"
import { mailMessages } from "../messages"
import { migrationMessages } from "../migration-messages"
import { relayMessages } from "../relay-messages"

/** The services that deliver mail for the whole server. */
const icon = { className: "size-[18px]", strokeWidth: 1.5 }

const MAIL_SERVICES = ["postfix", "dovecot"]

type Tab = "server" | "outbound" | "migration"

function tabOf(value: string | null): Tab {
  return value === "migration" || value === "outbound" ? value : "server"
}

/**
 * Mail server: server-level status only. Domains, mailboxes and aliases are managed in the Mail
 * tab of each subscription.
 */
export function MailServerPage() {
  const t = useMessages(mailMessages).server
  const localize = useLocalizedPath()
  const m = useMessages(migrationMessages)
  const r = useMessages(relayMessages)
  const query = useServices()
  const [params, setParams] = useSearchParams()
  const tab = tabOf(params.get("tab"))
  const migration = tab === "migration"

  return (
    <Page
      title={t.title}
      description={
        migration
          ? m.description
          : tab === "outbound"
            ? r.description
            : t.description
      }
      tabs={
        <Tabs
          value={tab}
          onValueChange={(next) =>
            setParams(next === "server" ? {} : { tab: next }, {
              replace: true,
            })
          }
        >
          <TabsList variant="underlined">
            <TabsTrigger value="server">
              <ServerIcon {...icon} />
              {m.tabs.server}
            </TabsTrigger>
            <TabsTrigger value="outbound">
              <SendIcon {...icon} />
              {r.tab}
            </TabsTrigger>
            <TabsTrigger value="migration">
              <ArrowLeftRightIcon {...icon} />
              {m.tabs.migration}
            </TabsTrigger>
          </TabsList>
        </Tabs>
      }
    >
      {tab === "outbound" ? (
        <>
          <RelaysSection />
          <LegacyAuthCard />
        </>
      ) : migration ? (
        <>
          <SourcesSection />
          <RemoteSection />
          <HostsSection />
        </>
      ) : (
        <QueryBoundary query={query} skeleton="section">
          {({ system, services }) => {
            const mail = services.filter((s) => MAIL_SERVICES.includes(s.name))
            const ready =
              mail.length > 0 && mail.every((s) => s.state !== "not_installed")
            return (
              <>
                {!system || !ready ? (
                  <Callout
                    icon={MailWarningIcon}
                    lead={system ? t.missingLead : t.devLead}
                    action={
                      <Button asChild variant="outline" size="sm">
                        <Link to={localize("/settings/services")}>
                          {t.openServices}
                        </Link>
                      </Button>
                    }
                  >
                    {system ? t.missing : t.dev}
                  </Callout>
                ) : null}
                {mail.length > 0 ? (
                  <SectionCard title={t.services} as="div" bare>
                    <ServicesTable services={mail} system={system} />
                  </SectionCard>
                ) : null}
                <MailHostnameCard />
                <ServerMailCard />
                <WebmailStatusCard />
                <SpamServerSection />
              </>
            )
          }}
        </QueryBoundary>
      )}
    </Page>
  )
}
