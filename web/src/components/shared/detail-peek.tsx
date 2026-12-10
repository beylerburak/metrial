import type { LucideIcon } from "lucide-react"
import { XIcon } from "lucide-react"
import {
  createElement,
  isValidElement,
  type ReactElement,
  type ReactNode,
} from "react"

import { IconTile } from "@/components/shared/icon-tile"
import {
  Sheet,
  SheetClose,
  SheetContent,
  SheetDescription,
  SheetTitle,
} from "@/components/ui/sheet"
import { commonMessages, useMessages } from "@/i18n"

type DetailPeekProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** A lucide icon component, or a ready element (a technology logo). */
  icon: LucideIcon | ReactElement
  title: string
  description: string
  /** Buttons next to the title (e.g. refresh). */
  actions?: ReactNode
  children: ReactNode
}

/** Right-side panel without a form footer (history, logs): same frame as the create peeks. */
export function DetailPeek({
  open,
  onOpenChange,
  icon,
  title,
  description,
  actions,
  children,
}: DetailPeekProps) {
  const common = useMessages(commonMessages)
  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent
        side="right"
        showCloseButton={false}
        className="gap-0 p-0 data-[side=right]:w-full data-[side=right]:sm:max-w-[37.5rem]"
      >
        <div className="flex items-center gap-3 px-6 pt-6 pr-14">
          <IconTile size="sm">
            {isValidElement(icon) ? icon : createElement(icon as LucideIcon)}
          </IconTile>
          <div className="flex min-w-0 flex-1 flex-col">
            <SheetTitle className="truncate text-lg leading-6 font-semibold tracking-tight">
              {title}
            </SheetTitle>
            <SheetDescription className="text-sm text-secondary">
              {description}
            </SheetDescription>
          </div>
          {actions}
          <SheetClose
            className="absolute top-5 right-5 rounded-xs opacity-70 focus-ring transition-opacity hover:opacity-100 [&_svg]:size-5 [&_svg]:stroke-[1.5]"
            aria-label={common.close}
          >
            <XIcon />
          </SheetClose>
        </div>
        <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-6 pt-8 pb-6">
          {children}
        </div>
      </SheetContent>
    </Sheet>
  )
}
