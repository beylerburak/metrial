import {
  ArrowUpRightIcon,
  CircleAlertIcon,
  CircleXIcon,
  LayoutGridIcon,
  OctagonAlertIcon,
  PlusIcon,
} from "lucide-react"
import type { ReactNode } from "react"
import { Link, useLocation, useSearchParams } from "react-router"

import { SiteMark } from "@/components/shared/site-mark"
import {
  SidebarHoverControl,
  SidebarNavGroup,
  SidebarNavItem,
  SidebarNavRow,
  sidebarNavLinkClass,
  useSidebar,
} from "@/components/ui/sidebar"
import { Skeleton } from "@/components/ui/skeleton"
import { Spinner } from "@/components/ui/spinner"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { useIsOperator } from "@/features/auth"
import type { ProjectRow } from "@/features/subscriptions"
import { stripLocale, useLocalizedPath, useMessages } from "@/i18n"

import { useSidebarProjects } from "../hooks/use-sidebar-projects"
import { workspaceMessages } from "../messages"

type State = "deploying" | "failed" | "critical" | "warning" | "suspended"

/** The one thing worth knowing about a project right now; null when all is well. */
function projectState(p: ProjectRow): State | null {
  if (p.deployment_status === "queued" || p.deployment_status === "running") {
    return "deploying"
  }
  if (p.status !== "active") return "suspended"
  if (p.attention && p.attention.critical > 0) return "critical"
  if (p.deployment_status === "failed") return "failed"
  return p.attention && p.attention.warning > 0 ? "warning" : null
}

const STATE_ICONS: Record<State, ReactNode> = {
  deploying: <Spinner className="size-full" />,
  failed: <CircleXIcon className="size-full text-error" strokeWidth={1.75} />,
  critical: (
    <OctagonAlertIcon className="size-full text-error" strokeWidth={1.75} />
  ),
  warning: (
    <CircleAlertIcon
      className="size-full text-status-warning"
      strokeWidth={1.75}
    />
  ),
  // The dashed mark says it.
  suspended: null,
}

/**
 * The projects of the open view as sidebar rows, each with its live state (deploying, failed,
 * needs attention). Moving between projects keeps the open tab.
 */
export function ProjectNav() {
  const { nav, quick, projectNav: t } = useMessages(workspaceMessages)
  const { projects, openId, isPending } = useSidebarProjects()
  const isOperator = useIsOperator()
  const localize = useLocalizedPath()
  const { pathname } = useLocation()
  const { isMobile, setOpenMobile } = useSidebar()
  const close = () => isMobile && setOpenMobile(false)
  const create = localize("/projects?new=1")

  return (
    <SidebarNavGroup
      title={nav.subscriptions}
      action={
        isOperator ? (
          <Link
            to={create}
            aria-label={quick.newSubscription}
            title={quick.newSubscription}
            onClick={close}
            className="center size-5.5 rounded-md text-secondary focus-ring transition-colors hover:bg-gray-alpha-150 hover:text-foreground"
          >
            <PlusIcon aria-hidden className="size-3.5" strokeWidth={1.75} />
          </Link>
        ) : undefined
      }
    >
      {isPending
        ? [0, 1, 2].map((row) => (
            <li key={row} aria-hidden className="flex h-8 items-center px-1.5">
              <Skeleton className="size-5 rounded-md" />
            </li>
          ))
        : projects.map((project) => (
            <ProjectEntry
              key={project.id}
              project={project}
              active={project.id === openId}
              onNavigate={close}
            />
          ))}
      {!isPending && projects.length === 0 && isOperator ? (
        <PlainEntry
          to={create}
          icon={<PlusIcon aria-hidden size={18} strokeWidth={1.5} />}
          label={quick.newSubscription}
          onNavigate={close}
        />
      ) : null}
      <PlainEntry
        to={localize("/projects")}
        icon={<LayoutGridIcon aria-hidden size={18} strokeWidth={1.5} />}
        label={t.all}
        active={stripLocale(pathname) === "/projects"}
        onNavigate={close}
      />
    </SidebarNavGroup>
  )
}

function ProjectEntry({
  project: p,
  active,
  onNavigate,
}: {
  project: ProjectRow
  active: boolean
  onNavigate: () => void
}) {
  const { projectNav: t } = useMessages(workspaceMessages)
  const localize = useLocalizedPath()
  const { state: sidebar, isMobile } = useSidebar()
  const [search] = useSearchParams()
  const { pathname } = useLocation()
  const state = projectState(p)
  const tab = /^\/projects\/\d+\/?$/.test(stripLocale(pathname))
    ? search.get("tab")
    : null

  const link = (
    <Link
      to={localize(
        `/projects/${p.id}${tab ? `?tab=${encodeURIComponent(tab)}` : ""}`
      )}
      aria-current={active ? "page" : undefined}
      className={sidebarNavLinkClass}
      onClick={onNavigate}
    >
      <SidebarNavRow
        active={active}
        icon={
          <SiteMark
            domain={p.domain}
            dimmed={p.status !== "active"}
            tinted
            className="size-5 rounded-md text-[0.6875rem] font-semibold"
          />
        }
        label={
          <span className={state ? "block truncate pr-5" : undefined}>
            {p.domain}
          </span>
        }
      />
      {state ? <span className="sr-only">{t.states[state]}</span> : null}
      {state && STATE_ICONS[state] ? (
        // On the mark's corner on the rail, at the row's end when it is open.
        <span
          aria-hidden
          className="pointer-events-none absolute right-0 bottom-0 size-3.5 rounded-full bg-gray-50 transition-opacity group-aria-expanded/sidebar:top-2 group-aria-expanded/sidebar:right-2 group-aria-expanded/sidebar:bottom-auto group-aria-expanded/sidebar:size-4 group-aria-expanded/sidebar:bg-transparent [@media(hover:hover)]:group-aria-expanded/sidebar:group-hover/navitem:opacity-0"
        >
          {STATE_ICONS[state]}
        </span>
      ) : null}
    </Link>
  )

  return (
    <SidebarNavItem
      control={
        <SidebarHoverControl asChild className="[@media(hover:none)]:hidden">
          <a
            // The web server sends it on to https once there is a certificate.
            href={`http://${p.domain}`}
            target="_blank"
            rel="noopener noreferrer"
            aria-label={t.visit(p.domain)}
            title={t.visit(p.domain)}
          >
            <ArrowUpRightIcon aria-hidden strokeWidth={1.5} />
          </a>
        </SidebarHoverControl>
      }
    >
      {sidebar === "collapsed" && !isMobile ? (
        <Tooltip>
          <TooltipTrigger asChild>{link}</TooltipTrigger>
          <TooltipContent side="right">
            <span className="flex flex-col">
              {p.domain}
              {state ? (
                <span className="opacity-70">{t.states[state]}</span>
              ) : null}
            </span>
          </TooltipContent>
        </Tooltip>
      ) : (
        link
      )}
    </SidebarNavItem>
  )
}

function PlainEntry({
  to,
  icon,
  label,
  active = false,
  onNavigate,
}: {
  to: string
  icon: ReactNode
  label: string
  active?: boolean
  onNavigate: () => void
}) {
  const { state, isMobile } = useSidebar()
  const link = (
    <Link
      to={to}
      aria-current={active ? "page" : undefined}
      className={sidebarNavLinkClass}
      onClick={onNavigate}
    >
      <SidebarNavRow icon={icon} label={label} active={active} />
    </Link>
  )
  return (
    <SidebarNavItem>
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
