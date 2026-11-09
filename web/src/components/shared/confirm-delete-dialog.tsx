import { CircleAlertIcon } from "lucide-react"
import { useState, type FormEvent, type ReactNode } from "react"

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
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Spinner } from "@/components/ui/spinner"
import { commonMessages, useMessages } from "@/i18n"

type ConfirmDeleteDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  title: string
  description: string
  /** What goes away, one short line each. */
  consequences: string[]
  /** The value the user has to type before the delete button unlocks. */
  confirmValue: string
  confirmLabel: ReactNode
  submitLabel: string
  isPending: boolean
  error?: string | null
  onConfirm: () => void
}

/** Modal for irreversible deletes: lists what is removed and asks to type the record's name. */
export function ConfirmDeleteDialog({
  open,
  onOpenChange,
  title,
  description,
  consequences,
  confirmValue,
  confirmLabel,
  submitLabel,
  isPending,
  error,
  onConfirm,
}: ConfirmDeleteDialogProps) {
  const [typed, setTyped] = useState("")
  const common = useMessages(commonMessages)

  function handleOpenChange(next: boolean) {
    if (isPending) {
      return
    }
    onOpenChange(next)
    if (!next) {
      setTyped("")
    }
  }

  function handleSubmit(event: FormEvent) {
    event.preventDefault()
    if (typed === confirmValue && !isPending) {
      onConfirm()
    }
  }

  return (
    <Dialog open={open} onOpenChange={handleOpenChange}>
      <DialogContent className="sm:max-w-md">
        <form onSubmit={handleSubmit} className="flex flex-col gap-5">
          <DialogHeader>
            <DialogTitle>{title}</DialogTitle>
            <DialogDescription>{description}</DialogDescription>
          </DialogHeader>

          <div className="flex flex-col gap-4">
            <ul className="flex list-disc flex-col gap-1 rounded-xl bg-gray-75 py-3 pr-4 pl-8 text-sm">
              {consequences.map((item) => (
                <li key={item}>{item}</li>
              ))}
            </ul>
            <Field>
              <FieldLabel htmlFor="confirm-delete">{confirmLabel}</FieldLabel>
              <Input
                id="confirm-delete"
                value={typed}
                onChange={(event) => setTyped(event.target.value)}
                autoComplete="off"
                autoCapitalize="off"
                spellCheck={false}
                autoFocus
              />
            </Field>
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
              onClick={() => handleOpenChange(false)}
            >
              {common.cancel}
            </Button>
            <Button
              type="submit"
              variant="destructive"
              disabled={typed !== confirmValue || isPending}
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
