import { ArrowRightIcon, GlobeIcon, PlusIcon, Trash2Icon } from "lucide-react"
import { useState } from "react"

import {
  DataView,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { SectionCard } from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { ErrorLog } from "@/features/apps"
import { useMessages } from "@/i18n"
import { siteName } from "@/lib/project-name"

import { useStackMutations } from "../hooks/use-stacks"
import { useStackError } from "../lib"
import { stacksMessages } from "../messages"
import type { RouteView, Stack } from "../types"
import { ExposeDialog } from "./expose-dialog"

/** Domains served by the stack: domain → service:port, with unexpose and the Expose modal. */
export function StackRoutes({ stack }: { stack: Stack }) {
  const t = useMessages(stacksMessages)
  const r = t.routes
  const { unexpose } = useStackMutations(stack.subscription_id)
  const stackError = useStackError()
  const [exposing, setExposing] = useState(false)

  const columns: DataViewColumn<RouteView>[] = [
    {
      id: "domain",
      header: r.domain,
      width: "minmax(8rem,2fr)",
      hideable: false,
      cell: (x) => (
        <PrimaryCell
          icon={GlobeIcon}
          title={
            x.path === "/"
              ? siteName(x.domain)
              : `${siteName(x.domain)}${x.path}`
          }
          subtitle={x.upstream}
        />
      ),
    },
    {
      id: "target",
      header: r.target,
      width: "minmax(10rem,1fr)",
      cell: (x) => (
        <span className="flex min-w-0 items-center gap-1.5 text-sm">
          <ArrowRightIcon
            className="size-4 shrink-0 text-secondary"
            strokeWidth={1.5}
          />
          <span
            className={
              x.strip_prefix ? "shrink-0 tabular-nums" : "truncate tabular-nums"
            }
          >
            {x.service}:{x.container_port}
          </span>
          {x.strip_prefix ? (
            <Badge
              variant="secondary"
              size="sm"
              title={r.stripHint}
              className="min-w-0 truncate"
            >
              {r.stripBadge}
            </Badge>
          ) : null}
        </span>
      ),
    },
  ]

  return (
    <>
      <SectionCard
        title={r.title}
        description={r.description}
        as="div"
        bare
        actions={
          <Button
            variant="outline"
            size="sm"
            disabled={stack.services.length === 0}
            onClick={() => setExposing(true)}
          >
            <PlusIcon />
            {r.expose}
          </Button>
        }
      >
        {unexpose.isError ? (
          <ErrorLog message={stackError(unexpose.error)} />
        ) : null}
        <DataView
          id="stack-routes"
          urlPrefix="sr"
          rows={stack.routes}
          columns={columns}
          getRowId={(x) => `${x.domain_id}${x.path}`}
          toolbar={false}
          pageSize={0}
          empty={{
            icon: <GlobeIcon />,
            title: r.empty,
            description: r.emptyHint,
          }}
          rowActions={(x) => (
            <Button
              variant="ghost"
              size="icon"
              aria-label={r.remove(
                x.path === "/"
                  ? siteName(x.domain)
                  : `${siteName(x.domain)}${x.path}`
              )}
              disabled={unexpose.isPending}
              onClick={() =>
                unexpose.mutate({
                  id: stack.id,
                  domainId: x.domain_id,
                  path: x.path,
                })
              }
            >
              <Trash2Icon />
            </Button>
          )}
        />
      </SectionCard>
      <ExposeDialog stack={stack} open={exposing} onOpenChange={setExposing} />
    </>
  )
}
