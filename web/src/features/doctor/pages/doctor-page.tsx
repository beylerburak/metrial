import { RefreshCwIcon } from "lucide-react"

import { Page } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"

import { DoctorReport } from "../components/doctor-report"
import { useDoctor } from "../hooks/use-doctor"
import { doctorMessages } from "../messages"

export function DoctorPage() {
  const t = useMessages(doctorMessages)
  const query = useDoctor()

  return (
    <Page
      title={t.title}
      description={t.description}
      actions={
        <Button
          variant="outline"
          disabled={query.isFetching}
          onClick={() => void query.refetch()}
        >
          {query.isFetching ? <Spinner /> : <RefreshCwIcon />}
          {t.rerun}
        </Button>
      }
    >
      <QueryBoundary query={query} skeleton="lines">
        {(report) => <DoctorReport report={report} />}
      </QueryBoundary>
    </Page>
  )
}
