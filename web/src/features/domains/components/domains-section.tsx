import {
  CornerUpRightIcon,
  ExternalLinkIcon,
  GitBranchIcon,
  GlobeIcon,
  NetworkIcon,
  ShieldCheckIcon,
  ShieldEllipsisIcon,
  Trash2Icon,
} from "lucide-react"
import { useState } from "react"
import { useSearchParams } from "react-router"

import { ConfirmDeleteDialog } from "@/components/shared/confirm-delete-dialog"
import {
  DataView,
  MutedCell,
  PrimaryCell,
  RowQuickAction,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import {
  RowActionsMenu,
  type RowAction,
} from "@/components/shared/row-actions-menu"
import { SectionCard } from "@/components/shared/section-card"
import {
  RuntimeCell,
  RuntimePeeks,
  appsMessages,
  useDomainRuntimes,
  useRuntimeActions,
  type RuntimePanel,
} from "@/features/apps"
import { SiteGitSection, gitDeployMessages } from "@/features/git-deploy"
import { ProtectionForm, securityMessages } from "@/features/security"
import { useMessages } from "@/i18n"
import { hasRoom } from "@/lib/limits"
import { siteName } from "@/lib/project-name"

import { useDomainError } from "../hooks/use-domain-error"
import { useRemoveDomain } from "../hooks/use-domain-mutations"
import { useDomains } from "../hooks/use-domains"
import { certificateState } from "../lib"
import { domainsMessages } from "../messages"
import type { Domain } from "../types"
import { AddDomainPeek } from "./add-domain-peek"
import { DomainKindBadge, LiveDnsBadge, PrivateBadge, SslBadge } from "./badges"
import { DnsPeek } from "./dns-peek"
import { DomainPeek } from "./domain-peek"
import { SslPeek } from "./ssl-peek"

type DomainsSectionProps = {
  subscriptionId: number
  maxDomains: number
  /** Its main domain can be taken off: the project then has none (a project created by name). */
  mainRemovable: boolean
  /** Subscription home, e.g. /var/www/vhosts/example.com. */
  home: string
  /** A suspended subscription can't start apps. */
  suspended: boolean
}

type Panel = {
  kind: "ssl" | "dns" | "remove" | "protect" | "git" | RuntimePanel
  id: number
}

function sslState(d: Domain): string {
  if (!d.certificate || d.certificate.source === "selfsigned") {
    if (d.behind_cloudflare) return "cloudflare"
    return d.certificate ? "selfsigned" : "none"
  }
  return certificateState(d.certificate)
}

/**
 * Domains tab of the subscription page: one list of hostnames with their type, runtime, DNS
 * and SSL; the add peek, and per-domain runtime, logs, SSL, DNS and protection peeks.
 */
export function DomainsSection({
  subscriptionId,
  maxDomains,
  mainRemovable,
  home,
  suspended,
}: DomainsSectionProps) {
  const security = useMessages(securityMessages)
  const t = useMessages(domainsMessages)
  const apps = useMessages(appsMessages)
  const git = useMessages(gitDeployMessages)
  const query = useDomains(subscriptionId)
  const runtimes = useDomainRuntimes(subscriptionId)
  const runtimeActions = useRuntimeActions(subscriptionId, suspended)
  // `?git=<domain id>` (from the Git deploy tab) opens that site's git peek.
  const [search] = useSearchParams()
  const [panel, setPanel] = useState<Panel | null>(() => {
    const gitId = Number(search.get("git"))
    if (gitId > 0) return { kind: "git", id: gitId }
    // `?runtime=<domain id>` (from the site map) opens that site's runtime panel.
    const runtimeId = Number(search.get("runtime"))
    return runtimeId > 0 ? { kind: "runtime", id: runtimeId } : null
  })
  // Remounts the runtime form each time it opens, so it starts from the saved values.
  const [generation, setGeneration] = useState(0)
  const open = (next: Panel) => {
    setGeneration((g) => g + 1)
    setPanel(next)
  }
  const close = () => setPanel(null)
  const used = query.data?.length ?? 0
  const domains = query.data ?? []
  const first = domains.some((d) => d.private)
  const current = panel ? domains.find((d) => d.id === panel.id) : undefined
  const currentApp = panel ? runtimes.byDomain.get(panel.id) : undefined
  const c = t.columns
  const l = t.list

  const columns: DataViewColumn<Domain>[] = [
    {
      id: "domain",
      header: c.domain,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (d) => (
        <PrimaryCell
          icon={d.kind === "redirect" ? CornerUpRightIcon : GlobeIcon}
          title={d.private ? l.noDomain : d.www ? `${d.name} · www` : d.name}
          subtitle={
            <>
              {d.tailnet_only ? (
                <span className="md:hidden">{t.privacy.badge} · </span>
              ) : null}
              {d.redirect_url
                ? `${d.redirect_code} → ${d.redirect_url}${d.redirect_keep_path ? " +path" : ""}`
                : d.docroot}
            </>
          }
        />
      ),
      sortValue: (d) => d.name,
    },
    {
      id: "kind",
      header: c.kind,
      width: "max-content",
      hideBelow: "md",
      cell: (d) => (
        <span className="flex items-center gap-1.5">
          <DomainKindBadge kind={d.kind} />
          {d.tailnet_only ? <PrivateBadge /> : null}
        </span>
      ),
      sortValue: (d) => d.kind,
    },
    {
      id: "runtime",
      header: c.runtime,
      width: "minmax(8rem,1fr)",
      cell: (d) => {
        const app = runtimes.byDomain.get(d.id)
        return app ? (
          <button
            type="button"
            className="max-w-full min-w-0 rounded-lg text-left focus-ring outline-none"
            onClick={() => open({ kind: "runtime", id: d.id })}
          >
            <RuntimeCell app={app} />
          </button>
        ) : (
          <MutedCell>{l.noRuntime}</MutedCell>
        )
      },
      sortValue: (d) => runtimes.byDomain.get(d.id)?.runtime,
    },
    {
      id: "dns",
      header: c.dns,
      width: "max-content",
      hideBelow: "lg",
      cell: (d) =>
        d.private ? (
          <MutedCell>—</MutedCell>
        ) : (
          <button
            type="button"
            className="rounded-full focus-ring outline-none"
            onClick={() => open({ kind: "dns", id: d.id })}
          >
            <LiveDnsBadge domainId={d.id} />
          </button>
        ),
    },
    {
      id: "ssl",
      header: c.ssl,
      width: "max-content",
      hideBelow: "sm",
      cell: (d) =>
        d.private ? (
          <MutedCell>—</MutedCell>
        ) : (
          <button
            type="button"
            className="rounded-full focus-ring outline-none"
            onClick={() => open({ kind: "ssl", id: d.id })}
          >
            <SslBadge
              certificate={d.certificate}
              behindCloudflare={d.behind_cloudflare}
            />
          </button>
        ),
      sortValue: (d) => d.certificate?.expires_at,
    },
  ]

  const filters: DataViewFilter<Domain>[] = [
    {
      id: "ssl",
      label: c.ssl,
      pinned: true,
      options: (
        [
          "valid",
          "soon",
          "expired",
          "failed",
          "selfsigned",
          "cloudflare",
          "none",
        ] as const
      ).map((value) => ({ value, label: l.sslFilter[value] })),
      value: sslState,
    },
    {
      id: "runtime",
      label: c.runtime,
      pinned: true,
      options: (["static", "php", "node"] as const).map((value) => ({
        value,
        label: apps.runtimes[value],
      })),
      value: (d) => runtimes.byDomain.get(d.id)?.runtime,
    },
    {
      id: "kind",
      label: c.kind,
      options: (
        ["main", "domain", "subdomain", "alias", "redirect"] as const
      ).map((value) => ({ value, label: t.kinds[value] })),
      value: (d) => d.kind,
    },
  ]

  return (
    <>
      <SectionCard
        title={t.title}
        description={`${t.description} ${t.usage(first ? used - 1 : used, maxDomains)}`}
        as="div"
        bare
        actions={
          <AddDomainPeek
            subscriptionId={subscriptionId}
            home={home}
            // The first domain takes the place of the one without an address.
            disabled={!first && !hasRoom(maxDomains, used)}
            first={first}
          />
        }
      >
        <DataView
          id="domains"
          urlPrefix="d"
          query={query}
          columns={columns}
          filters={filters}
          getRowId={(d) => d.id}
          rowLabel={(d) => (d.private ? l.noDomain : d.name)}
          onRowClick={(d) =>
            open({
              kind: runtimes.byDomain.has(d.id)
                ? "runtime"
                : d.private
                  ? "git"
                  : "ssl",
              id: d.id,
            })
          }
          search={(d) =>
            `${siteName(d.name)} ${d.docroot ?? ""} ${d.redirect_url ?? ""}`
          }
          searchPlaceholder={l.search}
          pageSize={0}
          empty={{
            icon: <GlobeIcon />,
            title: l.empty,
            description: l.emptyHint,
          }}
          rowActions={(d) => {
            const app = runtimes.byDomain.get(d.id)
            return (
              <RowActions
                domain={d}
                removable={d.kind !== "main" || (mainRemovable && !d.private)}
                runtime={
                  app
                    ? runtimeActions(app, (kind) => open({ kind, id: d.id }))
                    : []
                }
                onOpen={open}
              />
            )
          }}
        />
      </SectionCard>
      {current ? (
        <>
          <DomainPeek
            open={panel?.kind === "protect"}
            onOpenChange={(next) => (next ? null : close())}
            icon={ShieldCheckIcon}
            title={security.protection}
            description={siteName(current.name)}
          >
            <ProtectionForm domainId={current.id} />
          </DomainPeek>
          <DomainPeek
            open={panel?.kind === "git"}
            onOpenChange={(next) => (next ? null : close())}
            icon={GitBranchIcon}
            title={git.title}
            description={siteName(current.name)}
          >
            {panel?.kind === "git" ? (
              <SiteGitSection domainId={current.id} suspended={suspended} />
            ) : null}
          </DomainPeek>
          <SslPeek
            domain={current}
            open={panel?.kind === "ssl"}
            onOpenChange={(next) => (next ? null : close())}
          />
          <DnsPeek
            domain={current}
            open={panel?.kind === "dns"}
            onOpenChange={(next) => (next ? null : close())}
          />
          <RemoveDomainDialog
            domain={current}
            open={panel?.kind === "remove"}
            onClose={close}
          />
        </>
      ) : null}
      {currentApp ? (
        <RuntimePeeks
          app={currentApp}
          home={home}
          generation={generation}
          panel={
            panel?.kind === "runtime" || panel?.kind === "logs"
              ? panel.kind
              : null
          }
          onClose={close}
        />
      ) : null}
    </>
  )
}

function RowActions({
  domain,
  removable,
  runtime,
  onOpen,
}: {
  domain: Domain
  removable: boolean
  runtime: RowAction[]
  onOpen: (panel: Panel) => void
}) {
  const security = useMessages(securityMessages)
  const gitMessages = useMessages(gitDeployMessages)
  const { actions, list } = useMessages(domainsMessages)
  const scheme = domain.certificate ? "https" : "http"

  return (
    <>
      {domain.private ? null : (
        <RowQuickAction
          label={actions.open}
          icon={ExternalLinkIcon}
          onClick={() =>
            window.open(`${scheme}://${domain.name}/`, "_blank", "noreferrer")
          }
        />
      )}
      <RowActionsMenu
        label={`${actions.more}: ${domain.private ? list.noDomain : domain.name}`}
        actions={[
          ...runtime,
          ...(domain.private
            ? []
            : [
                {
                  label: actions.ssl,
                  icon: ShieldCheckIcon,
                  onSelect: () => onOpen({ kind: "ssl", id: domain.id }),
                },
                {
                  label: actions.dns,
                  icon: NetworkIcon,
                  onSelect: () => onOpen({ kind: "dns", id: domain.id }),
                },
                {
                  label: actions.open,
                  icon: ExternalLinkIcon,
                  onSelect: () =>
                    window.open(
                      `${scheme}://${domain.name}/`,
                      "_blank",
                      "noreferrer"
                    ),
                },
              ]),
          ...(domain.kind !== "redirect"
            ? [
                {
                  label: gitMessages.title,
                  icon: GitBranchIcon,
                  onSelect: () => onOpen({ kind: "git", id: domain.id }),
                },
              ]
            : []),
          {
            label: security.protection,
            icon: ShieldEllipsisIcon,
            onSelect: () => onOpen({ kind: "protect", id: domain.id }),
          },
          ...(removable
            ? [
                {
                  label: actions.remove,
                  icon: Trash2Icon,
                  destructive: true,
                  onSelect: () => onOpen({ kind: "remove", id: domain.id }),
                },
              ]
            : []),
        ]}
      />
    </>
  )
}

function RemoveDomainDialog({
  domain,
  open,
  onClose,
}: {
  domain: Domain
  open: boolean
  onClose: () => void
}) {
  const t = useMessages(domainsMessages)
  const r = t.removeDialog
  const mutation = useRemoveDomain(domain.subscription_id)
  const domainError = useDomainError()

  return (
    <ConfirmDeleteDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) {
          mutation.reset()
          onClose()
        }
      }}
      title={r.title}
      description={domain.kind === "main" ? r.mainDescription : r.description}
      consequences={
        domain.kind === "main" ? r.mainConsequences : r.consequences
      }
      confirmValue={domain.name}
      confirmLabel={r.confirm(domain.name)}
      submitLabel={r.submit}
      isPending={mutation.isPending}
      error={mutation.isError ? domainError(mutation.error) : null}
      onConfirm={() => mutation.mutate(domain, { onSuccess: onClose })}
    />
  )
}
