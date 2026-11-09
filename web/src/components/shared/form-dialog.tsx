import { CircleAlertIcon } from "lucide-react"
import type { FormEvent, ReactNode } from "react"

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
import { commonMessages, useMessages } from "@/i18n"

type FormDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  title: string
  description?: string
  submitLabel: string
  destructive?: boolean
  disabled?: boolean
  isPending: boolean
  error?: string | null
  onSubmit: () => void
  children?: ReactNode
}

/** Small modal with a form body, Cancel and a primary action. */
export function FormDialog({
  open,
  onOpenChange,
  title,
  description,
  submitLabel,
  destructive,
  disabled,
  isPending,
  error,
  onSubmit,
  children,
}: FormDialogProps) {
  const common = useMessages(commonMessages)

  function handleSubmit(event: FormEvent) {
    event.preventDefault()
    if (!disabled && !isPending) {
      onSubmit()
    }
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => !isPending && onOpenChange(next)}
    >
      <DialogContent className="sm:max-w-md">
        <form onSubmit={handleSubmit} className="flex flex-col gap-5">
          <DialogHeader>
            <DialogTitle>{title}</DialogTitle>
            {description ? (
              <DialogDescription>{description}</DialogDescription>
            ) : (
              <DialogDescription className="sr-only">{title}</DialogDescription>
            )}
          </DialogHeader>
          <div className="flex flex-col gap-4">
            {children}
            {error ? (
              <Alert variant="destructive">
                <CircleAlertIcon />
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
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
              type="submit"
              variant={destructive ? "destructive" : "default"}
              disabled={disabled || isPending}
            >
              {isPending ? <Spinner /> : null}
              {submitLabel}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
