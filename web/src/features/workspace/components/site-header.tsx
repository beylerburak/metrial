import { SidebarTrigger } from "@/components/ui/sidebar"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { useIsAdmin, useIsOperator } from "@/features/auth"
import { useMessages } from "@/i18n"

import { workspaceMessages } from "../messages"
import { HeaderBreadcrumb } from "./header-breadcrumb"
import { HeaderSearch } from "./header-search"
import { HelpMenu } from "./help-menu"
import { NotificationsButton } from "./notifications-button"
import { StatusPill } from "./status-pill"
import { UpdateButton } from "./update-button"

/**
 * App header: 50px, frosted background, three-column grid. Left: sidebar toggle and
 * breadcrumb; centre: empty; right: outline tool buttons.
 */
export function SiteHeader() {
  const isAdmin = useIsAdmin()
  const isOperator = useIsOperator()
  const { header } = useMessages(workspaceMessages)

  return (
    <header className="h-(--app-header-height) border-b">
      <div className="grid h-(--app-header-height) w-full grid-cols-[1fr_minmax(0,auto)_1fr] items-center gap-2 border-b bg-background/90 px-2.5 backdrop-blur-[8px]">
        <div className="hstack min-w-0 items-center gap-2">
          <Tooltip>
            <TooltipTrigger asChild>
              <SidebarTrigger
                label={header.toggleSidebar}
                aria-keyshortcuts="Meta+B Control+B"
              />
            </TooltipTrigger>
            <TooltipContent>{header.toggleSidebar}</TooltipContent>
          </Tooltip>
          <HeaderBreadcrumb />
        </div>
        <div />
        <div className="hstack justify-end">
          <div className="hstack items-center gap-2">
            {isAdmin ? <UpdateButton /> : null}
            <div className="hidden gap-2 sm:contents">
              {isOperator ? <StatusPill /> : null}
              <HeaderSearch />
              <HelpMenu />
            </div>
            {isAdmin ? <NotificationsButton /> : null}
          </div>
        </div>
      </div>
    </header>
  )
}
