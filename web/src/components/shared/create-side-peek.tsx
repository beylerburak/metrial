import type { LucideIcon } from "lucide-react"
import { PlusIcon } from "lucide-react"
import { useState, type ReactNode } from "react"
import { useSearchParams } from "react-router"

import { SidePeekForm } from "@/components/shared/side-peek"
import { Button } from "@/components/ui/button"
import { useErrorMessage } from "@/lib/use-error-message"

type CreateMutation<TVariables, TData> = {
  isPending: boolean
  isError: boolean
  error: unknown
  mutateAsync: (variables: TVariables) => Promise<TData>
  reset: () => void
}

type CreateSidePeekProps<TVariables, TData> = {
  mutation: CreateMutation<TVariables, TData>
  /** Maps the submitted form to the mutation payload. */
  toPayload: (form: FormData) => TVariables
  icon: LucideIcon
  triggerLabel: string
  title: string
  submitLabel: string
  /** Shown when the API answers 409 (record already exists). */
  duplicateMessage: string
  /** Replaces the standard "+ Add" trigger button (e.g. an outline "Customize…"). */
  trigger?: ReactNode
  /** Runs after the panel closed, e.g. to open the new record. */
  onCreated?: (created: TData) => void
  children: ReactNode
}

/** Opening a list page with `?new=1` (quick actions, ⌘K) opens its create panel. */
export const CREATE_PARAM = "new"

/**
 * SidePeekForm wired to a create mutation, with the standard "Add" trigger button. Opens by
 * itself when the URL carries `?new=1`; closing removes the parameter again.
 */
export function CreateSidePeek<TVariables, TData>({
  mutation,
  toPayload,
  icon,
  triggerLabel,
  title,
  submitLabel,
  duplicateMessage,
  trigger,
  onCreated,
  children,
}: CreateSidePeekProps<TVariables, TData>) {
  const errorMessage = useErrorMessage()
  const [params, setParams] = useSearchParams()
  const requested = params.get(CREATE_PARAM) === "1"
  const [open, setOpen] = useState(requested)
  // A later `?new=1` (⌘K while already on the page) opens it too.
  const [seen, setSeen] = useState(requested)
  if (requested !== seen) {
    setSeen(requested)
    if (requested) setOpen(true)
  }

  function handleOpenChange(next: boolean) {
    setOpen(next)
    if (!next && params.has(CREATE_PARAM)) {
      setParams(
        (current) => {
          const rest = new URLSearchParams(current)
          rest.delete(CREATE_PARAM)
          return rest
        },
        { replace: true }
      )
    }
  }

  return (
    <SidePeekForm
      open={open}
      onOpenChange={handleOpenChange}
      icon={icon}
      trigger={
        trigger ?? (
          <Button>
            <PlusIcon />
            {triggerLabel}
          </Button>
        )
      }
      title={title}
      submitLabel={submitLabel}
      isPending={mutation.isPending}
      error={
        mutation.isError
          ? errorMessage(mutation.error, { 409: duplicateMessage })
          : null
      }
      onSubmit={(form) => mutation.mutateAsync(toPayload(form))}
      onSubmitted={onCreated}
      onClose={mutation.reset}
    >
      {children}
    </SidePeekForm>
  )
}

/**
 * Button that opens the page's CreateSidePeek (sets `?new=1`), for empty states: "No customers
 * yet" → "Add customer".
 */
export function OpenCreateButton({ label }: { label: string }) {
  const [, setParams] = useSearchParams()
  return (
    <Button
      onClick={() =>
        setParams(
          (current) => {
            const next = new URLSearchParams(current)
            next.set(CREATE_PARAM, "1")
            return next
          },
          { replace: true }
        )
      }
    >
      <PlusIcon />
      {label}
    </Button>
  )
}
