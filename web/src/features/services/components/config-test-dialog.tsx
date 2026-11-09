import { CircleAlertIcon, CircleCheckIcon } from "lucide-react"
import { useEffect } from "react"

import { Alert, AlertDescription } from "@/components/ui/alert"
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
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useConfigTest } from "../hooks/use-services"
import { servicesMessages } from "../messages"

/** Runs the service's config test when opened and shows its output. Closed while null. */
export function ConfigTestDialog({
  service,
  onClose,
}: {
  service: string | null
  onClose: () => void
}) {
  const t = useMessages(servicesMessages).testDialog
  const errorMessage = useErrorMessage()
  const test = useConfigTest()
  const { mutate, reset } = test

  useEffect(() => {
    if (service) mutate(service)
    else reset()
  }, [service, mutate, reset])

  const result = test.data

  return (
    <Dialog open={service !== null} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="gap-0 p-0 sm:max-w-2xl">
        <DialogHeader className="gap-1.5 p-6 pb-4">
          <DialogTitle className="text-lg leading-[1.625rem] font-medium">
            {t.title(service ?? "")}
          </DialogTitle>
          <DialogDescription>
            {test.isPending
              ? t.running
              : result
                ? result.ok
                  ? t.ok
                  : t.failed
                : t.running}
          </DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-3 px-6 pb-4">
          {test.isPending ? (
            <div className="flex items-center gap-2 text-sm text-muted-foreground">
              <Spinner />
              {t.running}
            </div>
          ) : test.isError ? (
            <Alert variant="destructive">
              <CircleAlertIcon />
              <AlertDescription>{errorMessage(test.error)}</AlertDescription>
            </Alert>
          ) : result ? (
            <>
              <p className="flex items-center gap-2 text-sm font-medium">
                {result.ok ? (
                  <CircleCheckIcon className="size-4 text-status-good" />
                ) : (
                  <CircleAlertIcon className="size-4 text-status-critical" />
                )}
                {result.ok ? t.ok : t.failed}
              </p>
              <pre className="max-h-80 overflow-auto rounded-control bg-gray-alpha-100 p-3 font-mono text-caption whitespace-pre-wrap">
                {result.output.trim() || t.noOutput}
              </pre>
            </>
          ) : null}
        </div>
        <DialogFooter className="px-6 pb-6">
          <Button
            type="button"
            variant="outline"
            disabled={test.isPending || !service}
            onClick={() => service && mutate(service)}
          >
            {t.again}
          </Button>
          <Button type="button" onClick={onClose}>
            {t.close}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
