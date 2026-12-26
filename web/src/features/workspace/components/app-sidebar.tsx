import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarHeader,
} from "@/components/ui/sidebar"
import { useIsAdmin, useRole } from "@/features/auth"
import { useMessages } from "@/i18n"

import { navigationFor } from "../config/navigation"
import { workspaceMessages } from "../messages"
import { NavMain } from "./nav-main"
import { StarRow } from "./star-row"
import { UserMenu } from "./user-menu"
import { WorkspaceBrand } from "./workspace-brand"

/**
 * App sidebar: logo row, grouped nav, account row at the bottom (the platform
 * switcher slot).
 */
export function AppSidebar() {
  const { sidebar } = useMessages(workspaceMessages)
  const role = useRole()
  const isAdmin = useIsAdmin()

  return (
    <Sidebar
      mobileTitle={sidebar.title}
      mobileDescription={sidebar.description}
      resizeLabel={sidebar.resize}
    >
      <SidebarHeader>
        <WorkspaceBrand />
      </SidebarHeader>
      <SidebarContent>
        <NavMain sections={navigationFor(role)} />
      </SidebarContent>
      <SidebarFooter>
        <div className="relative z-20 w-full">
          {isAdmin ? <StarRow /> : null}
          <UserMenu />
        </div>
      </SidebarFooter>
    </Sidebar>
  )
}
