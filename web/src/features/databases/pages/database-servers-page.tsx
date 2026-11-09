import { Page } from "@/components/shared/page"
import { useMessages } from "@/i18n"

import { AdminerStatusSection } from "../components/adminer-status-section"
import { ServersList } from "../components/servers-list"
import { useDatabaseServers } from "../hooks/use-database-servers"
import { databasesMessages } from "../messages"

/** Tools & Settings → Database servers: where customer databases are created (admin only). */
export function DatabaseServersPage() {
  const t = useMessages(databasesMessages).servers
  const query = useDatabaseServers()

  return (
    <Page title={t.title} description={t.description}>
      <ServersList query={query} />
      <AdminerStatusSection />
    </Page>
  )
}
