import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarHeader,
} from "@/components/ui/sidebar"
import { useIsAdmin, useIsOperator, useRole } from "@/features/auth"
import { usePanelView } from "@/features/panel-view"
import { useMessages } from "@/i18n"

import { navigationFor } from "../config/navigation"
import { workspaceMessages } from "../messages"
import { NavFooter, NavMain } from "./nav-main"
import { StarRow } from "./star-row"
import { UserMenu } from "./user-menu"
import { ViewSwitcher } from "./view-switcher"
import { WorkspaceBrand } from "./workspace-brand"

/**
 * App sidebar: logo row, view switcher (admins and staff), the nav with the
 * projects, and at the bottom what stays put: server settings and the account row (the platform
 * switcher slot).
 */
export function AppSidebar() {
  const { sidebar } = useMessages(workspaceMessages)
  const role = useRole()
  const isAdmin = useIsAdmin()
  const isOperator = useIsOperator()
  const { view } = usePanelView()

  const sections = navigationFor(role, view)

  return (
    <Sidebar
      mobileTitle={sidebar.title}
      mobileDescription={sidebar.description}
      resizeLabel={sidebar.resize}
    >
      <SidebarHeader>
        <WorkspaceBrand />
      </SidebarHeader>
      {isOperator ? (
        <div className="relative z-20 px-3 pt-1.5 pb-2.5">
          <ViewSwitcher />
        </div>
      ) : null}
      <SidebarContent>
        <NavMain sections={sections} />
      </SidebarContent>
      <SidebarFooter>
        <div className="relative z-20 w-full">
          {isAdmin ? <StarRow /> : null}
          <NavFooter sections={sections} />
          <UserMenu />
        </div>
      </SidebarFooter>
    </Sidebar>
  )
}
