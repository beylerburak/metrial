import { HammerIcon } from "lucide-react"

import {
  DataView,
  DateCell,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { SectionHeader } from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"
import { siteName } from "@/lib/project-name"

import { useBuilds } from "../hooks/use-builds"
import { buildsMessages } from "../messages"
import type { QueuedBuild } from "../types"

/** Running and waiting builds of the whole server, live. */
export function BuildQueueCard() {
  const { list: t, queue, page } = useMessages(buildsMessages)
  const { formatMegabytes } = useFormatters()
  const query = useBuilds()
  const limits = query.data?.limits

  const columns: DataViewColumn<QueuedBuild>[] = [
    {
      id: "site",
      header: t.columns.site,
      width: "minmax(10rem,2fr)",
      hideable: false,
      cell: (b) => (
        <PrimaryCell
          icon={HammerIcon}
          title={siteName(b.domain)}
          subtitle={
            b.deployment_id !== null ? `#${b.deployment_id}` : undefined
          }
        />
      ),
      sortValue: (b) => siteName(b.domain),
    },
    {
      id: "kind",
      header: t.columns.kind,
      width: "max-content",
      hideBelow: "md",
      cell: (b) => <MutedCell>{t.kind[b.kind]}</MutedCell>,
      sortValue: (b) => b.kind,
    },
    {
      id: "status",
      header: t.columns.status,
      width: "minmax(12rem,2fr)",
      cell: (b) => (
        <span className="flex flex-col gap-0.5">
          <span>
            {b.status === "running" ? (
              <Badge size="sm" variant="info">
                <Spinner className="size-3" />
                {t.running}
              </Badge>
            ) : (
              <Badge size="sm" variant="secondary">
                {t.waiting(b.position)}
              </Badge>
            )}
          </span>
          {b.status === "queued" && b.reason ? (
            <span className="text-xm text-secondary">
              {b.reason === "memory" && b.need_mb !== null && b.free_mb !== null
                ? queue.memoryDetail(
                    formatMegabytes(b.need_mb),
                    formatMegabytes(b.free_mb)
                  )
                : queue.reason[b.reason]}
            </span>
          ) : null}
        </span>
      ),
      sortValue: (b) => (b.status === "running" ? 0 : (b.position ?? 999)),
    },
    {
      id: "memory",
      header: t.columns.memory,
      width: "minmax(14rem,2fr)",
      hideBelow: "sm",
      cell: (b) => (
        <MutedCell mono>
          {t.memory(
            b.current_mb !== null ? formatMegabytes(b.current_mb) : null,
            formatMegabytes(b.expected_mb),
            formatMegabytes(b.cap_mb)
          )}
        </MutedCell>
      ),
    },
    {
      id: "since",
      header: t.columns.since,
      width: "max-content",
      hideBelow: "sm",
      cell: (b) => <DateCell value={b.started_at ?? b.created_at} relative />,
      sortValue: (b) => b.started_at ?? b.created_at,
    },
  ]

  return (
    <section className="flex min-w-0 flex-col gap-3">
      <SectionHeader
        title={t.title}
        description={
          limits
            ? `${t.description} ${page.server(
                limits.cores,
                formatMegabytes(limits.total_mb),
                formatMegabytes(limits.available_mb)
              )}`
            : t.description
        }
      />
      <DataView
        id="builds-queue"
        urlPrefix="bq"
        query={{
          ...query,
          data: query.data?.builds,
        }}
        columns={columns}
        getRowId={(b) => b.id}
        rowLabel={(b) => siteName(b.domain)}
        search={(b) => siteName(b.domain)}
        searchPlaceholder={t.search}
        pageSize={0}
        empty={{
          icon: <HammerIcon />,
          title: t.emptyTitle,
          description: t.emptyDescription,
        }}
      />
    </section>
  )
}
