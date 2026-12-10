import {
  BellRingIcon,
  CircleAlertIcon,
  CircleCheckIcon,
  CircleMinusIcon,
  PencilIcon,
  PlusIcon,
  Trash2Icon,
} from "lucide-react"
import { useMemo, useState } from "react"
import { Link } from "react-router"

import { Callout } from "@/components/shared/callout"
import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import {
  DataView,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import {
  SectionCard,
  SectionDescription,
} from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Switch } from "@/components/ui/switch"
import { useIsAdmin, useIsOperator } from "@/features/auth"
import { useChannels } from "@/features/notify-channels"
import { INTL_LOCALES, useLocale, useLocalizedPath, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { alertsMessages } from "../alerts-messages"
import { useMonitorMutations, useMonitors } from "../hooks/use-monitors"
import type { Monitor, MonitorState } from "../types"
import { MonitorDialog } from "./monitor-dialog"

const STATE_BADGE = {
  ok: { variant: "success", icon: CircleCheckIcon },
  firing: { variant: "destructive", icon: CircleAlertIcon },
  no_data: { variant: "secondary", icon: CircleMinusIcon },
} as const satisfies Record<MonitorState, unknown>

type Panel =
  | { kind: "edit"; monitor: Monitor | null }
  | { kind: "remove"; monitor: Monitor }

/**
 * Alerts of a subscription: thresholds that notify the notification channels. Admin and staff
 * only; customers never see it (and the server would refuse the request anyway).
 */
export function Alerts({ subscriptionId }: { subscriptionId: number }) {
  const operator = useIsOperator()
  return operator ? <AlertsSection subscriptionId={subscriptionId} /> : null
}

function AlertsSection({ subscriptionId }: { subscriptionId: number }) {
  const t = useMessages(alertsMessages)
  const locale = useLocale()
  const errorMessage = useErrorMessage()
  const query = useMonitors(subscriptionId, true)
  const m = useMonitorMutations(subscriptionId)
  const [panel, setPanel] = useState<Panel | null>(null)
  const close = () => setPanel(null)
  const time = useMemo(
    () =>
      new Intl.DateTimeFormat(INTL_LOCALES[locale], {
        hour: "2-digit",
        minute: "2-digit",
      }),
    [locale]
  )

  const condition = (monitor: Monitor) =>
    t.condition(monitor.metric, monitor.threshold, monitor.duration_minutes)
  const value = (monitor: Monitor) =>
    monitor.last_value === null
      ? null
      : `${Math.round(monitor.last_value * 10) / 10}${
          monitor.metric === "uptime_down_minutes" ? " min" : "%"
        }`

  const columns: DataViewColumn<Monitor>[] = [
    {
      id: "condition",
      header: t.columns.condition,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (monitor) => (
        <PrimaryCell
          icon={BellRingIcon}
          title={condition(monitor)}
          subtitle={t.metricNames[monitor.metric]}
        />
      ),
      sortValue: (monitor) => monitor.metric,
    },
    {
      id: "state",
      header: t.columns.state,
      width: "max-content",
      cell: (monitor) => {
        // A disabled alert is not evaluated: no state to show.
        if (!monitor.enabled) return <MutedCell>{t.noValue}</MutedCell>
        const { variant, icon: Icon } = STATE_BADGE[monitor.state]
        return (
          <Badge size="sm" variant={variant}>
            <Icon aria-hidden strokeWidth={1.5} />
            {t.state[monitor.state]}
            {monitor.state === "firing" && monitor.firing_since
              ? ` · ${t.since(time.format(new Date(monitor.firing_since)))}`
              : ""}
          </Badge>
        )
      },
      sortValue: (monitor) => monitor.state,
    },
    {
      id: "value",
      header: t.columns.value,
      width: "max-content",
      hideBelow: "sm",
      cell: (monitor) => (
        <MutedCell mono>
          {monitor.enabled && monitor.state !== "no_data"
            ? (value(monitor) ?? t.noValue)
            : t.noValue}
        </MutedCell>
      ),
      sortValue: (monitor) => monitor.last_value,
    },
    {
      id: "enabled",
      header: t.columns.enabled,
      width: "max-content",
      cell: (monitor) => (
        <Switch
          checked={monitor.enabled}
          disabled={m.toggle.isPending}
          aria-label={`${t.columns.enabled}: ${condition(monitor)}`}
          onCheckedChange={(enabled) =>
            m.toggle.mutate({ id: monitor.id, enabled })
          }
        />
      ),
      sortValue: (monitor) => monitor.enabled,
    },
  ]

  const addButton = (
    <Button onClick={() => setPanel({ kind: "edit", monitor: null })}>
      <PlusIcon strokeWidth={1.5} />
      {t.add}
    </Button>
  )

  return (
    <>
      <SectionCard
        variant="bare"
        as="div"
        title={t.title}
        description={t.description}
        actions={(query.data?.length ?? 0) > 0 ? addButton : null}
      >
        <DataView
          id="monitors"
          urlPrefix="mo"
          query={query}
          columns={columns}
          getRowId={(monitor) => monitor.id}
          rowLabel={condition}
          onRowClick={(monitor) => setPanel({ kind: "edit", monitor })}
          defaultSort={{ id: "condition", desc: false }}
          pageSize={0}
          toolbar={false}
          empty={{
            icon: <BellRingIcon />,
            title: t.empty.title,
            description: t.empty.description,
            action: addButton,
          }}
          rowActions={(monitor) => (
            <RowActionsMenu
              label={`${t.actions.more}: ${condition(monitor)}`}
              actions={[
                {
                  label: t.actions.edit,
                  icon: PencilIcon,
                  onSelect: () => setPanel({ kind: "edit", monitor }),
                },
                {
                  label: t.actions.remove,
                  icon: Trash2Icon,
                  destructive: true,
                  onSelect: () => setPanel({ kind: "remove", monitor }),
                },
              ]}
            />
          )}
        />
        <Footnote />
      </SectionCard>
      <MonitorDialog
        subscriptionId={subscriptionId}
        monitor={panel?.kind === "edit" ? panel.monitor : null}
        open={panel?.kind === "edit"}
        onOpenChange={(next) => (next ? null : close())}
      />
      {panel?.kind === "remove" ? (
        <ConfirmDialog
          open
          onOpenChange={(next) => {
            if (!next) {
              m.remove.reset()
              close()
            }
          }}
          title={t.removeDialog.title}
          description={t.removeDialog.description(condition(panel.monitor))}
          submitLabel={t.removeDialog.submit}
          destructive
          isPending={m.remove.isPending}
          error={m.remove.isError ? errorMessage(m.remove.error) : null}
          onConfirm={() =>
            m.remove.mutate(panel.monitor.id, { onSuccess: close })
          }
        />
      ) : null}
    </>
  )
}

/**
 * Where alerts go. The channel list is admin-only: admins also get a caution when none is
 * enabled; staff (who cannot open the notifications page) get the sentence without a link.
 */
function Footnote() {
  const t = useMessages(alertsMessages)
  const admin = useIsAdmin()
  const localize = useLocalizedPath()
  const channels = useChannels(admin)
  const path = localize("/settings/notifications")
  const none =
    admin &&
    channels.data !== undefined &&
    !channels.data.some((c) => c.enabled)

  return (
    <div className="mt-3 flex flex-col gap-3">
      {none ? (
        <Callout
          icon={BellRingIcon}
          variant="caution"
          lead={t.noChannel.lead}
          action={
            <Button asChild variant="outline" size="sm">
              <Link to={path}>{t.noChannel.action}</Link>
            </Button>
          }
        >
          {t.noChannel.text}
        </Callout>
      ) : null}
      <SectionDescription>
        {t.footnoteBefore}
        {admin ? (
          <Link to={path} className="underline underline-offset-2">
            {t.footnoteLink}
          </Link>
        ) : (
          t.footnoteLink
        )}
        {t.footnoteAfter}
      </SectionDescription>
    </div>
  )
}
