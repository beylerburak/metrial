import { InfoIcon, RefreshCwIcon } from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { Page } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"

import { ServicesTable } from "../components/services-table"
import { useServices } from "../hooks/use-services"
import { servicesMessages } from "../messages"

export function ServicesPage() {
  const t = useMessages(servicesMessages)
  const query = useServices()

  return (
    <Page
      title={t.title}
      description={t.pageDescription}
      actions={
        <Button
          variant="outline"
          disabled={query.isFetching}
          onClick={() => void query.refetch()}
        >
          {query.isFetching ? <Spinner /> : <RefreshCwIcon />}
          {t.refresh}
        </Button>
      }
    >
      <QueryBoundary query={query}>
        {({ system, services }) => (
          <>
            {!system ? (
              <Callout icon={InfoIcon} lead={t.devModeLead}>
                {t.devMode}
              </Callout>
            ) : null}
            <ServicesTable services={services} system={system} />
          </>
        )}
      </QueryBoundary>
    </Page>
  )
}
