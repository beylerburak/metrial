import { useState, type ReactNode } from "react"

import { MetadataSection } from "@/components/shared/metadata-grid"
import { Button } from "@/components/ui/button"
import { useIsOperator } from "@/features/auth"
import { useLatestResources } from "@/features/observability"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { useSubscriptionHealth } from "../hooks/use-subscription-health"
import { subscriptionsMessages } from "../messages"
import type { SubscriptionDetail } from "../types"
import { LimitsDialog } from "./limits-dialog"

const BYTES_PER_MB = 1024 * 1024

/** Overview group: what the project uses of its memory, CPU and disk limits; operators change them. */
export function ProjectLimits({
  subscription: s,
  readOnly,
}: {
  subscription: SubscriptionDetail
  readOnly: boolean
}) {
  const { limits: t } = useMessages(subscriptionsMessages)
  const { formatMegabytes, formatNumber } = useFormatters()
  const isOperator = useIsOperator()
  const usage = useLatestResources(s.id)
  const disk = useSubscriptionHealth(s.id).data?.disk.used_bytes ?? null
  const [editing, setEditing] = useState(false)

  const cores = (percent: number) => formatNumber(percent / 100)
  function value(
    limit: number,
    own: number | null,
    used: number | null,
    amount: (n: number) => string,
    withUnit: (text: string, n: number) => string = (text) => text
  ): ReactNode {
    const note =
      s.plan_id === null ? null : own === null ? t.fromPlan : t.ownValue
    const max = limit > 0 ? withUnit(amount(limit), limit) : t.unlimited
    return (
      <span className="flex flex-col">
        <span className="tabular-nums">
          {used === null
            ? max
            : limit > 0
              ? t.usedOf(amount(used), max)
              : t.usedUnlimited(withUnit(amount(used), used))}
        </span>
        {note ? (
          <span className="text-[13px] leading-[18px] text-secondary">
            {note}
          </span>
        ) : null}
      </span>
    )
  }

  return (
    <>
      <MetadataSection
        title={t.title}
        actions={
          isOperator && !readOnly ? (
            <Button
              variant="outline"
              size="sm"
              onClick={() => setEditing(true)}
            >
              {t.change}
            </Button>
          ) : undefined
        }
        items={[
          {
            label: t.memory,
            value: value(
              s.plan.memory_mb,
              s.own_limits.memory_mb,
              usage ? usage.memory_bytes / BYTES_PER_MB : null,
              formatMegabytes
            ),
          },
          {
            label: t.cpu,
            value: value(
              s.plan.cpu_percent,
              s.own_limits.cpu_percent,
              usage ? usage.cpu_percent : null,
              cores,
              (text, percent) => t.cores(text, percent === 100)
            ),
          },
          {
            label: t.disk,
            value: value(
              s.plan.disk_mb,
              s.own_limits.disk_mb,
              disk === null ? null : disk / BYTES_PER_MB,
              formatMegabytes
            ),
          },
        ]}
      />
      {editing ? (
        <LimitsDialog projectId={s.id} onClose={() => setEditing(false)} />
      ) : null}
    </>
  )
}
