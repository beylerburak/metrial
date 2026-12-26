import { RefreshCwIcon, TriangleAlertIcon } from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { GithubMark } from "@/components/brand"
import { Callout } from "@/components/shared/callout"
import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { REPO_URL } from "@/lib/project-links"
import { useErrorMessage } from "@/lib/use-error-message"
import { useFormatters } from "@/lib/use-formatters"

import {
  useCheckUpdates,
  useInstallUpdate,
  useSetUpdateChecks,
} from "../hooks/use-updates"
import { updatesMessages } from "../messages"
import type { UpdatesView } from "../types"

/** Installed version, what to do about a newer one, and the daily-check switch. */
export function UpdateStatus({ view }: { view: UpdatesView }) {
  const t = useMessages(updatesMessages)
  const { formatDay, formatRelative } = useFormatters()
  const errorMessage = useErrorMessage()
  const [confirming, setConfirming] = useState(false)
  const check = useCheckUpdates()
  const install = useInstallUpdate()
  const daily = useSetUpdateChecks()

  const { current, latest, run } = view
  const running = run?.state === "running" ? run : null
  const available = view.available ? latest : null
  const installable = view.can_install ? available : null
  const failed =
    run?.state === "failed" && run.version !== current.version ? run : null
  const onError = (error: unknown) => toast.error(errorMessage(error))

  const about = [
    current.commit,
    current.built ? t.built(formatDay(current.built)) : null,
  ]
    .filter(Boolean)
    .join(" · ")

  const askToUpdate = () => {
    install.reset()
    setConfirming(true)
  }

  return (
    <div className="flex flex-col gap-4">
      {failed ? (
        <Callout
          icon={TriangleAlertIcon}
          variant="warning"
          lead={t.failed(failed.version, current.version)}
          action={
            installable ? (
              <Button variant="outline" size="sm" onClick={askToUpdate}>
                {t.tryAgain}
              </Button>
            ) : null
          }
        >
          {failed.error}
        </Callout>
      ) : null}

      <SettingsRows>
        <SettingsRow
          title={
            <span className="flex flex-wrap items-baseline gap-x-2 tabular-nums">
              {t.version(current.version)}
              {about ? (
                <span className="text-[13px] font-normal text-secondary">
                  {about}
                </span>
              ) : null}
            </span>
          }
          description={
            <div role="status" className="mt-1 flex flex-col gap-0.5">
              {running ? (
                <p className="flex items-center gap-2 text-foreground">
                  <Spinner />
                  {t.updating(running.version)}
                </p>
              ) : available ? (
                <p>
                  <span className="font-medium text-foreground">
                    {t.available(available.version)}
                  </span>
                  {" · "}
                  {t.released(formatDay(available.date))}
                </p>
              ) : view.check_error ? null : (
                <p>
                  <span className="font-medium text-foreground">
                    {t.upToDate}
                  </span>
                  {" · "}
                  {view.checked_at
                    ? t.checked(formatRelative(view.checked_at))
                    : t.notChecked}
                </p>
              )}
              {view.check_error && !running ? (
                <p>
                  {t.checkFailed}: {view.check_error}
                </p>
              ) : null}
            </div>
          }
          action={
            installable || (running && view.can_install) ? (
              <Button disabled={!!running} onClick={askToUpdate}>
                {t.updateNow}
              </Button>
            ) : (
              <Button
                variant="outline"
                disabled={!!running || check.isPending}
                onClick={() => check.mutate(undefined, { onError })}
              >
                {check.isPending ? <Spinner /> : <RefreshCwIcon />}
                {t.checkNow}
              </Button>
            )
          }
        />
        <SettingsRow
          title={<span id="daily-check">{t.dailyTitle}</span>}
          description={t.dailyHelp}
          action={
            <Switch
              aria-labelledby="daily-check"
              checked={daily.isPending ? daily.variables : view.check_enabled}
              disabled={!!running || daily.isPending}
              onCheckedChange={(enabled) => daily.mutate(enabled, { onError })}
            />
          }
        />
        <SettingsRow
          title={t.projectTitle}
          description={t.projectHelp}
          action={
            <Button variant="outline" asChild>
              <a href={REPO_URL} target="_blank" rel="noreferrer">
                <GithubMark />
                {t.star}
              </a>
            </Button>
          }
        />
      </SettingsRows>

      <ConfirmDialog
        open={confirming && !!installable && !running}
        onOpenChange={setConfirming}
        title={t.confirmTitle(installable?.version ?? "")}
        description={t.confirmText}
        submitLabel={t.updateNow}
        isPending={install.isPending}
        error={install.error ? errorMessage(install.error) : null}
        onConfirm={() => {
          if (!installable) return
          install.mutate(installable.version, {
            onSuccess: () => setConfirming(false),
          })
        }}
      />
    </div>
  )
}
