import { RefreshCwIcon, ServerIcon } from "lucide-react"
import { useState } from "react"
import { useSearchParams } from "react-router"
import { toast } from "sonner"

import { EmptyState } from "@/components/shared/empty-state"
import { Page } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"
import { useFormatters } from "@/lib/use-formatters"

import { PlanPeek } from "../components/plan-peek"
import { RunsTable } from "../components/runs-table"
import { SourceHeader } from "../components/source-header"
import { SourceSheet } from "../components/source-sheet"
import { StartImportDialog } from "../components/start-import-dialog"
import { SubscriptionsTable } from "../components/subscriptions-table"
import {
  useDiscover,
  useDiscovery,
  useRuns,
  useSources,
} from "../hooks/use-import"
import { importMessages } from "../messages"
import type { SourceView } from "../types"

export function ImportPage() {
  const t = useMessages(importMessages)
  const sources = useSources()
  const [connecting, setConnecting] = useState(false)
  const [keyOf, setKeyOf] = useState<SourceView | null>(null)
  const source = sources.data?.[0]

  return (
    <Page
      title={t.title}
      description={t.intro}
      actions={source ? <RefreshButton sourceId={source.id} /> : undefined}
      tabs={source ? <ImportTabs /> : undefined}
    >
      <QueryBoundary query={sources}>
        {(list) =>
          list[0] ? (
            <SourceSection
              source={list[0]}
              onShowKey={() => setKeyOf(list[0])}
            />
          ) : (
            <EmptyState
              icon={ServerIcon}
              title={t.hero.title}
              description={t.hero.description}
              action={
                <Button onClick={() => setConnecting(true)}>
                  {t.hero.action}
                </Button>
              }
            />
          )
        }
      </QueryBoundary>
      <SourceSheet
        open={connecting || keyOf !== null}
        source={keyOf}
        onClose={() => {
          setConnecting(false)
          setKeyOf(null)
        }}
      />
    </Page>
  )
}

function useTab(): "subscriptions" | "runs" {
  const [params] = useSearchParams()
  return params.get("tab") === "runs" ? "runs" : "subscriptions"
}

function ImportTabs() {
  const t = useMessages(importMessages).tabs
  const [, setParams] = useSearchParams()
  const tab = useTab()
  return (
    <Tabs
      value={tab}
      onValueChange={(next) =>
        setParams(next === "runs" ? { tab: "runs" } : {}, { replace: true })
      }
    >
      <TabsList variant="underlined">
        <TabsTrigger value="subscriptions">{t.subscriptions}</TabsTrigger>
        <TabsTrigger value="runs">{t.runs}</TabsTrigger>
      </TabsList>
    </Tabs>
  )
}

function RefreshButton({ sourceId }: { sourceId: number }) {
  const t = useMessages(importMessages).list
  const errorMessage = useErrorMessage()
  const discover = useDiscover()
  return (
    <Button
      variant="outline"

      disabled={discover.isPending}
      onClick={() =>
        discover.mutate(sourceId, {
          onError: (error) => toast.error(errorMessage(error)),
        })
      }
    >
      {discover.isPending ? <Spinner /> : <RefreshCwIcon />}
      {discover.isPending ? t.refreshing : t.refresh}
    </Button>
  )
}

function SourceSection({
  source,
  onShowKey,
}: {
  source: SourceView
  onShowKey: () => void
}) {
  const t = useMessages(importMessages)
  const tab = useTab()
  const [, setParams] = useSearchParams()
  const { formatRelative } = useFormatters()
  const discovery = useDiscovery(source.id)
  const runs = useRuns(source.id)
  const [importKeys, setImportKeys] = useState<string[]>([])
  const [planKey, setPlanKey] = useState<string | null>(null)
  const [confirming, setConfirming] = useState(false)

  return (
    <>
      <SourceHeader source={source} onShowKey={onShowKey} />
      {tab === "runs" ? (
        <RunsTable query={runs} />
      ) : (
        <QueryBoundary query={discovery}>
          {(d) => (
            <div className="flex flex-col gap-3">
              <p className="text-sm text-secondary">
                {d.discovered_at
                  ? t.list.discoveredAt(formatRelative(d.discovered_at))
                  : t.list.neverRead}
              </p>
              {d.discovered_at || d.subscriptions.length > 0 ? (
                <SubscriptionsTable
                  rows={d.subscriptions}
                  onOpen={setPlanKey}
                  onImport={(keys) => {
                    setImportKeys(keys)
                    setConfirming(true)
                  }}
                />
              ) : null}
            </div>
          )}
        </QueryBoundary>
      )}
      <PlanPeek
        sourceId={source.id}
        keyName={planKey}
        onClose={() => setPlanKey(null)}
      />
      <StartImportDialog
        open={confirming}
        onOpenChange={setConfirming}
        sourceId={source.id}
        keys={importKeys}
        onStarted={() => {
          setImportKeys([])
          setParams({ tab: "runs" }, { replace: true })
        }}
      />
    </>
  )
}
