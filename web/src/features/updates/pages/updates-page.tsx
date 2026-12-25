import { Page } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { useMessages } from "@/i18n"

import { ReleaseList } from "../components/release-list"
import { UpdateStatus } from "../components/update-status"
import { useUpdates } from "../hooks/use-updates"
import { updatesMessages } from "../messages"
import type { UpdatesView } from "../types"

export function UpdatesPage() {
  const t = useMessages(updatesMessages)
  const query = useUpdates()

  const content = (view: UpdatesView) => (
    <>
      <UpdateStatus view={view} />
      <ReleaseList releases={view.releases} />
    </>
  )

  return (
    <Page title={t.title} description={t.description}>
      {/* The last answer stays up while the panel restarts, whatever later reads do. */}
      {query.data ? (
        content(query.data)
      ) : (
        <QueryBoundary query={query} skeleton="lines">
          {content}
        </QueryBoundary>
      )}
    </Page>
  )
}
