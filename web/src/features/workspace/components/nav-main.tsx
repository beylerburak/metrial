import { ArrowUpRightIcon, PlusIcon } from "lucide-react"
import { Link, NavLink, useLocation } from "react-router"

import {
  SidebarHoverControl,
  SidebarNav,
  SidebarNavGroup,
  SidebarNavItem,
  SidebarNavRow,
  sidebarNavLinkClass,
  useSidebar,
} from "@/components/ui/sidebar"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { useRole } from "@/features/auth"
import { stripLocale, useLocalizedPath, useMessages } from "@/i18n"

import type { NavItem, NavSection } from "../config/navigation"
import { quickActions } from "../config/quick-actions"
import { workspaceMessages } from "../messages"
import { ProjectNav } from "./project-nav"

function isActive(item: NavItem, pathname: string) {
  const path = stripLocale(pathname)
  return item.exact || item.path === "/"
    ? path === item.path
    : path.startsWith(item.path)
}

/** Lucide icons at nav size: 18px, 1.5 stroke. */
function NavIcon({ item }: { item: NavItem }) {
  return (
    <item.icon aria-hidden className="shrink-0" size={18} strokeWidth={1.5} />
  )
}

function CreateControl({ item }: { item: NavItem }) {
  const { quick } = useMessages(workspaceMessages)
  const localize = useLocalizedPath()
  const { isMobile, setOpenMobile } = useSidebar()
  const role = useRole()
  const action = quickActions.find((entry) => entry.key === item.create)
  if (!action || !role || !action.roles.includes(role)) return null
  return (
    <SidebarHoverControl asChild>
      <Link
        to={localize(action.path)}
        aria-label={quick[action.key]}
        onClick={() => isMobile && setOpenMobile(false)}
      >
        <PlusIcon aria-hidden strokeWidth={1.5} />
      </Link>
    </SidebarHoverControl>
  )
}

function NavEntry({ item }: { item: NavItem }) {
  const { pathname } = useLocation()
  const { nav } = useMessages(workspaceMessages)
  const localize = useLocalizedPath()
  const { state, isMobile, setOpenMobile } = useSidebar()
  const label = nav[item.key]
  const row = (
    <SidebarNavRow
      icon={<NavIcon item={item} />}
      label={label}
      active={!item.external && isActive(item, pathname)}
    />
  )

  const link = item.external ? (
    <a
      href={item.path}
      target="_blank"
      rel="noopener noreferrer"
      className={sidebarNavLinkClass}
    >
      {row}
    </a>
  ) : (
    <NavLink
      to={localize(item.path)}
      end={item.exact || item.path === "/"}
      className={sidebarNavLinkClass}
      onClick={() => isMobile && setOpenMobile(false)}
    >
      {row}
    </NavLink>
  )

  const control = item.external ? (
    <SidebarHoverControl kind="passive">
      <ArrowUpRightIcon aria-hidden strokeWidth={1.5} />
    </SidebarHoverControl>
  ) : item.create ? (
    <CreateControl item={item} />
  ) : null

  return (
    <SidebarNavItem control={control}>
      {state === "collapsed" && !isMobile ? (
        <Tooltip>
          <TooltipTrigger asChild>{link}</TooltipTrigger>
          <TooltipContent side="right">{label}</TooltipContent>
        </Tooltip>
      ) : (
        link
      )}
    </SidebarNavItem>
  )
}

/** The scrolling part of the sidebar: the main places, then the projects. */
export function NavMain({ sections }: { sections: NavSection[] }) {
  const { sidebar } = useMessages(workspaceMessages)

  return (
    <SidebarNav aria-label={sidebar.title}>
      {sections.map((section) =>
        section.place === "projects" ? (
          <ProjectNav key="projects" />
        ) : section.place === "main" ? (
          <SidebarNavGroup key="main">
            {section.items.map((item) => (
              <NavEntry key={item.key} item={item} />
            ))}
          </SidebarNavGroup>
        ) : null
      )}
    </SidebarNav>
  )
}

/** The places that stay at the bottom of the sidebar. */
export function NavFooter({ sections }: { sections: NavSection[] }) {
  const items = sections
    .filter((section) => section.place === "footer")
    .flatMap((section) => section.items)
  if (items.length === 0) return null
  return (
    <ul className="mb-1 stack gap-1">
      {items.map((item) => (
        <NavEntry key={item.key} item={item} />
      ))}
    </ul>
  )
}
