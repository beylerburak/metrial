import {
  CircleAlertIcon,
  CircleCheckIcon,
  OctagonAlertIcon,
  TriangleAlertIcon,
} from "lucide-react"
import { useState } from "react"
import { Link } from "react-router"

import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import {
  attentionMessages,
  attentionPath,
  useAttention,
} from "@/features/attention"
import { useRecordPath } from "@/features/subscriptions"
import { useLocalizedPath, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { workspaceMessages } from "../messages"
import { HeaderButton } from "./header-button"

/** The popover lists at most this many items; the rest is "N more". */
const MAX_ITEMS = 8

/**
 * "Is anything wrong?" for admins and staff, left of Search: green "All good", amber "N
 * issues" (warnings only) or red (any critical). The icon carries the state as well as the
 * colour. Opens the most severe items, each linking to its subscription tab. Polled every 60 s.
 */
export function StatusPill() {
  const { header } = useMessages(workspaceMessages)
  const t = header.status
  const attention = useMessages(attentionMessages)
  const localize = useLocalizedPath()
  const recordPath = useRecordPath()
  const [open, setOpen] = useState(false)
  const query = useAttention()

  if (!query.data) return null
  const { items, counts } = query.data
  const total = counts.critical + counts.warning
  const tone = counts.critical > 0 ? "critical" : total > 0 ? "warning" : "good"
  const Icon = tone === "good" ? CircleCheckIcon : CircleAlertIcon
  const label = total === 0 ? t.allGood : t.issues(total)
  const shown = items.slice(0, MAX_ITEMS)

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <HeaderButton aria-label={`${t.title}: ${label}`}>
          <Icon
            aria-hidden
            strokeWidth={1.5}
            className={cn(
              tone === "good" && "text-status-good",
              tone === "warning" && "text-status-warning",
              tone === "critical" && "text-error"
            )}
          />
          {label}
        </HeaderButton>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        sideOffset={8}
        className="w-96 gap-0 overflow-hidden rounded-xl bg-popover p-0 backdrop-blur-none"
      >
        <div className="px-4 pt-3 pb-2 text-sm font-medium">{t.title}</div>
        {shown.length === 0 ? (
          <p className="px-4 pb-3 text-[13px] leading-[18px] text-secondary">
            {attention.allClearHint}
          </p>
        ) : (
          <ul className="flex max-h-[28rem] flex-col overflow-y-auto px-1.5 pb-1.5">
            {shown.map((item) => (
              <li
                key={`${item.kind}|${item.label}|${item.domain_id}|${item.deployment_id}|${item.notification_id}`}
              >
                <Link
                  to={localize(attentionPath(item, recordPath))}
                  onClick={() => setOpen(false)}
                  className="flex items-start gap-2 rounded-lg px-2.5 py-1.5 focus-ring hover:bg-gray-alpha-100 active:bg-gray-alpha-150"
                >
                  {item.severity === "critical" ? (
                    <OctagonAlertIcon
                      aria-hidden
                      strokeWidth={1.5}
                      className="mt-px size-[18px] shrink-0 text-error"
                    />
                  ) : (
                    <TriangleAlertIcon
                      aria-hidden
                      strokeWidth={1.5}
                      className="mt-px size-[18px] shrink-0 text-status-warning"
                    />
                  )}
                  <span className="flex min-w-0 flex-col">
                    <span className="line-clamp-1 text-sm font-medium">
                      {attention.kinds[item.kind]?.(item) ?? attention.other}
                    </span>
                    <span className="line-clamp-1 text-[13px] leading-[18px] text-secondary">
                      {[
                        item.label,
                        item.subscription_domain !== item.label
                          ? item.subscription_domain
                          : null,
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </span>
                  </span>
                </Link>
              </li>
            ))}
          </ul>
        )}
        <div className="flex items-center justify-between gap-3 border-t px-4 py-2.5 text-[13px] leading-[18px]">
          <span className="text-secondary">
            {items.length > MAX_ITEMS ? t.more(items.length - MAX_ITEMS) : ""}
          </span>
          <Link
            to={localize("/")}
            onClick={() => setOpen(false)}
            className="font-medium underline-offset-2 hover:underline"
          >
            {t.openOverview}
          </Link>
        </div>
      </PopoverContent>
    </Popover>
  )
}
