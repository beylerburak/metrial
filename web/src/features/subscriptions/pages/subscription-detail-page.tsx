import { Observability, observabilityMessages } from "@/features/observability"
import { AccessSection, accessMessages } from "@/features/access"
import {
  ActivityIcon,
  ArchiveIcon,
  ClockIcon,
  DatabaseIcon,
  GitBranchIcon,
  GlobeIcon,
  LayoutDashboardIcon,
  MailIcon,
  CodeXmlIcon,
  TerminalIcon,
} from "lucide-react"
import { useState } from "react"
import { useParams, useSearchParams } from "react-router"

import {
  TrustedNotice,
  useIsOperator,
  useTrustedReadOnly,
} from "@/features/auth"
import { SubscriptionActivitySection } from "@/features/activity"
import {
  BackupsSection,
  ScheduleForm,
  backupsMessages,
} from "@/features/backups"
import { CronSection, cronMessages } from "@/features/cron"
import { DomainsSection, domainsMessages } from "@/features/domains"
import {
  SubscriptionDatabasesSection,
  databasesMessages,
} from "@/features/databases"
import {
  SharedEnvCard,
  SubscriptionGitSection,
  gitDeployMessages,
} from "@/features/git-deploy"
import { MailSection, mailMessages } from "@/features/mail"
import { SiteMapSection } from "@/features/site-map"
import { StacksSection } from "@/features/stacks"
import { PhpSection, phpMessages } from "@/features/php"
import { Page } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { Button } from "@/components/ui/button"
import { usePlainHotkey } from "@/hooks/use-plain-hotkey"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { useMessages } from "@/i18n"

import { SubscriptionContainerTier } from "../components/subscription-container-tier"
import { EditSubscriptionPeek } from "../components/edit-subscription-peek"
import { ProjectLimits } from "../components/project-limits"
import { SubscriptionActions } from "../components/subscription-actions"
import { SubscriptionHealthSection } from "../components/subscription-health"
import { SubscriptionHosting } from "../components/subscription-hosting"
import { SubscriptionMeta } from "../components/subscription-meta"
import { SubscriptionStatusBadge } from "../components/subscription-status-badge"
import { TermNotice } from "../components/term-notice"
import { VisitSiteButton } from "../components/visit-site-button"
import { useSubscription } from "../hooks/use-subscription"
import { subscriptionsMessages } from "../messages"

const TABS = [
  "overview",
  "domains",
  "deploy",
  "php",
  "databases",
  "backups",
  "mail",
  "cron",
  "terminal",
  "observability",
] as const

export function SubscriptionDetailPage() {
  const { id } = useParams<{ id: string }>()
  // A non-numeric id asks for a record that cannot exist and ends up as a 404.
  const query = useSubscription(Number(id) || 0)
  const t = useMessages(subscriptionsMessages)
  const subscription = query.data
  const isOperator = useIsOperator()
  const readOnly = useTrustedReadOnly(subscription?.container_tier_effective)
  const { tabs } = useMessages(domainsMessages)
  const obs = useMessages(observabilityMessages)
  const access = useMessages(accessMessages)
  const backups = useMessages(backupsMessages)
  const cron = useMessages(cronMessages)
  const mail = useMessages(mailMessages)
  const php = useMessages(phpMessages)
  const git = useMessages(gitDeployMessages)
  const databases = useMessages(databasesMessages)
  const [search, setSearch] = useSearchParams()
  // Back from Google (`?oauth=`): the Backups tab completes the connection.
  const tab = search.has("oauth")
    ? "backups"
    : (TABS.find((t) => t === search.get("tab")) ?? "overview")
  const [editing, setEditing] = useState(false)
  const openTab = (next: string) =>
    setSearch(next === "overview" ? {} : { tab: next }, { replace: true })
  // `1`..`9` open the n-th tab; every tab is visible to every role that reaches this page.
  usePlainHotkey(["1", "2", "3", "4", "5", "6", "7", "8", "9"], (event) => {
    const next = TABS[Number(event.key) - 1]
    if (!subscription || !next) return false
    openTab(next)
  })
  const icon = { className: "size-[18px]", strokeWidth: 1.5 }

  return (
    <Page
      title={subscription ? subscription.domain : t.detail.title}
      crumb={subscription?.domain ?? t.detail.title}
      badges={
        subscription ? (
          <SubscriptionStatusBadge subscription={subscription} />
        ) : undefined
      }
      description={
        subscription ? (
          <SubscriptionMeta subscription={subscription} />
        ) : undefined
      }
      actions={
        subscription ? (
          <>
            <VisitSiteButton subscription={subscription} />
            {isOperator && !readOnly ? (
              <SubscriptionActions
                subscription={subscription}
                onEdit={() => setEditing(true)}
              />
            ) : null}
          </>
        ) : null
      }
      tabs={
        subscription ? (
          <Tabs value={tab} onValueChange={openTab}>
            <TabsList variant="underlined">
              <TabsTrigger value="overview">
                <LayoutDashboardIcon {...icon} />
                {tabs.overview}
              </TabsTrigger>
              <TabsTrigger value="domains">
                <GlobeIcon {...icon} />
                {tabs.domains}
              </TabsTrigger>
              <TabsTrigger value="deploy">
                <GitBranchIcon {...icon} />
                {git.tab}
              </TabsTrigger>
              <TabsTrigger value="php">
                <CodeXmlIcon {...icon} />
                {php.tab}
              </TabsTrigger>
              <TabsTrigger value="databases">
                <DatabaseIcon {...icon} />
                {databases.tab}
              </TabsTrigger>
              <TabsTrigger value="backups">
                <ArchiveIcon {...icon} />
                {backups.title}
              </TabsTrigger>
              <TabsTrigger value="mail">
                <MailIcon {...icon} />
                {mail.tab}
              </TabsTrigger>
              <TabsTrigger value="cron">
                <ClockIcon {...icon} />
                {cron.tab}
              </TabsTrigger>
              <TabsTrigger value="terminal">
                <TerminalIcon {...icon} />
                {access.tab}
              </TabsTrigger>
              <TabsTrigger value="observability">
                <ActivityIcon {...icon} />
                {obs.title}
              </TabsTrigger>
            </TabsList>
          </Tabs>
        ) : undefined
      }
    >
      {readOnly ? <TrustedNotice /> : null}
      <QueryBoundary query={query} skeleton="detail">
        {(subscription) => {
          const suspended = subscription.status === "suspended"
          const home = subscription.docroot.replace(/\/httpdocs$/, "")
          const content = () => {
            switch (tab) {
              case "overview":
                return (
                  <>
                    <TermNotice
                      subscription={subscription}
                      action={
                        isOperator && !readOnly ? (
                          <Button
                            variant="outline"
                            size="sm"
                            onClick={() => setEditing(true)}
                          >
                            {t.detail.renew}
                          </Button>
                        ) : undefined
                      }
                    />
                    <SubscriptionHealthSection subscription={subscription} />
                    <SiteMapSection
                      subscriptionId={subscription.id}
                      home={home}
                      suspended={suspended}
                    />
                    <ProjectLimits
                      subscription={subscription}
                      readOnly={readOnly}
                    />
                    <SubscriptionHosting subscription={subscription} />
                    <SubscriptionContainerTier subscription={subscription} />
                    <SubscriptionActivitySection
                      subscriptionId={subscription.id}
                    />
                  </>
                )
              case "domains":
                return (
                  <>
                    <DomainsSection
                      subscriptionId={subscription.id}
                      maxDomains={subscription.plan.max_domains}
                      home={home}
                      suspended={suspended}
                    />
                    <StacksSection subscriptionId={subscription.id} />
                  </>
                )
              case "deploy":
                return (
                  <>
                    <SubscriptionGitSection
                      subscriptionId={subscription.id}
                      suspended={suspended}
                      onOpenSite={(domainId) =>
                        setSearch(
                          { tab: "domains", git: String(domainId) },
                          { replace: true }
                        )
                      }
                      onOpenDomains={() => openTab("domains")}
                    />
                    <SharedEnvCard subscriptionId={subscription.id} />
                  </>
                )
              case "php":
                return (
                  <PhpSection
                    subscriptionId={subscription.id}
                    suspended={suspended}
                  />
                )
              case "databases":
                return (
                  <SubscriptionDatabasesSection
                    subscriptionId={subscription.id}
                    sysUser={subscription.sys_user}
                    maxDatabases={subscription.plan.max_databases}
                  />
                )
              case "observability":
                return <Observability subscriptionId={subscription.id} />
              case "backups":
                return (
                  <>
                    <BackupsSection subscriptionId={subscription.id} />
                    <ScheduleForm scope={subscription.id} />
                  </>
                )
              case "mail":
                return <MailSection subscriptionId={subscription.id} />
              case "cron":
                return (
                  <CronSection
                    subscriptionId={subscription.id}
                    suspended={suspended}
                  />
                )
              case "terminal":
                return <AccessSection id={subscription.id} />
            }
          }
          // Disables every control of the tab at once; links stay.
          return readOnly ? (
            <fieldset disabled className="contents">
              {content()}
            </fieldset>
          ) : (
            content()
          )
        }}
      </QueryBoundary>
      {isOperator ? (
        <EditSubscriptionPeek
          subscription={editing && subscription ? subscription : null}
          onClose={() => setEditing(false)}
        />
      ) : null}
    </Page>
  )
}
