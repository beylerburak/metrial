import { useQuery } from "@tanstack/react-query"
import { Page } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { useMessages } from "@/i18n"
import { getBans } from "../api"
import { securityMessages } from "../messages"
import { BansForm, ActiveBans } from "../components/bans-form"

export function BansPage() {
  const t = useMessages(securityMessages)
  const bans = useQuery({
    queryKey: ["security", "bans"],
    queryFn: getBans,
    refetchInterval: 5000,
  })
  return (
    <Page title={t.banTitle} description={t.banPageDescription}>
      <QueryBoundary query={bans} skeleton="section">
        {(view) => (
          <>
            <BansForm view={view} />
            <ActiveBans view={view} />
          </>
        )}
      </QueryBoundary>
    </Page>
  )
}
