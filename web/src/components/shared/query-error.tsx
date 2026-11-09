import { CircleAlertIcon, RotateCwIcon } from "lucide-react"

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { commonMessages, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

/** "Couldn't load" alert with the localized reason and a retry button. */
export function QueryError({
  error,
  onRetry,
  retrying = false,
}: {
  error: unknown
  onRetry?: () => void
  retrying?: boolean
}) {
  const { loadFailed, retry } = useMessages(commonMessages)
  const errorMessage = useErrorMessage()

  return (
    <Alert variant="destructive">
      <CircleAlertIcon />
      <AlertTitle>{loadFailed}</AlertTitle>
      <AlertDescription className="flex flex-col items-start gap-3">
        <span>{errorMessage(error)}</span>
        {onRetry ? (
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={onRetry}
            disabled={retrying}
            className="text-foreground"
          >
            {retrying ? <Spinner /> : <RotateCwIcon />}
            {retry}
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  )
}
