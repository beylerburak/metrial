import type { LucideIcon } from "lucide-react"
import { CircleAlertIcon, XIcon } from "lucide-react"
import { useState, type FormEvent, type ReactNode } from "react"

import { IconTile } from "@/components/shared/icon-tile"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
  Sheet,
  SheetClose,
  SheetContent,
  SheetDescription,
  SheetTitle,
  SheetTrigger,
} from "@/components/ui/sheet"
import { Spinner } from "@/components/ui/spinner"
import { commonMessages, useMessages } from "@/i18n"

type SidePeekFormProps<TResult> = {
  /** Opens the panel; omit when `open` is controlled by the caller. */
  trigger?: ReactNode
  open?: boolean
  onOpenChange?: (open: boolean) => void
  icon: LucideIcon
  title: string
  description?: string
  submitLabel: string
  isPending: boolean
  error?: string | null
  onSubmit: (form: FormData) => Promise<TResult>
  /** Runs after a successful submit closed the panel. */
  onSubmitted?: (result: TResult) => void
  onClose?: () => void
  /** Panel width: `default` 600px, `sm` 512px (create panel). */
  width?: "default" | "sm"
  /** Disables the primary action (e.g. an invalid required field). */
  submitDisabled?: boolean
  children: ReactNode
}

/**
 * Right-side panel for creates: a 44px bordered icon
 * tile + `text-lg font-medium` title, a scrollable body, and a footer on a top border with
 * Cancel (outline md) and the primary action (lg).
 */
export function SidePeekForm<TResult>({
  trigger,
  icon: Icon,
  title,
  description,
  submitLabel,
  isPending,
  error,
  onSubmit,
  onSubmitted,
  onClose,
  children,
  width = "default",
  submitDisabled,
  open: controlledOpen,
  onOpenChange,
}: SidePeekFormProps<TResult>) {
  const [uncontrolledOpen, setOpen] = useState(false)
  const open = controlledOpen ?? uncontrolledOpen
  const common = useMessages(commonMessages)

  function handleOpenChange(next: boolean) {
    setOpen(next)
    onOpenChange?.(next)
    if (!next) {
      onClose?.()
    }
  }

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    let result: TResult
    try {
      result = await onSubmit(new FormData(event.currentTarget))
    } catch {
      // The error is surfaced through the `error` prop.
      return
    }
    handleOpenChange(false)
    onSubmitted?.(result)
  }

  return (
    <Sheet open={open} onOpenChange={handleOpenChange}>
      {trigger ? <SheetTrigger asChild>{trigger}</SheetTrigger> : null}
      <SheetContent
        side="right"
        showCloseButton={false}
        className={
          width === "sm"
            ? "gap-0 p-0 data-[side=right]:w-full data-[side=right]:sm:max-w-[32rem]"
            : "gap-0 p-0 data-[side=right]:w-full data-[side=right]:sm:max-w-[37.5rem]"
        }
      >
        <form onSubmit={handleSubmit} className="flex h-full min-h-0 flex-col">
          <div className="flex items-center px-6 pt-6">
            <SheetTitle className="flex items-center gap-2 text-lg font-medium text-foreground">
              <IconTile size="sm" className="size-11 border-border shadow-none">
                <Icon />
              </IconTile>
              {title}
            </SheetTitle>
            {description ? (
              <SheetDescription className="sr-only">
                {description}
              </SheetDescription>
            ) : null}
            <SheetClose
              className="absolute top-5 right-5 rounded-xs opacity-70 focus-ring transition-opacity hover:opacity-100 [&_svg]:size-5 [&_svg]:stroke-[1.5]"
              aria-label={common.close}
            >
              <XIcon />
            </SheetClose>
          </div>

          {/* The sheet has p-6 + gap-4 and the body px-1, so content starts 28px in and
              16px under the title row. */}
          <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-7 pt-4">
            {error ? (
              <Alert variant="destructive">
                <CircleAlertIcon />
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            {children}
          </div>

          <div className="mt-6 flex justify-end gap-2 border-t p-4">
            <SheetClose asChild>
              <Button type="button" variant="outline">
                {common.cancel}
              </Button>
            </SheetClose>
            <Button type="submit" disabled={isPending || submitDisabled}>
              {isPending ? <Spinner /> : null}
              {submitLabel}
            </Button>
          </div>
        </form>
      </SheetContent>
    </Sheet>
  )
}
