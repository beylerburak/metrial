import {
  ActivityIcon,
  ArchiveIcon,
  BoxesIcon,
  ChevronDownIcon,
  ClockIcon,
  CodeXmlIcon,
  DatabaseIcon,
  GitBranchIcon,
  GlobeIcon,
  LayoutDashboardIcon,
  MailIcon,
  TerminalIcon,
  VariableIcon,
  type LucideIcon,
} from "lucide-react"
import type { ReactNode } from "react"

import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { accessMessages } from "@/features/access"
import { backupsMessages } from "@/features/backups"
import { cronMessages } from "@/features/cron"
import { databasesMessages } from "@/features/databases"
import { domainsMessages } from "@/features/domains"
import { gitDeployMessages } from "@/features/git-deploy"
import { mailMessages } from "@/features/mail"
import { observabilityMessages } from "@/features/observability"
import { phpMessages } from "@/features/php"
import { useFittingItems } from "@/hooks/use-fitting-items"
import { useMessages } from "@/i18n"

import { isOwn, type RecordTab } from "../lib/record-tabs"
import { subscriptionsMessages } from "../messages"
import type { SubscriptionDetail } from "../types"

const ICONS: Record<RecordTab, LucideIcon> = {
  overview: LayoutDashboardIcon,
  domains: GlobeIcon,
  deploy: GitBranchIcon,
  services: BoxesIcon,
  env: VariableIcon,
  php: CodeXmlIcon,
  databases: DatabaseIcon,
  backups: ArchiveIcon,
  mail: MailIcon,
  cron: ClockIcon,
  terminal: TerminalIcon,
  observability: ActivityIcon,
}

/** Tab names, each from the feature that owns the tab. */
function useTabLabels(own: boolean): Record<RecordTab, string> {
  const { tabs } = useMessages(domainsMessages)
  const project = useMessages(subscriptionsMessages).detail.tabs
  const git = useMessages(gitDeployMessages)
  return {
    overview: tabs.overview,
    domains: tabs.domains,
    deploy: own ? project.deployments : git.tab,
    services: project.services,
    env: project.env,
    php: useMessages(phpMessages).tab,
    databases: useMessages(databasesMessages).tab,
    backups: useMessages(backupsMessages).title,
    mail: useMessages(mailMessages).tab,
    cron: useMessages(cronMessages).tab,
    terminal: useMessages(accessMessages).tab,
    observability: useMessages(observabilityMessages).title,
  }
}

/** As wide as a tab: the active one's outlined pill counts, so nothing moves on a switch. */
const TAB_WIDTH =
  "inline-flex shrink-0 items-center gap-2 text-sm font-medium whitespace-nowrap lg:border lg:border-transparent lg:px-2.5"
/** `gap-1.5` of the tab list. */
const TAB_GAP = 6

/**
 * The page's tabs, with an optional control at the end ("Add Feature"). The row never scrolls:
 * tabs that don't fit are in its "More" menu, and the open tab is always in the row.
 */
export function RecordTabRow({
  record,
  tabs,
  value,
  onValueChange,
  trailing,
}: {
  record: SubscriptionDetail
  tabs: RecordTab[]
  value: RecordTab
  onValueChange: (tab: string) => void
  trailing?: ReactNode
}) {
  const labels = useTabLabels(isOwn(record))
  const { more } = useMessages(subscriptionsMessages).detail.tabs
  const { row, ruler, shown, hidden } = useFittingItems(tabs, value, TAB_GAP)

  return (
    <div className="flex items-center gap-2">
      <div ref={row} className="relative flex min-w-0 flex-1 gap-1.5">
        <div
          aria-hidden
          className="pointer-events-none invisible absolute inset-0 overflow-hidden"
        >
          <div ref={ruler} className="flex w-max">
            {tabs.map((tab) => (
              <span key={tab} className={TAB_WIDTH}>
                <span className="size-[18px]" />
                {labels[tab]}
              </span>
            ))}
            <span className={TAB_WIDTH}>
              {more}
              <span className="size-4" />
            </span>
          </div>
        </div>
        <Tabs value={value} onValueChange={onValueChange} className="min-w-0">
          <TabsList variant="underlined">
            {shown.map((tab) => {
              const Icon = ICONS[tab]
              return (
                <TabsTrigger key={tab} value={tab}>
                  <Icon className="size-[18px]" strokeWidth={1.5} />
                  {labels[tab]}
                </TabsTrigger>
              )
            })}
          </TabsList>
        </Tabs>
        {hidden.length > 0 ? (
          <DropdownMenu>
            <DropdownMenuTrigger className="group/more inline-flex h-11 shrink-0 items-center rounded-lg pt-0.5 text-sm font-medium whitespace-nowrap text-secondary focus-ring transition-colors hover:text-foreground data-[state=open]:text-foreground lg:pb-1.5">
              <span className="inline-flex items-center gap-2 rounded-[10px] border border-transparent transition-colors lg:px-2.5 lg:py-1 lg:group-hover/more:bg-gray-alpha-50">
                {more}
                <ChevronDownIcon className="size-4" strokeWidth={1.5} />
              </span>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              {hidden.map((tab) => {
                const Icon = ICONS[tab]
                return (
                  <DropdownMenuItem
                    key={tab}
                    onSelect={() => onValueChange(tab)}
                  >
                    <Icon strokeWidth={1.5} />
                    {labels[tab]}
                  </DropdownMenuItem>
                )
              })}
            </DropdownMenuContent>
          </DropdownMenu>
        ) : null}
      </div>
      {trailing}
    </div>
  )
}
