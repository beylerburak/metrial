import { LayersIcon, UserRoundIcon } from "lucide-react"
import { useLocation, useNavigate } from "react-router"

import { useSidebar } from "@/components/ui/sidebar"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import {
  isCustomersPath,
  usePanelView,
  type PanelView,
} from "@/features/panel-view"
import { useSubscriptions } from "@/features/subscriptions"
import { useLocalizedPath, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { useOpenProjectId } from "../hooks/use-sidebar-projects"
import { workspaceMessages } from "../messages"

const VIEWS = [
  { value: "own", icon: UserRoundIcon },
  { value: "customers", icon: LayersIcon },
] as const satisfies { value: PanelView; icon: unknown }[]

/**
 * Two segments under the logo with a sliding thumb: the own projects, or everything with
 * customers and plans. On the rail the same switch stands upright. It only changes what is shown.
 */
export function ViewSwitcher() {
  const { views: t } = useMessages(workspaceMessages)
  const { view, setView } = usePanelView()
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const localize = useLocalizedPath()
  const { state, isMobile } = useSidebar()
  const openId = useOpenProjectId()
  const projects = useSubscriptions().data
  const rail = state === "collapsed" && !isMobile

  function choose(next: PanelView) {
    setView(next)
    // The open page belongs to the other view only.
    const foreign =
      isCustomersPath(pathname) ||
      projects?.some((p) => p.id === openId && p.customer_id !== null)
    if (next === "own" && foreign) void navigate(localize("/projects"))
  }

  return (
    <ToggleGroup
      type="single"
      // Any non-zero spacing: 0 is the joined-button layout with its own radii.
      spacing={1}
      orientation={rail ? "vertical" : "horizontal"}
      aria-label={t.label}
      value={view}
      // Radix reports "" when the active segment is clicked again.
      onValueChange={(next) => next && choose(next as PanelView)}
      className={cn(
        "@container relative flex w-[calc(var(--app-sidebar-width)-1.5625rem)]! gap-0 rounded-[10px] bg-gray-alpha-100 p-0.5",
        rail ? "flex-col" : "h-8 flex-row"
      )}
    >
      <span
        aria-hidden
        className={cn(
          "absolute top-0.5 left-0.5 rounded-lg bg-background shadow-natural-xs ring-1 ring-gray-alpha-150 transition-transform duration-200 ease-out motion-reduce:transition-none",
          rail ? "size-7" : "h-7 w-[calc(50%-2px)]",
          view === "customers" &&
            (rail ? "translate-y-full" : "translate-x-full")
        )}
      />
      {VIEWS.map(({ value, icon: Icon }) => (
        // The phone sheet focuses the switch on open, which would pop the hint up.
        <Tooltip key={value} open={isMobile ? false : undefined}>
          <TooltipTrigger asChild>
            {/* The span keeps the tooltip's data-state off the toggle, which styles its own. */}
            <span
              className={cn("relative flex", rail ? "size-7" : "h-7 flex-1")}
            >
              <ToggleGroupItem
                value={value}
                aria-label={t.names[value]}
                className="h-full w-full min-w-0 gap-1.5 rounded-lg border-0 bg-transparent! px-1.5 text-xm font-medium text-secondary shadow-none focus-ring transition-colors hover:text-foreground data-[state=on]:text-foreground"
              >
                <Icon
                  aria-hidden
                  strokeWidth={1.5}
                  className={cn("size-4", !rail && "hidden @[12.5rem]:block")}
                />
                {rail ? null : (
                  <span className="truncate">{t.names[value]}</span>
                )}
              </ToggleGroupItem>
            </span>
          </TooltipTrigger>
          <TooltipContent side={rail ? "right" : "bottom"}>
            {rail ? `${t.names[value]}: ` : ""}
            {t.descriptions[value]}
          </TooltipContent>
        </Tooltip>
      ))}
    </ToggleGroup>
  )
}
