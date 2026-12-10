import {
  ArrowDownToLineIcon,
  CircleAlertIcon,
  DownloadIcon,
  HammerIcon,
  LayersIcon,
  PlayIcon,
  RotateCwIcon,
  SquareIcon,
} from "lucide-react"
import { useState } from "react"

import { DetailPeek } from "@/components/shared/detail-peek"
import { SectionCard } from "@/components/shared/section-card"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { ErrorLog } from "@/features/apps"
import { TierNeedBadge } from "@/features/container-tiers"
import { StackMap } from "@/features/site-map"
import { useMessages } from "@/i18n"

import { useStackMutations } from "../hooks/use-stacks"
import { useStackError } from "../lib"
import { stacksMessages } from "../messages"
import type { Stack, StackVerb } from "../types"
import { WarningList } from "./check-result"
import { ServicesTable } from "./services-table"
import { StackLogs } from "./stack-logs"
import { StackRoutes } from "./stack-routes"
import { StackSettings } from "./stack-settings"
import { StackStateBadge } from "./badges"

type StackPeekProps = {
  stack: Stack
  open: boolean
  onOpenChange: (open: boolean) => void
}

const TABS = ["overview", "settings", "logs"] as const
type Tab = (typeof TABS)[number]

/** Detail peek of one stack: actions, services, routes, settings, logs, removal. */
export function StackPeek({ stack, open, onOpenChange }: StackPeekProps) {
  const t = useMessages(stacksMessages)
  const { control } = useStackMutations(stack.subscription_id)
  const stackError = useStackError()
  const [tab, setTab] = useState<Tab>("overview")
  const [verb, setVerb] = useState<StackVerb | null>(null)
  const a = t.actions
  const busy = control.isPending

  function run(next: StackVerb) {
    setVerb(next)
    control.mutate({ id: stack.id, verb: next })
  }
  const button = (
    v: StackVerb,
    icon: React.ReactNode,
    variant: "default" | "outline"
  ) => (
    <Button
      key={v}
      variant={variant}
      size="sm"
      disabled={busy || !stack.containers_available}
      onClick={() => run(v)}
    >
      {busy && verb === v ? <Spinner /> : icon}
      {a[v]}
    </Button>
  )

  return (
    <DetailPeek
      open={open}
      onOpenChange={(next) => {
        onOpenChange(next)
        if (!next) {
          control.reset()
          setTab("overview")
        }
      }}
      icon={LayersIcon}
      title={stack.name}
      description={t.sourceLabel(stack)}
      actions={
        <span className="inline-flex items-center gap-1.5">
          {stack.tier ? (
            <TierNeedBadge
              need={stack.tier}
              ceiling={stack.container_tier}
              rootful={stack.rootful}
            />
          ) : null}
          <StackStateBadge stack={stack} />
        </span>
      }
    >
      <div className="flex flex-wrap items-center gap-2">
        {button("up", <PlayIcon />, "default")}
        <div className="ml-auto flex flex-wrap items-center gap-2">
          {button("restart", <RotateCwIcon />, "outline")}
          {button("pull", <DownloadIcon />, "outline")}
          {button("rebuild", <HammerIcon />, "outline")}
          {button("down", <SquareIcon />, "outline")}
        </div>
      </div>
      {control.isError ? (
        <ErrorLog message={stackError(control.error)} />
      ) : null}
      {stack.error ? (
        <Alert variant="destructive">
          <CircleAlertIcon />
          <AlertDescription>
            <p className="mb-1 font-semibold">{t.lastError}</p>
            <div className="max-h-64 overflow-auto font-mono text-xs whitespace-pre-wrap">
              {stack.error}
            </div>
          </AlertDescription>
        </Alert>
      ) : null}
      {!stack.containers_available ? (
        <Alert variant="warning">
          <CircleAlertIcon />
          <AlertDescription>{t.containersOff}</AlertDescription>
        </Alert>
      ) : null}

      <Tabs value={tab} onValueChange={(v) => setTab(v as Tab)}>
        <TabsList variant="muted-pill">
          {TABS.map((id) => (
            <TabsTrigger key={id} value={id}>
              {t.tabs[id]}
            </TabsTrigger>
          ))}
        </TabsList>
        <TabsContent value="overview" className="flex flex-col gap-8 pt-6">
          <StackMap subscriptionId={stack.subscription_id} stackId={stack.id} />
          <SectionCard
            title={t.services.title}
            description={t.services.description}
            as="div"
            bare
          >
            <ServicesTable id="stk" services={stack.services} live />
          </SectionCard>
          <StackRoutes stack={stack} />
          <WarningList warnings={stack.warnings} />
          <p className="flex items-center gap-1.5 text-[13px] leading-[18px] text-secondary">
            <ArrowDownToLineIcon
              className="size-4 shrink-0"
              strokeWidth={1.5}
            />
            <span className="break-all">{t.folder(stack.folder)}</span>
          </p>
        </TabsContent>
        <TabsContent value="settings" className="pt-6">
          <StackSettings
            key={stack.updated_at}
            stack={stack}
            onRemoved={() => onOpenChange(false)}
          />
        </TabsContent>
        <TabsContent value="logs" className="flex flex-col pt-6">
          <StackLogs stack={stack} active={open && tab === "logs"} />
        </TabsContent>
      </Tabs>
    </DetailPeek>
  )
}
