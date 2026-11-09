import type { LucideIcon } from "lucide-react"
import { MoreHorizontalIcon } from "lucide-react"
import { Fragment } from "react"

import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { commonMessages, useMessages } from "@/i18n"

export type RowAction = {
  label: string
  icon: LucideIcon
  onSelect: () => void
  destructive?: boolean
  disabled?: boolean
}

/** "..." button at the end of a table row; destructive items go last, after a separator. */
export function RowActionsMenu({
  actions,
  label,
}: {
  actions: RowAction[]
  /** Accessible name, e.g. "Actions for example.com". */
  label?: string
}) {
  const common = useMessages(commonMessages)
  const regular = actions.filter((a) => !a.destructive)
  const destructive = actions.filter((a) => a.destructive)

  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        <Button
          variant="ghost"
          size="icon"
          aria-label={label ?? common.rowActions}
          className="rounded-[10px] text-secondary hover:text-foreground data-[state=open]:text-foreground"
        >
          <MoreHorizontalIcon className="size-[18px]" strokeWidth={1.5} />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="min-w-40">
        {[regular, destructive]
          .filter((group) => group.length > 0)
          .map((group, i) => (
            <Fragment key={i}>
              {i > 0 ? <DropdownMenuSeparator /> : null}
              {group.map((action) => (
                <DropdownMenuItem
                  key={action.label}
                  variant={action.destructive ? "destructive" : "default"}
                  disabled={action.disabled}
                  onSelect={action.onSelect}
                >
                  <action.icon />
                  {action.label}
                </DropdownMenuItem>
              ))}
            </Fragment>
          ))}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
