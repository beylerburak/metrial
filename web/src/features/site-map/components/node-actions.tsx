import {
  DatabaseZapIcon,
  ExternalLinkIcon,
  LayersIcon,
  PlayIcon,
  RotateCwIcon,
  ScrollTextIcon,
  SettingsIcon,
  SquareIcon,
} from "lucide-react"
import type { ReactNode } from "react"

import { Button } from "@/components/ui/button"
import {
  appsMessages,
  useAppMutations,
  useApps,
  useProcessMutations,
  type App,
} from "@/features/apps"
import {
  databasesMessages,
  useAdminerAvailable,
  useAdminerStatus,
  useOpenInAdminer,
  useSubscriptionDatabases,
  type Database,
} from "@/features/databases"
import { useStackMutations, useStacks } from "@/features/stacks"
import { useMessages } from "@/i18n"
import { hasAddress } from "@/lib/project-name"

import type { T } from "../lib/describe"
import type { MapNode } from "../types"

/** A peek the actions open over the map (they live in the section, not in the inspector). */
export type InspectorPanel =
  | { kind: "runtime" | "logs"; domainId: number }
  | { kind: "process-logs"; domainId: number; name: string }
  | { kind: "stack"; id: number }

type ActionProps = {
  node: MapNode
  subscriptionId: number
  suspended: boolean
  onPanel: (panel: InspectorPanel) => void
}

const ICON = { strokeWidth: 1.5 }

function ActionButton({
  icon,
  disabled,
  onClick,
  children,
}: {
  icon: ReactNode
  disabled?: boolean
  onClick: () => void
  children: ReactNode
}) {
  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      disabled={disabled}
      onClick={onClick}
    >
      {icon}
      {children}
    </Button>
  )
}

/** Desired state, else what the map saw: decides between Stop and Start. */
const isRunning = (desired: boolean | undefined, node: MapNode) =>
  desired ?? node.status?.state === "active"

function AppActions({ node, subscriptionId, suspended, onPanel }: ActionProps) {
  const t = useMessages(appsMessages).actions
  const apps = useApps(subscriptionId)
  const { control } = useAppMutations(subscriptionId)
  const domainId = node.ref_id
  if (domainId === null || apps.isError) return null
  const app: App | undefined = apps.data?.find((a) => a.domain_id === domainId)
  if (apps.data && !app) return null
  const loading = !app
  const stack = app?.stack != null
  const run = (verb: "start" | "stop" | "restart") =>
    control.mutate({ domainId, verb })
  return (
    <>
      {!stack && (
        <>
          {isRunning(app?.running, node) ? (
            <>
              <ActionButton
                icon={<RotateCwIcon {...ICON} />}
                disabled={loading || suspended || control.isPending}
                onClick={() => run("restart")}
              >
                {t.restart}
              </ActionButton>
              <ActionButton
                icon={<SquareIcon {...ICON} />}
                disabled={loading || control.isPending}
                onClick={() => run("stop")}
              >
                {t.stop}
              </ActionButton>
            </>
          ) : (
            <ActionButton
              icon={<PlayIcon {...ICON} />}
              disabled={loading || suspended || control.isPending}
              onClick={() => run("start")}
            >
              {t.start}
            </ActionButton>
          )}
          <ActionButton
            icon={<ScrollTextIcon {...ICON} />}
            disabled={loading}
            onClick={() => onPanel({ kind: "logs", domainId })}
          >
            {t.logs}
          </ActionButton>
        </>
      )}
      <ActionButton
        icon={<SettingsIcon {...ICON} />}
        disabled={loading}
        onClick={() => onPanel({ kind: "runtime", domainId })}
      >
        {t.configure}
      </ActionButton>
    </>
  )
}

/** `process:<domain id>:<name>` -> the process name. */
const processName = (node: MapNode) => node.id.split(":").slice(2).join(":")

function ProcessActions({
  node,
  subscriptionId,
  suspended,
  onPanel,
}: ActionProps) {
  const t = useMessages(appsMessages).actions
  const apps = useApps(subscriptionId)
  const { control } = useProcessMutations(subscriptionId)
  const domainId = node.ref_id
  const name = processName(node)
  if (domainId === null || apps.isError) return null
  const proc = apps.data
    ?.find((a) => a.domain_id === domainId)
    ?.processes.find((p) => p.name === name)
  if (apps.data && !proc) return null
  const loading = !proc
  const run = (verb: "start" | "stop" | "restart") =>
    control.mutate({ domainId, name, verb })
  return (
    <>
      {isRunning(proc?.running, node) ? (
        <>
          <ActionButton
            icon={<RotateCwIcon {...ICON} />}
            disabled={loading || suspended || control.isPending}
            onClick={() => run("restart")}
          >
            {t.restart}
          </ActionButton>
          <ActionButton
            icon={<SquareIcon {...ICON} />}
            disabled={loading || control.isPending}
            onClick={() => run("stop")}
          >
            {t.stop}
          </ActionButton>
        </>
      ) : (
        <ActionButton
          icon={<PlayIcon {...ICON} />}
          disabled={loading || suspended || control.isPending}
          onClick={() => run("start")}
        >
          {t.start}
        </ActionButton>
      )}
      <ActionButton
        icon={<ScrollTextIcon {...ICON} />}
        disabled={loading}
        onClick={() => onPanel({ kind: "process-logs", domainId, name })}
      >
        {t.logs}
      </ActionButton>
    </>
  )
}

function ServiceActions({
  node,
  subscriptionId,
  onPanel,
  t,
}: ActionProps & { t: T }) {
  const stacks = useStacks(subscriptionId)
  const { control } = useStackMutations(subscriptionId)
  const id = node.stack?.id ?? node.ref_id
  if (id === null || stacks.isError) return null
  const stack = stacks.data?.find((s) => s.id === id)
  if (stacks.data && !stack) return null
  return (
    <>
      <ActionButton
        icon={<LayersIcon {...ICON} />}
        disabled={!stack}
        onClick={() => onPanel({ kind: "stack", id })}
      >
        {t.inspector.openStack}
      </ActionButton>
      <ActionButton
        icon={<RotateCwIcon {...ICON} />}
        disabled={!stack || control.isPending || !stack.containers_available}
        onClick={() => control.mutate({ id, verb: "restart" })}
      >
        {t.inspector.restartStack}
      </ActionButton>
    </>
  )
}

function AdminerButton({ database }: { database: Database }) {
  const t = useMessages(databasesMessages).adminer.open
  const status = useAdminerStatus()
  const available = useAdminerAvailable(database.engine)
  const adminer = useOpenInAdminer(database)
  if (!status.isPending && !available) return null
  return (
    <ActionButton
      icon={<DatabaseZapIcon {...ICON} />}
      disabled={status.isPending || adminer.isPending}
      onClick={adminer.open}
    >
      {database.engine === "mysql" ? t.phpmyadmin : t.pgweb}
    </ActionButton>
  )
}

function DatabaseActions({ node, subscriptionId }: ActionProps) {
  const t = useMessages(databasesMessages).adminer.open
  const databases = useSubscriptionDatabases(subscriptionId)
  if (databases.isError) return null
  const database = databases.data?.find((d) => d.id === node.ref_id)
  if (databases.data && !database) return null
  if (!database) {
    // Still loading: a disabled button in place, named after the engine the map knows.
    return (
      <ActionButton
        icon={<DatabaseZapIcon {...ICON} />}
        disabled
        onClick={() => {}}
      >
        {node.tech === "postgres" ? t.pgweb : t.phpmyadmin}
      </ActionButton>
    )
  }
  return <AdminerButton database={database} />
}

function LinkButton({ href, children }: { href: string; children: ReactNode }) {
  return (
    <Button variant="outline" size="sm" asChild>
      <a href={href} target="_blank" rel="noopener noreferrer">
        <ExternalLinkIcon {...ICON} />
        {children}
      </a>
    </Button>
  )
}

/** Only web links open from a redirect target. */
const isWebUrl = (url: string) => /^https?:\/\//i.test(url)

/** The buttons of a node; the "Open in ..." page button comes last. */
export function NodeActions({
  t,
  openLabel,
  onOpenPage,
  ...props
}: ActionProps & {
  t: T
  openLabel: string
  onOpenPage: () => void
}) {
  const { node } = props
  const secure = node.https === "letsencrypt" || node.https === "custom"
  return (
    <div className="flex flex-wrap gap-2">
      {node.kind === "domain" && hasAddress(node.name) && (
        <LinkButton href={`${secure ? "https" : "http"}://${node.name}`}>
          {t.inspector.visit}
        </LinkButton>
      )}
      {node.kind === "redirect" &&
        node.redirect &&
        isWebUrl(node.redirect.url) && (
          <LinkButton href={node.redirect.url}>
            {t.inspector.openTarget}
          </LinkButton>
        )}
      {node.kind === "app" && <AppActions {...props} />}
      {node.kind === "process" && <ProcessActions {...props} />}
      {node.kind === "service" && <ServiceActions {...props} t={t} />}
      {node.kind === "database" && <DatabaseActions {...props} />}
      <Button type="button" variant="outline" size="sm" onClick={onOpenPage}>
        {openLabel}
      </Button>
    </div>
  )
}
