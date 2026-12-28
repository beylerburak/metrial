import { GlobeIcon } from "lucide-react"
import { useState } from "react"

import {
  DataView,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { SectionCard } from "@/components/shared/section-card"
import { useMessages } from "@/i18n"
import { siteName } from "@/lib/project-name"

import { useApps } from "../hooks/use-apps"
import { appsMessages } from "../messages"
import type { App } from "../types"
import {
  RuntimeCell,
  RuntimePeeks,
  useRuntimeActions,
  type RuntimePanel,
} from "./domain-runtime"

/** Services tab of a project: what each of its sites runs, with its controls and logs. */
export function SitesSection({
  subscriptionId,
  home,
  suspended,
}: {
  subscriptionId: number
  home: string
  suspended: boolean
}) {
  const t = useMessages(appsMessages)
  const query = useApps(subscriptionId)
  const actions = useRuntimeActions(subscriptionId, suspended)
  const [panel, setPanel] = useState<{ id: number; kind: RuntimePanel }>()
  // Remounts the runtime form each time it opens, so it starts from the saved values.
  const [generation, setGeneration] = useState(0)
  const open = (app: App, kind: RuntimePanel) => {
    setGeneration((g) => g + 1)
    setPanel({ id: app.domain_id, kind })
  }
  const current = query.data?.find((a) => a.domain_id === panel?.id)

  const columns: DataViewColumn<App>[] = [
    {
      id: "site",
      header: t.sites.site,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (a) => <PrimaryCell icon={GlobeIcon} title={siteName(a.domain)} />,
      sortValue: (a) => siteName(a.domain),
    },
    {
      id: "runtime",
      header: t.sites.runs,
      width: "minmax(9rem,1fr)",
      cell: (a) => <RuntimeCell app={a} />,
      sortValue: (a) => a.runtime,
    },
  ]

  return (
    <>
      <SectionCard
        title={t.sites.title}
        description={t.sites.description}
        as="div"
        bare
      >
        <DataView
          id="project-sites"
          urlPrefix="ps"
          query={query}
          columns={columns}
          getRowId={(a) => a.domain_id}
          rowLabel={(a) => siteName(a.domain)}
          onRowClick={(a) => open(a, "runtime")}
          search={(a) => siteName(a.domain)}
          pageSize={0}
          empty={{ icon: <GlobeIcon />, title: t.empty }}
          rowActions={(a) => (
            <RowActionsMenu
              label={`${t.actions.more}: ${siteName(a.domain)}`}
              actions={actions(a, (kind) => open(a, kind))}
            />
          )}
        />
      </SectionCard>
      {current ? (
        <RuntimePeeks
          app={current}
          home={home}
          generation={generation}
          panel={panel?.kind ?? null}
          onClose={() => setPanel(undefined)}
        />
      ) : null}
    </>
  )
}
