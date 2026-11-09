import { useState } from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { toast } from "sonner"

import {
  DashboardBackdrop,
  DashboardTile,
} from "@/components/shared/dashboard-tile"
import { QueryError } from "@/components/shared/query-error"
import { SectionCard } from "@/components/shared/section-card"
import { SettingsRow } from "@/components/shared/settings-rows"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Skeleton } from "@/components/ui/skeleton"
import { Spinner } from "@/components/ui/spinner"
import { Switch } from "@/components/ui/switch"
import { actionsQueryKey } from "@/features/activity"
import { useLocale, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { configure, uptime } from "../api"
import { observabilityMessages } from "../messages"
import type { UptimeConfig } from "../types"
import { Chart } from "./chart"

/**
 * Uptime of one domain: status tiles and the response-time chart, then
 * the check settings as settings rows with one Save.
 */
export function UptimePanel({ domain }: { domain: number }) {
  const t = useMessages(observabilityMessages)
  const locale = useLocale()
  const errorMessage = useErrorMessage()
  const client = useQueryClient()
  const query = useQuery({
    queryKey: ["uptime", domain],
    queryFn: () => uptime(domain),
    refetchInterval: 60000,
  })
  const [draft, setDraft] = useState<UptimeConfig | null>(null)
  const mutation = useMutation({
    mutationFn: (input: UptimeConfig) => configure(domain, input),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: ["uptime", domain] })
      void client.invalidateQueries({ queryKey: actionsQueryKey })
      setDraft(null)
      toast.success(t.saved)
    },
    onError: (error) => toast.error(errorMessage(error)),
  })
  if (query.isError) return <QueryError error={query.error} />
  const saved = query.data?.config
  const config = draft ?? saved
  if (!config) return <Skeleton className="h-64 w-full rounded-3xl" />
  const patch = (value: Partial<UptimeConfig>) =>
    setDraft({ ...config, ...value })
  const results = query.data?.results ?? []
  const last = results[0]
  const upCount = results.filter((r) => r.up).length
  const dirty =
    draft !== null && JSON.stringify(draft) !== JSON.stringify(saved)

  return (
    <div className="flex flex-col gap-8">
      <div className="flex flex-col gap-4">
        <DashboardBackdrop className="grid gap-2 sm:grid-cols-3">
          <DashboardTile
            label={t.status_}
            value={
              last ? (
                <Badge variant={last.up ? "success" : "destructive"} size="sm">
                  {last.up ? t.up : t.down}
                </Badge>
              ) : (
                <span className="text-secondary">{t.pending}</span>
              )
            }
            hint={
              last
                ? `${t.checked} ${new Date(last.checked_at).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" })}`
                : undefined
            }
          />
          <DashboardTile
            label={t.uptime}
            value={
              results.length
                ? `${((upCount / results.length) * 100).toFixed(1)}%`
                : "—"
            }
          />
          <DashboardTile
            label={t.lastResponse}
            value={last ? `${last.response_ms}` : "—"}
            hint={last ? `ms · ${last.status ?? "—"}` : undefined}
          />
        </DashboardBackdrop>
        <DashboardBackdrop>
          <Chart
            label={t.response}
            points={[...results]
              .reverse()
              .map((p) => ({ time: p.checked_at, value: p.response_ms }))}
            empty={t.empty}
            tone={last && !last.up ? "error" : "primary"}
          />
        </DashboardBackdrop>
      </div>

      <form
        onSubmit={(e) => {
          e.preventDefault()
          mutation.mutate(config)
        }}
        className="flex flex-col gap-4"
      >
        <SectionCard
          title={t.uptimeSettings}
          description={t.uptimeSettingsHint}
          variant="flat"
          as="div"
        >
          <SettingsRow
            title={t.enabled}
            description={t.enabledHint}
            action={
              <Switch
                aria-label={t.enabled}
                checked={config.enabled}
                onCheckedChange={(v) => patch({ enabled: v })}
              />
            }
          />
          <SettingsRow
            title={t.https}
            description={t.httpsHint}
            action={
              <Switch
                aria-label={t.https}
                checked={config.https}
                onCheckedChange={(v) => patch({ https: v })}
              />
            }
          />
          <SettingsRow
            title={t.expected}
            description={t.expectedHint}
            action={
              <Input
                aria-label={t.expected}
                type="number"
                required
                min={100}
                max={599}
                value={config.expected_status}
                onChange={(e) =>
                  patch({ expected_status: Number(e.target.value) })
                }
                className="w-28"
              />
            }
          />
          <SettingsRow
            title={t.timeout}
            description={t.timeoutHint}
            action={
              <Input
                aria-label={t.timeout}
                type="number"
                required
                min={100}
                max={30000}
                value={config.timeout_ms}
                onChange={(e) => patch({ timeout_ms: Number(e.target.value) })}
                className="w-28"
              />
            }
          />
        </SectionCard>
        <div className="flex items-center justify-end gap-2.5">
          <Button
            type="button"
            variant="outline"
            disabled={!dirty || mutation.isPending}
            onClick={() => setDraft(null)}
          >
            {t.reset}
          </Button>
          <Button type="submit" disabled={!dirty || mutation.isPending}>
            {mutation.isPending ? <Spinner /> : null}
            {t.save}
          </Button>
        </div>
      </form>
    </div>
  )
}
