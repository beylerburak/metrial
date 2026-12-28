import { Observability } from "@/features/observability"
import { AccessSection } from "@/features/access"
import { useState } from "react"
import { useParams, useSearchParams } from "react-router"

import {
  TrustedNotice,
  useIsAdmin,
  useIsOperator,
  useTrustedReadOnly,
} from "@/features/auth"
import { SubscriptionActivitySection } from "@/features/activity"
import { BackupsSection, ScheduleForm } from "@/features/backups"
import { SitesSection } from "@/features/apps"
import { CronSection } from "@/features/cron"
import { DomainsSection } from "@/features/domains"
import { SubscriptionDatabasesSection } from "@/features/databases"
import { SharedEnvCard } from "@/features/git-deploy"
import { MailSection } from "@/features/mail"
import { SiteMapSection } from "@/features/site-map"
import { StacksSection } from "@/features/stacks"
import { PhpSection } from "@/features/php"
import { Page } from "@/components/shared/page"
import { Badge } from "@/components/ui/badge"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { Button } from "@/components/ui/button"
import { usePlainHotkey } from "@/hooks/use-plain-hotkey"
import { useMessages } from "@/i18n"
import { hasAddress, projectName } from "@/lib/project-name"

import { AddFeature } from "../components/add-feature"
import { Deployments } from "../components/deployments"
import { RecordTabRow } from "../components/record-tab-row"
import { SubscriptionAdminOnly } from "../components/subscription-admin-only"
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
import { usePrefetchTabs } from "../hooks/use-prefetch-tabs"
import { useSubscription } from "../hooks/use-subscription"
import { isOwn, resolveTab, tabsOf } from "../lib/record-tabs"
import { subscriptionsMessages } from "../messages"

export function SubscriptionDetailPage() {
  const { id } = useParams<{ id: string }>()
  // A non-numeric id asks for a record that cannot exist and ends up as a 404.
  const query = useSubscription(Number(id) || 0)
  const t = useMessages(subscriptionsMessages)
  const subscription = query.data
  usePrefetchTabs(subscription?.id)
  const isOperator = useIsOperator()
  const isAdmin = useIsAdmin()
  const readOnly = useTrustedReadOnly(subscription?.container_tier_effective)
  const [search, setSearch] = useSearchParams()
  const own = subscription !== undefined && isOwn(subscription)
  // Back from Google (`?oauth=`): the Backups tab completes the connection.
  const tab = search.has("oauth")
    ? "backups"
    : subscription
      ? resolveTab(subscription, search)
      : "overview"
  const shownTabs = subscription ? tabsOf(subscription, tab) : []
  const [editing, setEditing] = useState(false)
  const openTab = (next: string) =>
    setSearch(next === "overview" ? {} : { tab: next }, { replace: true })
  const openGit = (domainId: number) =>
    setSearch({ tab: "domains", git: String(domainId) }, { replace: true })
  // `1`..`9` open the n-th tab of the row.
  usePlainHotkey(["1", "2", "3", "4", "5", "6", "7", "8", "9"], (event) => {
    const next = shownTabs[Number(event.key) - 1]
    if (!subscription || !next) return false
    openTab(next)
  })

  return (
    <Page
      title={subscription ? projectName(subscription) : t.detail.title}
      crumb={subscription ? projectName(subscription) : t.detail.title}
      badges={
        subscription ? (
          <>
            <SubscriptionStatusBadge subscription={subscription} />
            {isAdmin && subscription.admin_only ? (
              <Badge variant="secondary" size="sm">
                {t.adminOnly.badge}
              </Badge>
            ) : null}
          </>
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
          <RecordTabRow
            record={subscription}
            tabs={shownTabs}
            value={tab}
            onValueChange={openTab}
            trailing={
              own && isOperator && !readOnly ? (
                <AddFeature
                  project={subscription}
                  onAdded={openTab}
                  onRemoved={(key) => {
                    if (key === tab) openTab("overview")
                  }}
                />
              ) : undefined
            }
          />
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
                    <SubscriptionAdminOnly subscription={subscription} />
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
                      mainRemovable={own && !hasAddress(subscription.domain)}
                      home={home}
                      suspended={suspended}
                    />
                    {own ? null : (
                      <StacksSection subscriptionId={subscription.id} />
                    )}
                  </>
                )
              case "deploy":
                return (
                  <>
                    <Deployments
                      record={subscription}
                      suspended={suspended}
                      onOpenSite={openGit}
                      onOpenDomains={() => openTab("domains")}
                    />
                    {own ? null : (
                      <SharedEnvCard subscriptionId={subscription.id} />
                    )}
                  </>
                )
              case "services":
                return (
                  <>
                    <SitesSection
                      subscriptionId={subscription.id}
                      home={home}
                      suspended={suspended}
                    />
                    <StacksSection subscriptionId={subscription.id} />
                  </>
                )
              case "env":
                return <SharedEnvCard subscriptionId={subscription.id} />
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
