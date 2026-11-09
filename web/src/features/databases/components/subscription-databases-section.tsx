import { PlusIcon } from "lucide-react"
import { useState } from "react"

import { PageFootnote } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionHeader } from "@/components/shared/section-card"
import { Button } from "@/components/ui/button"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { useMessages } from "@/i18n"
import { hasRoom } from "@/lib/limits"

import {
  useDatabaseEngines,
  useSubscriptionDatabases,
} from "../hooks/use-databases"
import { databasesMessages } from "../messages"
import type { DatabaseCredentials } from "../types"
import { CreateDatabaseDialog } from "./create-database-dialog"
import { CredentialsDialog } from "./credentials-dialog"
import { DatabasesTable } from "./databases-table"
import { DatabaseServersCallout } from "./servers-callout"

type SubscriptionDatabasesSectionProps = {
  subscriptionId: number
  sysUser: string
  /** Plan limit. */
  maxDatabases: number
}

/** Databases card of the subscription page: usage against the plan, list and create. */
export function SubscriptionDatabasesSection({
  subscriptionId,
  sysUser,
  maxDatabases,
}: SubscriptionDatabasesSectionProps) {
  const t = useMessages(databasesMessages)
  const engines = useDatabaseEngines()
  const databases = useSubscriptionDatabases(subscriptionId)
  const [createOpen, setCreateOpen] = useState(false)
  const [credentials, setCredentials] = useState<DatabaseCredentials | null>(
    null
  )
  const enabled = (engines.data ?? [])
    .filter((e) => e.enabled)
    .map((e) => e.engine)
  const used = databases.data?.length ?? 0
  const full = !hasRoom(maxDatabases, used)
  const configured = enabled.length > 0

  const addButton = (
    <Button
      disabled={!configured || full || databases.isPending}
      onClick={() => setCreateOpen(true)}
    >
      <PlusIcon />
      {t.add}
    </Button>
  )

  const addAction =
    full && configured ? (
      <Tooltip>
        <TooltipTrigger asChild>
          <span tabIndex={0}>{addButton}</span>
        </TooltipTrigger>
        <TooltipContent>{t.limitReached}</TooltipContent>
      </Tooltip>
    ) : (
      addButton
    )

  return (
    <section className="flex flex-col gap-3">
      <SectionHeader
        title={t.title}
        description={t.description}
        actions={configured && used > 0 ? addAction : null}
      />
      <QueryBoundary query={engines} skeleton="lines">
        {() =>
          !configured ? (
            <DatabaseServersCallout />
          ) : (
            <>
              <DatabasesTable
                query={databases}
                urlPrefix="db"
                emptyAction={
                  <Button disabled={full} onClick={() => setCreateOpen(true)}>
                    <PlusIcon />
                    {t.add}
                  </Button>
                }
              />
              {used > 0 ? (
                <PageFootnote className="mt-2">
                  {t.usage(used, maxDatabases)}
                </PageFootnote>
              ) : null}
            </>
          )
        }
      </QueryBoundary>
      {configured ? (
        <CreateDatabaseDialog
          key={enabled.join()}
          subscriptionId={subscriptionId}
          sysUser={sysUser}
          engines={enabled}
          open={createOpen}
          onOpenChange={setCreateOpen}
          onCreated={setCredentials}
        />
      ) : null}
      <CredentialsDialog
        credentials={credentials}
        onClose={() => setCredentials(null)}
      />
    </section>
  )
}
