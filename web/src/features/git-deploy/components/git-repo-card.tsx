import {
  HammerIcon,
  MoreHorizontalIcon,
  PencilIcon,
  UnplugIcon,
} from "lucide-react"
import { useState } from "react"

import { SectionHeader } from "@/components/shared/section-card"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { BuildMemoryRow } from "@/features/builds"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"
import { siteName } from "@/lib/project-name"

import { gitDeployMessages } from "../messages"
import type { SiteGit } from "../types"
import { BuildSettingsDialog } from "./build-settings-dialog"
import { BuildSummary } from "./build-summary"
import { ConnectRepositoryDialog } from "./connect-repository-dialog"
import { CopyBox } from "./copy-box"
import { DeployButton } from "./deploy-button"
import { DisconnectRepositoryDialog } from "./disconnect-repository-dialog"

type GitRepoCardProps = {
  git: SiteGit
  /** A deployment is queued or running. */
  busy: boolean
  /** Suspended subscriptions refuse deployments. */
  suspended: boolean
}

/** The site's repository: its settings, deploy key, webhook and the deploy actions. */
export function GitRepoCard({ git, busy, suspended }: GitRepoCardProps) {
  const t = useMessages(gitDeployMessages)
  const { formatDateTime, formatRelative } = useFormatters()
  const [editOpen, setEditOpen] = useState(false)
  const [disconnectOpen, setDisconnectOpen] = useState(false)
  const [buildOpen, setBuildOpen] = useState(false)
  const webhookUrl =
    git.webhook_url ?? `${window.location.origin}${git.webhook_path}`

  return (
    <section className="flex min-w-0 flex-col gap-3">
      <SectionHeader
        title={t.title}
        description={siteName(git.domain)}
        actions={
          <>
            <DeployButton
              domainId={git.domain_id}
              busy={busy}
              suspended={suspended}
            />
            <DropdownMenu modal={false}>
              <DropdownMenuTrigger asChild>
                <Button
                  variant="outline"
                  size="icon-sm"
                  aria-label={t.moreActions}
                >
                  <MoreHorizontalIcon strokeWidth={1.5} />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem onSelect={() => setEditOpen(true)}>
                  <PencilIcon />
                  {t.edit}
                </DropdownMenuItem>
                <DropdownMenuItem
                  variant="destructive"
                  onSelect={() => setDisconnectOpen(true)}
                >
                  <UnplugIcon />
                  {t.disconnect}
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </>
        }
      />
      <SettingsRows>
        <SettingsRow
          title={t.repository}
          description={<span className="break-all">{git.url}</span>}
        />
        <SettingsRow
          title={t.branch}
          description={
            <span>
              {git.branch} ·{" "}
              {git.auto_deploy ? t.autoDeployOn : t.autoDeployOff}
            </span>
          }
        />
        <SettingsRow
          title={t.subdir}
          description={
            <span className="break-all">{git.subdir || t.subdirRoot}</span>
          }
        />
        {git.watch_paths.length > 0 ? (
          <SettingsRow
            title={t.watchPaths}
            description={
              <span className="break-all">{git.watch_paths.join(", ")}</span>
            }
          />
        ) : null}
        <SettingsRow
          title={t.workspaceDeps}
          description={
            <span className="break-all">
              {git.workspace_deps === null
                ? t.workspaceDepsNotPackage
                : git.workspace_deps.length > 0
                  ? git.workspace_deps.join(", ")
                  : t.workspaceDepsNone}
            </span>
          }
        />
        {git.last_push ? (
          <SettingsRow
            title={t.lastPush}
            description={
              <span>
                <span title={formatDateTime(git.last_push.at)}>
                  {formatRelative(git.last_push.at)}
                </span>
                {" · "}
                {git.last_push.deployed ? t.pushDeployed : t.pushSkipped}
                {git.last_push.reason ? `: ${git.last_push.reason}` : ""}
              </span>
            }
          />
        ) : null}
        <SettingsRow
          title={t.build.label}
          description={<BuildSummary build={git.build} runtime={git.runtime} />}
          action={
            <Button variant="outline" onClick={() => setBuildOpen(true)}>
              <HammerIcon strokeWidth={1.5} />
              {t.build.configure}
            </Button>
          }
        />
        {git.build.command ? <BuildMemoryRow domainId={git.domain_id} /> : null}
        <SettingsRow
          title={t.keepReleases}
          description={t.releases(git.keep_releases)}
        />
        <SettingsRow
          title={t.deployKey}
          description={git.public_key ? t.deployKeyHint : t.deployKeyMissing}
        >
          {git.public_key ? <CopyBox value={git.public_key} /> : null}
        </SettingsRow>
        <SettingsRow title={t.webhook} description={t.webhookHint}>
          <CopyBox value={webhookUrl} />
          {git.shared_with.length > 0 ? (
            <p className="mt-2 text-[13px] leading-[18px] text-secondary">
              {t.sharedWith(git.shared_with)}
            </p>
          ) : null}
        </SettingsRow>
      </SettingsRows>
      <ConnectRepositoryDialog
        domainId={git.domain_id}
        repo={git}
        open={editOpen}
        onOpenChange={setEditOpen}
      />
      <BuildSettingsDialog
        domainId={git.domain_id}
        runtime={git.runtime}
        settings={git.build}
        open={buildOpen}
        onOpenChange={setBuildOpen}
      />
      <DisconnectRepositoryDialog
        domainId={git.domain_id}
        domain={siteName(git.domain)}
        open={disconnectOpen}
        onOpenChange={setDisconnectOpen}
      />
    </section>
  )
}
