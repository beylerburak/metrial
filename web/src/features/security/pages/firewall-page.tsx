import { useQuery } from "@tanstack/react-query"
import { Badge } from "@/components/ui/badge"
import { Page } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { useMessages } from "@/i18n"
import { getFirewall } from "../api"
import { securityMessages } from "../messages"
import { FirewallForm } from "../components/firewall-form"

export function FirewallPage() {
  const t = useMessages(securityMessages)
  const firewall = useQuery({
    queryKey: ["security", "firewall"],
    queryFn: getFirewall,
    refetchInterval: 2000,
  })
  return (
    <Page
      title={t.firewall}
      description={t.firewallDescription}
      badges={
        firewall.data ? (
          <Badge
            size="sm"
            variant={firewall.data.active ? "success" : "default"}
          >
            {firewall.data.active ? t.active : t.inactive}
          </Badge>
        ) : undefined
      }
    >
      <QueryBoundary query={firewall} skeleton="section">
        {(view) => (
          <FirewallForm key={JSON.stringify(view.settings)} view={view} />
        )}
      </QueryBoundary>
    </Page>
  )
}
