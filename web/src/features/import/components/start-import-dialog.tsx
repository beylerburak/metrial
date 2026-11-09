import { useState } from "react"
import { toast } from "sonner"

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

import { useStartRuns } from "../hooks/use-import"
import { importMessages } from "../messages"
import type { ImportOptions, StartResult } from "../types"
import {
  DEFAULT_TOGGLES,
  OptionsToggles,
  type Toggles,
} from "./options-toggles"

/** Starts runs and reports the outcome: a toast per failure, one success toast. */
export function useStartImport(sourceId: number) {
  const t = useMessages(importMessages).start
  const errorMessage = useErrorMessage()
  const start = useStartRuns()

  function run(
    keys: string[],
    options: ImportOptions,
    after: (started: StartResult[]) => void
  ) {
    start.mutate(
      { sourceId, keys, options },
      {
        onSuccess: (results) => {
          const started = results.filter((r) => r.run)
          for (const r of results) {
            if (r.error) toast.error(t.someFailed(r.key, r.error))
          }
          if (started.length > 0) {
            toast.success(t.started(started.length))
            after(started)
          }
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
  const t = useMessages(importMessages)
  const common = useMessages(commonMessages)
  const [toggles, setToggles] = useState<Toggles>(DEFAULT_TOGGLES)
  const { run, isPending } = useStartImport(sourceId)

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => !isPending && onOpenChange(next)}
    >
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{t.start.title(keys.length)}</DialogTitle>
          <DialogDescription>{t.start.description}</DialogDescription>
        </DialogHeader>
        <ul className="m-0 max-h-40 list-none divide-y overflow-y-auto rounded-xl border p-0 text-sm">
          {keys.map((key) => (
            <li key={key} className="px-3 py-2 text-foreground">
              {key}
            </li>
          ))}
        </ul>
        <div className="flex flex-col gap-3">
          <h3 className="text-sm font-medium text-foreground">
            {t.start.options}
          </h3>
          <OptionsToggles value={toggles} onChange={setToggles} />
        </div>
        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            disabled={isPending}
            onClick={() => onOpenChange(false)}
          >
            {common.cancel}
          </Button>
          <Button
            type="button"
            disabled={isPending}
            onClick={() =>
              run(keys, toggles, () => {
                onOpenChange(false)
                onStarted()
              })
            }
          >
            {isPending ? <Spinner /> : null}
            {t.start.submit(keys.length)}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
