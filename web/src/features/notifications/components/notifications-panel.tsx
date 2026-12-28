import type { LucideIcon } from "lucide-react"
import {
  BellIcon,
  BellRingIcon,
  CalendarClockIcon,
  CalendarXIcon,
  CheckCheckIcon,
  GitBranchIcon,
  ServerCrashIcon,
  ShieldAlertIcon,
} from "lucide-react"
import { useNavigate } from "react-router"

import { IconTile } from "@/components/shared/icon-tile"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useRecordPath } from "@/features/subscriptions"
import { useLocalizedPath, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"
import { useFormatters } from "@/lib/use-formatters"

import {
  useMarkAllNotificationsRead,
  useMarkNotificationRead,
  useNotifications,
} from "../hooks/use-notifications"
import { notificationsMessages } from "../messages"
import type { Notification } from "../types"

type Copy = { icon: LucideIcon; title: string; hint?: string; danger: boolean }

function useCopy() {
  const t = useMessages(notificationsMessages)
  return (n: Notification): Copy => {
    switch (n.kind) {
      case "uptime.down":
        return {
          icon: ServerCrashIcon,
          title: t.kinds.uptimeDown(n.label),
          danger: true,
        }
      case "monitor.firing":
        return {
          icon: BellRingIcon,
          title: t.kinds.monitorFiring(n.label),
          danger: true,
        }
      case "monitor.resolved":
        return {
          icon: BellIcon,
          title: t.kinds.monitorResolved(n.label),
          danger: false,
        }
      case "uptime.recovered":
        return {
          icon: BellIcon,
          title: t.kinds.uptimeRecovered(n.label),
          danger: false,
        }
      case "subscription.expiring":
        return {
          icon: CalendarClockIcon,
          title: t.kinds.expiring(n.label, n.detail.days_left),
          hint: t.hints.expiring,
          danger: false,
        }
      case "subscription.expired":
        return {
          icon: CalendarXIcon,
          title: t.kinds.expired(n.label),
          hint: t.hints.expired,
          danger: true,
        }
      case "backup.failed":
        return {
          icon: ServerCrashIcon,
          title: t.kinds.backupFailed(n.label),
          danger: true,
        }
      case "backup_plan.failed":
        return {
          icon: ServerCrashIcon,
          title: t.kinds.planFailed(n.label),
          hint: n.detail.error || t.hints.planFailed,
          danger: true,
        }
      case "deployment.failed":
        return {
          icon: GitBranchIcon,
          title: t.kinds.deploymentFailed(n.label),
          hint: t.hints.deploymentFailed,
          danger: true,
        }
      case "subscription.provision_failed":
        return {
          icon: ServerCrashIcon,
          title: t.kinds.provisionFailed(n.label),
          hint: t.hints.provisionFailed,
          danger: true,
        }
      case "certificate.renew_failed":
        return {
          icon: ShieldAlertIcon,
          title: t.kinds.renewFailed(n.label),
          hint: t.hints.renewFailed,
          danger: true,
        }
      default:
        return { icon: BellIcon, title: t.kinds.other(n.label), danger: false }
    }
  }
}

/** Contents of the header bell's popover; `onNavigate` closes it after a click. */
export function NotificationsPanel({ onNavigate }: { onNavigate: () => void }) {
  const t = useMessages(notificationsMessages)
  const query = useNotifications()
  const markRead = useMarkNotificationRead()
  const markAll = useMarkAllNotificationsRead()
  const copy = useCopy()
  const { formatRelative } = useFormatters()
  const navigate = useNavigate()
  const localize = useLocalizedPath()
  const recordPath = useRecordPath()
  const items = query.data?.items ?? []
  const unread = query.data?.unread ?? 0

  function open(n: Notification) {
    if (!n.read_at) markRead.mutate(n.id)
    if (n.subscription_id !== null) {
      onNavigate()
      void navigate(localize(recordPath(n.subscription_id)))
    } else if (n.kind === "backup_plan.failed") {
      onNavigate()
      void navigate(localize("/settings/backups"))
    }
  }

  return (
    <div className="flex max-h-[28rem] flex-col">
      <div className="flex items-center justify-between gap-2 border-b py-2 pr-2 pl-4">
        <div className="flex items-baseline gap-2">
          <span className="text-sm font-medium">{t.title}</span>
          {unread > 0 ? (
            <span className="text-xs text-subtle">{t.unread(unread)}</span>
          ) : null}
        </div>
        <Button
          variant="ghost"
          size="xs"
          disabled={unread === 0 || markAll.isPending}
          onClick={() => markAll.mutate()}
        >
          {markAll.isPending ? <Spinner /> : <CheckCheckIcon />}
          {t.markAllRead}
        </Button>
      </div>
      {query.isPending ? (
        <div className="flex justify-center py-8">
          <Spinner className="text-muted-foreground" />
        </div>
      ) : items.length === 0 ? (
        <div className="flex flex-col items-center gap-3 px-6 py-8 text-center">
          <IconTile size="sm">
            <BellIcon />
          </IconTile>
          <div className="flex flex-col gap-1">
            <p className="text-sm font-medium">{t.empty}</p>
            <p className="text-sm text-secondary">{t.emptyHint}</p>
          </div>
        </div>
      ) : (
        <ul className="divide-y overflow-y-auto">
          {items.map((n) => {
            const c = copy(n)
            return (
              <li key={n.id}>
                <button
                  type="button"
                  onClick={() => open(n)}
                  className="flex w-full items-start gap-3 px-4 py-3 text-left outline-none hover:bg-gray-alpha-50 kbd:focus-visible:bg-gray-alpha-100"
                >
                  <c.icon
                    className={cn(
                      "mt-0.5 size-4 shrink-0",
                      c.danger ? "text-error" : "text-secondary"
                    )}
                  />
                  <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <span
                      className={cn(
                        "text-sm font-medium break-words",
                        n.read_at && "text-secondary"
                      )}
                    >
                      {c.title}
                    </span>
                    {c.hint ? (
                      <span className="line-clamp-1 text-[13px] leading-[18px] text-secondary">
                        {c.hint}
                      </span>
                    ) : null}
                    <span className="text-xs text-subtle">
                      {formatRelative(n.created_at)}
                    </span>
                  </span>
                  {!n.read_at ? (
                    <span
                      aria-hidden
                      className="mt-1.5 size-2 shrink-0 rounded-full bg-[#007AFF]"
                    />
                  ) : null}
                </button>
              </li>
            )
          })}
        </ul>
      )}
    </div>
  )
}
