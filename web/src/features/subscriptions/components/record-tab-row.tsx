import {
  ActivityIcon,
  ArchiveIcon,
  BoxesIcon,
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

/** The page's tabs, with an optional control after the last one ("Add Feature"). */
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
  return (
    <div className="flex items-center gap-2">
      <Tabs
        value={value}
        onValueChange={onValueChange}
        className="min-w-0 flex-1"
      >
        <TabsList variant="underlined">
          {tabs.map((tab) => {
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
      {trailing}
    </div>
  )
}
