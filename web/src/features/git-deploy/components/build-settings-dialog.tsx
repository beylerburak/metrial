import { CircleAlertIcon, SparklesIcon } from "lucide-react"
import { useState, type FormEvent } from "react"

import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Spinner } from "@/components/ui/spinner"
import { commonMessages, useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"
import { useErrorMessage } from "@/lib/use-error-message"

import { useDetectBuild } from "../hooks/use-detect-build"
import { useSaveBuildSettings } from "../hooks/use-save-build-settings"
import { rowsFrom, toInput, type VariableRow } from "../lib/build"
import { gitDeployMessages } from "../messages"
import type { BuildSettings, SiteRuntime } from "../types"
import { BuildDetectionBox } from "./build-detection-box"
import { BuildVariablesEditor } from "./build-variables-editor"

type BuildSettingsDialogProps = {
  domainId: number
  runtime: SiteRuntime
  settings: BuildSettings
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Modal form for the build command, publish directory and build variables. */
export function BuildSettingsDialog({
  open,
  onOpenChange,
  ...props
}: BuildSettingsDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      {open ? (
        <BuildSettingsForm {...props} onOpenChange={onOpenChange} />
      ) : null}
    </Dialog>
  )
}

/** Mounted per opening, so the fields start from the saved settings each time. */
function BuildSettingsForm({
  domainId,
  runtime,
  settings,
  onOpenChange,
}: Omit<BuildSettingsDialogProps, "open">) {
  const { build: t } = useMessages(gitDeployMessages)
  const common = useMessages(commonMessages)
  const errorMessage = useErrorMessage()
  const save = useSaveBuildSettings(domainId)
  const detect = useDetectBuild(domainId)
  const [command, setCommand] = useState(settings.command ?? "")
  const [publishDir, setPublishDir] = useState(settings.publish_dir)
  const [rows, setRows] = useState<VariableRow[]>(() => rowsFrom(settings))
  const busy = save.isPending
  const node = runtime === "node"

  function close() {
    if (!busy) {
      onOpenChange(false)
    }
  }

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    save.mutate(toInput(command, publishDir, rows), {
      onSuccess: () => onOpenChange(false),
    })
  }

  /** Server validation messages are specific (which variable, which rule); show them. */
  const saveError =
    save.error instanceof ApiError && save.error.status === 400
      ? save.error.message
      : save.isError
        ? errorMessage(save.error)
        : null

  return (
    <DialogContent
      className="gap-0 p-0 sm:max-w-2xl"
      onInteractOutside={(e) => busy && e.preventDefault()}
      onEscapeKeyDown={(e) => busy && e.preventDefault()}
    >
      <form onSubmit={handleSubmit} className="flex max-h-[85vh] flex-col">
        <DialogHeader className="p-5 pb-4">
          <DialogTitle>{t.title}</DialogTitle>
          <DialogDescription>{t.description}</DialogDescription>
        </DialogHeader>

        <div className="flex min-h-0 flex-col gap-5 overflow-y-auto px-5 pb-5">
          <div className="flex flex-col gap-3">
            <div>
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={detect.isPending || busy}
                onClick={() => detect.mutate()}
              >
                {detect.isPending ? <Spinner /> : <SparklesIcon />}
                {detect.isPending ? t.detecting : t.detect}
              </Button>
            </div>
            {detect.isError ? (
              <Alert variant="destructive">
                <CircleAlertIcon />
                <AlertDescription>
                  {detect.error instanceof ApiError &&
                  detect.error.status === 400
                    ? detect.error.message
                    : errorMessage(detect.error)}
                </AlertDescription>
              </Alert>
            ) : null}
            {detect.data ? (
              <BuildDetectionBox
                detection={detect.data}
                disabled={busy}
                onApply={() => {
                  setCommand(detect.data.build_command ?? "")
                  setPublishDir(detect.data.publish_dir)
                }}
              />
            ) : null}
          </div>

          <Field>
            <FieldLabel htmlFor="build-command">{t.command}</FieldLabel>
            <Input
              id="build-command"
              value={command}
              onChange={(e) => setCommand(e.target.value)}
              placeholder={t.commandPlaceholder}
              className="font-mono"
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              disabled={busy}
              autoFocus
            />
            <FieldDescription>{t.commandHint}</FieldDescription>
          </Field>
          <Field>
            <FieldLabel htmlFor="build-publish-dir">
              {node ? t.workingDir : t.publishDir}
            </FieldLabel>
            <Input
              id="build-publish-dir"
              value={publishDir}
              onChange={(e) => setPublishDir(e.target.value)}
              placeholder={t.publishDirPlaceholder}
              className="font-mono"
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              disabled={busy}
            />
            <FieldDescription>
              {node ? t.workingDirHint : t.publishDirHint}
            </FieldDescription>
          </Field>

          <div className="flex flex-col gap-2">
            <div className="flex flex-col gap-1">
              <span className="text-md font-medium">{t.variablesTitle}</span>
              <p className="text-sm text-secondary">{t.variablesHint}</p>
            </div>
            <BuildVariablesEditor
              rows={rows}
              onChange={setRows}
              disabled={busy}
            />
          </div>

          {saveError ? (
            <Alert variant="destructive">
              <CircleAlertIcon />
              <AlertDescription>{saveError}</AlertDescription>
            </Alert>
          ) : null}
        </div>

        <DialogFooter className="border-t px-5 py-4">
          <Button
            type="button"
            variant="outline"
            disabled={busy}
            onClick={close}
          >
            {common.cancel}
          </Button>
          <Button type="submit" disabled={busy}>
            {busy ? <Spinner /> : null}
            {t.submit}
          </Button>
        </DialogFooter>
      </form>
    </DialogContent>
  )
}
