import { LayersIcon } from "lucide-react"

import {
  DataView,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { Badge } from "@/components/ui/badge"
import { AppStateBadge, formatMemory } from "@/features/apps"
import { TierBadge } from "@/features/container-tiers"
import { useMessages } from "@/i18n"

import { stacksMessages } from "../messages"
import type { ServiceInfo, ServiceView } from "../types"

type Row = ServiceInfo & Partial<Pick<ServiceView, "status">>

/** Services of a stack, or of a compose file that was checked (`live` adds state and memory). */
export function ServicesTable({
  id,
  services,
  live,
}: {
  id: string
  services: Row[]
  live?: boolean
}) {
  const t = useMessages(stacksMessages)
  const c = t.services.columns

  const columns: DataViewColumn<Row>[] = [
    {
      id: "service",
      header: c.service,
      width: "minmax(11rem,3fr)",
      hideable: false,
      cell: (s) => (
        <PrimaryCell
          icon={LayersIcon}
          title={
            // The tier sits with the name: a seventh column does not fit the 600px peek.
            <span className="inline-flex items-center gap-1.5">
              {s.name}
              {s.tier ? <TierBadge tier={s.tier} size="xs" /> : null}
            </span>
          }
          subtitle={
            <>
              {s.image.replace(/^docker\.io\/(library\/)?/, "")}
              {s.restart ? (
                <span className="block">
                  {t.restart(s.restart, s.restart_default ?? false)}
                </span>
              ) : null}
            </>
          }
        />
      ),
    },
    {
      id: "ports",
      header: c.ports,
      width: "max-content",
      cell: (s) => (
        <MutedCell mono>{s.ports.length ? s.ports.join(", ") : "–"}</MutedCell>
      ),
    },
    {
      id: "depends",
      header: c.dependsOn,
      width: "minmax(4rem,1fr)",
      cell: (s) => (
        <MutedCell>
          {s.depends_on.length ? s.depends_on.join(", ") : "–"}
        </MutedCell>
      ),
    },
    {
      id: "health",
      header: c.healthcheck,
      width: "max-content",
      cell: (s) => <MutedCell>{s.healthcheck ? t.yes : t.no}</MutedCell>,
    },
    ...(live
      ? ([
          {
            id: "state",
            header: c.state,
            width: "max-content",
            cell: (s) =>
              s.status ? (
                <AppStateBadge status={s.status} />
              ) : (
                <Badge variant="secondary" size="sm">
                  {t.states.unknown}
                </Badge>
              ),
          },
          {
            id: "memory",
            header: c.memory,
            width: "max-content",
            cell: (s) => (
              <MutedCell mono>
                {s.status?.memory_bytes != null
                  ? formatMemory(s.status.memory_bytes)
                  : s.memory_mb != null
                    ? t.limit(s.memory_mb)
                    : "–"}
              </MutedCell>
            ),
          },
        ] satisfies DataViewColumn<Row>[])
      : []),
  ]

  return (
    <DataView
      id={id}
      urlPrefix={id}
      rows={services}
      columns={columns}
      getRowId={(s) => s.name}
      toolbar={false}
      // Six columns in a 600px peek: tighter gutters than the 32px default.
      className="[&_.gap-x-8]:gap-x-4"
      pageSize={0}
      empty={{ icon: <LayersIcon />, title: t.services.empty }}
    />
  )
}
