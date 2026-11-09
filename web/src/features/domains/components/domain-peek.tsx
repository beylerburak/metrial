import type { LucideIcon } from "lucide-react"
import { XIcon } from "lucide-react"
import type { ReactNode } from "react"

import { IconTile } from "@/components/shared/icon-tile"
import {
  Sheet,
  SheetClose,
  SheetContent,
  SheetDescription,
  SheetTitle,
} from "@/components/ui/sheet"
import { commonMessages, useMessages } from "@/i18n"

type DomainPeekProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  icon: LucideIcon
  title: string
  description: string
  children: ReactNode
}

/** Right-side panel for one domain (DNS, SSL): same frame as the create peeks, no footer. */
export function DomainPeek({
  open,
  onOpenChange,
  icon: Icon,
  title,
  description,
  children,
}: DomainPeekProps) {
  const common = useMessages(commonMessages)
  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent
        side="right"
        showCloseButton={false}
        className="gap-0 border-gray-alpha-150 bg-background p-0 shadow-lg data-[side=right]:w-full data-[side=right]:sm:max-w-[37.5rem]"
      >
        <div className="flex items-center gap-3 px-6 pt-6">
          <IconTile size="sm">
            <Icon />
          </IconTile>
          <div className="flex min-w-0 flex-col">
            <SheetTitle className="truncate text-lg leading-[1.625rem] font-medium tracking-[-0.045px]">
              {title}
            </SheetTitle>
            <SheetDescription className="text-sm text-secondary">
              {description}
            </SheetDescription>
          </div>
          <SheetClose
            className="absolute top-5 right-5 rounded-xs opacity-70 outline-ring transition-opacity hover:opacity-100 kbd:focus-visible:ring-2 [&_svg]:size-[1.125rem]"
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
