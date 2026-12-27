import {
  CheckIcon,
  ChevronsUpDownIcon,
  LayersIcon,
  UsersRoundIcon,
} from "lucide-react"
import { useLocation, useNavigate } from "react-router"

import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import {
  SidebarNavRow,
  sidebarNavLinkClass,
  useSidebar,
} from "@/components/ui/sidebar"
import { useCustomers } from "@/features/customers"
import {
  isCustomersPath,
  usePanelView,
  type PanelView,
} from "@/features/panel-view"
import { useSubscriptions } from "@/features/subscriptions"
import { useLocalizedPath, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { workspaceMessages } from "../messages"

const VIEWS = [
  { value: "own", icon: LayersIcon },
  { value: "customers", icon: UsersRoundIcon },
] as const satisfies { value: PanelView; icon: unknown }[]

/**
 * Switches the panel between the own projects and the customers, like a workspace switcher, on
 * the row under the logo. It only changes what is shown; nothing moves or changes on the server.
 */
export function ViewSwitcher() {
  const { views: t } = useMessages(workspaceMessages)
  const { view, setView } = usePanelView()
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const localize = useLocalizedPath()
  const { isMobile, setOpenMobile } = useSidebar()
  const projects = useSubscriptions().data
  const customers = useCustomers().data
  const current = VIEWS.find((v) => v.value === view) ?? VIEWS[0]

  const counts: Record<PanelView, string | null> = {
    own: projects
      ? t.projects(projects.filter((p) => p.customer_id === null).length)
      : null,
    customers:
      projects && customers
        ? `${t.customers(customers.length)} · ${t.projects(projects.length)}`
        : null,
  }

  function choose(next: PanelView) {
    setView(next)
    // The open page does not exist in the own view.
    if (next === "own" && isCustomersPath(pathname)) {
      void navigate(localize("/projects"))
    }
    if (isMobile) setOpenMobile(false)
  }

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        aria-label={`${t.label}: ${t.names[view]}`}
        className={cn(
          sidebarNavLinkClass,
          "rounded-[10px] text-left ring-1 ring-gray-alpha-150 ring-inset hover:bg-gray-alpha-100 data-[state=open]:bg-gray-alpha-100"
        )}
      >
        <SidebarNavRow
          icon={
            <current.icon
              aria-hidden
              size={18}
              strokeWidth={1.5}
              className="shrink-0 text-foreground"
            />
          }
          label={<span className="text-foreground">{t.names[view]}</span>}
        />
        <ChevronsUpDownIcon
          aria-hidden
          strokeWidth={1.5}
          className="pointer-events-none absolute top-2 right-2 size-4 text-subtle opacity-0 transition-opacity duration-150 group-aria-expanded/sidebar:opacity-100"
        />
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="start"
        sideOffset={6}
        className="w-72 rounded-xl p-1"
      >
        {VIEWS.map(({ value, icon: Icon }) => (
          <DropdownMenuItem
            key={value}
            className="items-start gap-2.5 rounded-lg px-3 py-2"
            aria-current={value === view ? "true" : undefined}
            onSelect={() => choose(value)}
          >
            <Icon className="mt-0.5" strokeWidth={1.5} />
            <span className="flex min-w-0 flex-1 flex-col">
              <span className="text-sm font-medium">{t.names[value]}</span>
              <span className="text-[13px] leading-[18px] text-secondary">
                {t.descriptions[value]}
              </span>
              {counts[value] ? (
                <span className="text-[13px] leading-[18px] text-subtle tabular-nums">
                  {counts[value]}
                </span>
              ) : null}
            </span>
            {value === view ? (
              <CheckIcon className="mt-0.5 text-muted-foreground" />
            ) : null}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
