import { CircleAlertIcon, ChevronDownIcon, RefreshCwIcon } from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { MetadataSection } from "@/components/shared/metadata-grid"
import { SectionCard } from "@/components/shared/section-card"
import { SettingsRow } from "@/components/shared/settings-rows"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  useCloudflare,
  useRefreshCloudflare,
  useSetCloudflare,
} from "../hooks/use-cloudflare"
import { cloudflareMessages } from "../messages"

export function CloudflareSection() {
  const t = useMessages(cloudflareMessages)
  const errorMessage = useErrorMessage()
  const { formatDateTime } = useFormatters()
  const query = useCloudflare()
  const save = useSetCloudflare()
  const refresh = useRefreshCloudflare()
  const [showRanges, setShowRanges] = useState(false)
  const header = { title: t.sectionTitle, description: t.sectionDescription }
  const v = query.data

  if (query.error) {
    return (
      <SectionCard as="div" variant="flat" {...header}>
        <Alert variant="destructive" role="alert">
          <CircleAlertIcon />
          <AlertDescription>{errorMessage(query.error)}</AlertDescription>
        </Alert>
      </SectionCard>
    )
  }
  if (!v) {
    return (
      <SectionCard as="div" variant="flat" {...header}>
        <p className="text-sm text-secondary">{t.loading}</p>
      </SectionCard>
    )
  }

  const change = (body: { enabled?: boolean; auto_refresh?: boolean }) =>
    save.mutate(body, {
      onSuccess: () => toast.success(t.saved),
      onError: (e) => toast.error(errorMessage(e)),
    })
  const doRefresh = () =>
    refresh.mutate(undefined, {
      onSuccess: () => toast.success(t.refreshed),
      onError: (e) => toast.error(errorMessage(e)),
    })

  return (
    <>
      <SectionCard as="div" variant="flat" {...header}>
        <SettingsRow
          title={t.enabled}
          description={t.enabledDescription}
          action={
            <Switch
              aria-label={t.enabled}
              checked={v.enabled}
              disabled={save.isPending}
              onCheckedChange={(enabled) => change({ enabled })}
            />
          }
        />
        <SettingsRow
          title={t.autoRefresh}
          description={t.autoRefreshDescription}
          action={
            <Switch
              aria-label={t.autoRefresh}
              checked={v.auto_refresh}
              disabled={save.isPending}
              onCheckedChange={(auto_refresh) => change({ auto_refresh })}
            />
          }
        />
      </SectionCard>
      <MetadataSection
        actions={
          <Button
            variant="outline"
            onClick={doRefresh}
            disabled={refresh.isPending}
          >
            {refresh.isPending ? <Spinner /> : <RefreshCwIcon />}
            {t.refresh}
          </Button>
        }
        items={[
          {
            label: t.status,
            value: (
              <span className="flex flex-col items-start gap-1">
                <Badge size="sm" variant={v.enabled ? "success" : "secondary"}>
                  {v.enabled ? t.on : t.off}
                </Badge>
                {v.apply_error ? (
                  <span className="text-error">
                    {t.applyError(v.apply_error)}
                  </span>
                ) : (
                  <span className="text-secondary">
                    {v.applied_at
                      ? t.appliedAt(formatDateTime(v.applied_at))
                      : t.notApplied}
                  </span>
                )}
              </span>
            ),
          },
          {
            label: t.source,
            value:
              v.source === "fetched" ? t.fetched : t.shipped(v.shipped_version),
          },
          {
            label: t.ranges,
            value: t.rangesValue(v.ranges_v4.length, v.ranges_v6.length),
          },
          {
            label: t.lastRefresh,
            value: (
              <span className="flex flex-col gap-1">
                <span>
                  {v.refreshed_at ? formatDateTime(v.refreshed_at) : t.never}
                </span>
                {v.refresh_attempted_at && (
                  <span className="text-secondary">
                    {t.attempted(formatDateTime(v.refresh_attempted_at))}
                  </span>
                )}
                {v.refresh_error && (
                  <span className="text-error">
                    {t.refreshError(v.refresh_error)}
                  </span>
                )}
              </span>
            ),
          },
          { label: t.header, value: <code>{v.header}</code> },
          { label: t.configFile, value: <code>{v.config_path}</code> },
        ]}
      />
      <section className="flex min-w-0 flex-col gap-2">
        <div>
          <Button
            variant="ghost"
            size="sm"
            aria-expanded={showRanges}
            onClick={() => setShowRanges((s) => !s)}
          >
            <ChevronDownIcon
              className={
                showRanges
                  ? "rotate-180 transition-transform"
                  : "transition-transform"
              }
            />
            {showRanges ? t.hideRanges : t.showRanges}
          </Button>
        </div>
        {showRanges && (
          <ul className="m-0 grid list-none grid-cols-1 gap-x-8 gap-y-1 p-0 font-mono text-[13px] sm:grid-cols-2 lg:grid-cols-3">
            {[...v.ranges_v4, ...v.ranges_v6].map((r) => (
              <li key={r}>{r}</li>
            ))}
          </ul>
        )}
      </section>
    </>
  )
}
