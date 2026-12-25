import { useState } from "react"
import { toast } from "sonner"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Spinner } from "@/components/ui/spinner"
import { commonMessages, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { usePlans, useStartRuns } from "../hooks/use-import"
import { importMessages } from "../messages"
import type { ImportOptions, StartResult } from "../types"
import {
  DEFAULT_TOGGLES,
  OptionsToggles,
  type Toggles,
} from "./options-toggles"
import { PlanBody } from "./plan-body"

/** Starts runs and reports the outcome: a toast per failure, one success toast. */
export function useStartImport(sourceId: number) {
  const t = useMessages(importMessages).start
  const errorMessage = useErrorMessage()
  const start = useStartRuns()

  function run(
    keys: string[],
    approved: Record<string, string>,
    options: ImportOptions,
    after: (results: StartResult[]) => void
  ) {
    start.mutate(
      { sourceId, keys, approved, options },
      {
        onSuccess: (results) => {
          for (const r of results) {
            if (r.plan_changed) toast.error(t.planChanged(r.key))
            else if (r.error) toast.error(t.someFailed(r.key, r.error))
          }
          const started = results.filter((r) => r.run).length
          if (started > 0) toast.success(t.started(started))
          after(results)
        },
        onError: (error) => toast.error(errorMessage(error)),
      }
    )
  }

  return { run, isPending: start.isPending }
}

/** Confirm dialog for importing the selected subscriptions. */
export function StartImportDialog({
  open,
  onOpenChange,
  sourceId,
  keys,
  onStarted,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  sourceId: number
  keys: string[]
  onStarted: () => void
}) {
  const [toggles, setToggles] = useState<Toggles>(DEFAULT_TOGGLES)
  const { run, isPending } = useStartImport(sourceId)

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => !isPending && onOpenChange(next)}
    >
      <DialogContent className="sm:max-w-[37.5rem]">
        <StartImportBody
          sourceId={sourceId}
          keys={keys}
          toggles={toggles}
          onToggles={setToggles}
          run={run}
          isPending={isPending}
          onCancel={() => onOpenChange(false)}
          onDone={() => {
            onOpenChange(false)
            onStarted()
          }}
        />
      </DialogContent>
    </Dialog>
  )
}

/** Mounted while the dialog is open: each subscription's plan, then the start. */
function StartImportBody({
  sourceId,
  keys,
  toggles,
  onToggles,
  run,
  isPending,
  onCancel,
  onDone,
}: {
  sourceId: number
  keys: string[]
  toggles: Toggles
  onToggles: (toggles: Toggles) => void
  run: ReturnType<typeof useStartImport>["run"]
  isPending: boolean
  onCancel: () => void
  onDone: () => void
}) {
  const t = useMessages(importMessages)
  const common = useMessages(commonMessages)
  const errorMessage = useErrorMessage()
  const [started, setStarted] = useState<string[]>([])
  const [changed, setChanged] = useState<string[]>([])
  const [opened, setOpened] = useState<string | null>(null)
  const waiting = keys.filter((key) => !started.includes(key))
  const plans = usePlans(sourceId, waiting, toggles)
  const approved: Record<string, string> = {}
  waiting.forEach((key, i) => {
    const plan = plans[i]?.data
    if (plan) approved[key] = plan.digest
  })
  const planned = Object.keys(approved)
  const loading = plans.some((q) => q.isFetching)

  function submit() {
    setChanged([])
    run(planned, approved, toggles, (results) => {
      const moved = results.filter((r) => r.plan_changed).map((r) => r.key)
      const done = results.filter((r) => r.run).map((r) => r.key)
      if (moved.length === 0) {
        if (done.length > 0) onDone()
        return
      }
      // Stay open with what did not start, and read the changed plans again.
      setStarted((before) => [...before, ...done])
      setChanged(moved)
      for (const key of moved) void plans[waiting.indexOf(key)]?.refetch()
    })
  }

  return (
    <>
      <DialogHeader>
        <DialogTitle>{t.start.title(waiting.length)}</DialogTitle>
        <DialogDescription>{t.start.description}</DialogDescription>
      </DialogHeader>
      <ul className="m-0 max-h-[50vh] list-none divide-y overflow-y-auto rounded-xl border p-0 text-sm">
        {waiting.map((key, i) => {
          const query = plans[i]
          const plan = query?.data
          const expanded = opened === key
          return (
            <li key={key} className="flex flex-col gap-3 px-3 py-2">
              <div className="flex min-h-7 items-center gap-2">
                <span className="min-w-0 flex-1 truncate text-foreground">
                  {key}
                </span>
                {changed.includes(key) ? (
                  <Badge size="sm" variant="warning">
                    {t.start.changed}
                  </Badge>
                ) : null}
                {plan?.conflicts.length ? (
                  <Badge size="sm" variant="destructive">
                    {t.plan.conflicts}
                  </Badge>
                ) : null}
                {plan?.warnings.length ? (
                  <Badge size="sm" variant="warning">
                    {t.plan.warnings}
                  </Badge>
                ) : null}
                {query?.isFetching ? <Spinner /> : null}
                {plan ? (
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    aria-expanded={expanded}
                    onClick={() => setOpened(expanded ? null : key)}
                  >
                    {expanded ? t.start.hidePlan : t.start.showPlan}
                  </Button>
                ) : null}
                {query?.isError && !query.isFetching ? (
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={() => void query.refetch()}
                  >
                    {t.plan.retry}
                  </Button>
                ) : null}
              </div>
              {query?.isError ? (
                <p className="text-xs break-words text-destructive">
                  {t.plan.failed} {errorMessage(query.error)}
                </p>
              ) : null}
              {expanded && plan ? (
                <div className="flex flex-col gap-6 pb-2">
                  <PlanBody plan={plan} />
                </div>
              ) : null}
            </li>
          )
        })}
      </ul>
      <div className="flex flex-col gap-3">
        <h3 className="text-sm font-medium text-foreground">
          {t.start.options}
        </h3>
        <OptionsToggles value={toggles} onChange={onToggles} />
      </div>
      <DialogFooter>
        <Button
          type="button"
          variant="outline"
          disabled={isPending}
          onClick={onCancel}
        >
          {common.cancel}
        </Button>
        <Button
          type="button"
          disabled={isPending || loading || planned.length === 0}
          onClick={submit}
        >
          {isPending || loading ? <Spinner /> : null}
          {t.start.submit(loading ? waiting.length : planned.length)}
        </Button>
      </DialogFooter>
    </>
  )
}
