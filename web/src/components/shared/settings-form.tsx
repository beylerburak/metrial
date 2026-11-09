import type { FormEvent, ReactNode } from "react"

import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { cn } from "@/lib/utils"

type SettingsFormProps = {
  children: ReactNode
  onSubmit: (event: FormEvent<HTMLFormElement>) => void
  onReset: () => void
  saveLabel: string
  resetLabel: string
  pending?: boolean
  /** Nothing to save or reset yet. */
  pristine?: boolean
  className?: string
}

/**
 * A settings page's single form (docs/ui.md, "Page rules"): fields in a column of at most 720px
 * and one footer with Reset (outline) and Save (primary).
 */
export function SettingsForm({
  children,
  onSubmit,
  onReset,
  saveLabel,
  resetLabel,
  pending = false,
  pristine = false,
  className,
}: SettingsFormProps) {
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    onSubmit(event)
  }

  return (
    <form
      onSubmit={submit}
      className={cn("flex w-full max-w-[720px] flex-col gap-6", className)}
    >
      {children}
      <div className="flex flex-wrap items-center justify-end gap-2 border-t border-gray-alpha-150 pt-5">
        <Button
          type="button"
          variant="outline"
          disabled={pristine || pending}
          onClick={onReset}
        >
          {resetLabel}
        </Button>
        <Button type="submit" disabled={pristine || pending}>
          {pending ? <Spinner /> : null}
          {saveLabel}
        </Button>
      </div>
    </form>
  )
}
