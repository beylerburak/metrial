import { GlobeIcon, LayersIcon, PlusIcon } from "lucide-react"
import { useState } from "react"
import { useSearchParams } from "react-router"

import {
  DataView,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { SectionCard } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import { AppStateBadge, appsMessages, useApps } from "@/features/apps"
import { TierNeedBadge } from "@/features/container-tiers"
import { useMessages } from "@/i18n"
import { siteName } from "@/lib/project-name"

import { useStacks } from "../hooks/use-stacks"
import { countStates } from "../lib"
import { stacksMessages } from "../messages"
import type { Stack } from "../types"
import { DesiredBadge } from "./badges"
import { NewStackPeek } from "./new-stack-peek"
import { StackPeek } from "./stack-peek"

/** Compose stacks of a subscription: list, create peek and detail peek. */
export function StacksSection({ subscriptionId }: { subscriptionId: number }) {
  const t = useMessages(stacksMessages)
  const apps = useMessages(appsMessages)
  const query = useStacks(subscriptionId)
  const runtimes = useApps(subscriptionId)
  const [search, setSearch] = useSearchParams()
  // `?new=stack` (a new container project) opens the create peek.
  const [creating, setCreating] = useState(search.get("new") === "stack")
  function changeCreating(next: boolean) {
    setCreating(next)
    if (next || !search.has("new")) return
    const rest = new URLSearchParams(search)
    rest.delete("new")
    setSearch(rest, { replace: true })
  }
  // `?stack=<id>` opens that stack's peek.
  const [openId, setOpenId] = useState<number | null>(() => {
    const id = Number(search.get("stack"))
    return id > 0 ? id : null
  })
  const stacks = query.data ?? []
  const current = stacks.find((s) => s.id === openId)

  // Podman availability is a server fact: a stack says it, else any site runtime does.
  const containersAvailable =
    stacks[0]?.containers_available ??
    runtimes.data?.[0]?.containers_available ??
    true
  const c = t.columns

  const columns: DataViewColumn<Stack>[] = [
    {
      id: "name",
      header: c.name,
      width: "minmax(10rem,2fr)",
      hideable: false,
      cell: (s) => (
        <PrimaryCell
          icon={LayersIcon}
          title={s.name}
          subtitle={t.sourceLabel(s)}
        />
      ),
      sortValue: (s) => s.name,
    },
    {
      id: "services",
      header: c.services,
      width: "minmax(8rem,1fr)",
      hideBelow: "sm",
      cell: (s) => {
        const counts = [...countStates(s.services)]
        return (
          <div className="flex min-w-0 flex-col">
            <span className="text-sm leading-[18px]">
              {t.serviceCount(s.services.length)}
            </span>
            {counts.length ? (
              <span className="line-clamp-1 text-[13px] leading-[18px] text-secondary">
                {counts
                  .map(
                    ([key, n]) =>
                      `${n} ${(apps.states[key] ?? key).toLowerCase()}`
                  )
                  .join(" · ")}
              </span>
            ) : null}
          </div>
        )
      },
      sortValue: (s) => s.services.length,
    },
    {
      id: "routes",
      header: c.routes,
      width: "minmax(8rem,1fr)",
      hideBelow: "md",
      cell: (s) =>
        s.routes.length ? (
          <span className="flex min-w-0 items-center gap-1.5 text-sm">
            <GlobeIcon
              className="size-4 shrink-0 text-secondary"
              strokeWidth={1.5}
            />
            <span className="truncate">
              {s.routes.map((r) => siteName(r.domain)).join(", ")}
            </span>
          </span>
        ) : (
          <MutedCell>{t.noRoutes}</MutedCell>
        ),
    },
    {
      id: "tier",
      header: c.tier,
      width: "max-content",
      hideBelow: "lg",
      cell: (s) =>
        s.tier ? (
          <TierNeedBadge
            need={s.tier}
            ceiling={s.container_tier}
            rootful={s.rootful}
          />
        ) : (
          <MutedCell>–</MutedCell>
        ),
    },
    {
      id: "desired",
      header: c.desired,
      width: "max-content",
      hideBelow: "lg",
      cell: (s) => <DesiredBadge running={s.running} />,
      sortValue: (s) => Number(s.running),
    },
    {
      id: "state",
      header: c.state,
      width: "max-content",
      cell: (s) =>
        s.pod ? <AppStateBadge status={s.pod} /> : <MutedCell>–</MutedCell>,
    },
  ]

  const createButton = (
    <Button disabled={!containersAvailable} onClick={() => setCreating(true)}>
      <PlusIcon />
      {t.newStack}
    </Button>
  )

  return (
    <>
      <SectionCard
        title={t.title}
        description={containersAvailable ? t.description : t.containersOff}
        as="div"
        bare
        actions={createButton}
      >
        <DataView
          id="stacks"
          urlPrefix="st"
          query={query}
          columns={columns}
          getRowId={(s) => s.id}
          rowLabel={(s) => s.name}
          onRowClick={(s) => setOpenId(s.id)}
          search={(s) =>
            `${s.name} ${s.routes.map((r) => siteName(r.domain)).join(" ")}`
          }
          searchPlaceholder={t.search}
          pageSize={0}
          empty={{
            icon: <LayersIcon />,
            title: t.empty,
            description: containersAvailable ? t.emptyHint : t.containersOff,
            action: containersAvailable ? createButton : undefined,
          }}
        />
      </SectionCard>
      <NewStackPeek
        subscriptionId={subscriptionId}
        open={creating && containersAvailable}
        onOpenChange={changeCreating}
      />
      {current ? (
        <StackPeek
          stack={current}
          open
          onOpenChange={(next) => (next ? null : setOpenId(null))}
        />
      ) : null}
    </>
  )
}
