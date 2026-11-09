import { useState } from "react"

import { FormDialog } from "@/components/shared/form-dialog"
import {
  Field,
  FieldDescription,
  FieldLabel,
  FieldTitle,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useProcessMutations } from "../hooks/use-apps"
import { appsMessages } from "../messages"
import type { App, ProcessChange, ProcessView } from "../types"
import { EnvEditor, toEnv, toRows, type EnvRow } from "./env-editor"
import {
  RoutesEditor,
  toProcessRoutes,
  toRouteRows,
  type RouteRow,
} from "./routes-editor"

/** Same rule as the server: `^[a-z]([a-z0-9-]{0,30}[a-z0-9])?$`, no `--`. */
const NAME_RE = /^[a-z]([a-z0-9-]{0,30}[a-z0-9])?$/

export function validProcessName(name: string) {
  return NAME_RE.test(name) && !name.includes("--")
}

type ProcessDialogProps = {
  app: App
  /** The process to edit; omit to add one. */
  process?: ProcessView
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Add or edit one extra process of a Node.js site (mount it fresh per open). */
export function ProcessDialog({
  app,
  process,
  open,
  onOpenChange,
}: ProcessDialogProps) {
  const t = useMessages(appsMessages).processes
  const d = t.dialog
  const { set } = useProcessMutations(app.subscription_id)
  const errorMessage = useErrorMessage()
  const editing = process !== undefined

  const [name, setName] = useState(process?.name ?? "")
  const [command, setCommand] = useState(process?.command ?? "")
  const [workdir, setWorkdir] = useState(process?.workdir ?? "")
  const [ownPort, setOwnPort] = useState(
    process ? process.port !== null : false
  )
  const [routes, setRoutes] = useState<RouteRow[]>(() =>
    toRouteRows(process?.routes ?? [])
  )
  const [env, setEnv] = useState<EnvRow[]>(() => toRows(process?.env ?? []))

  const nameOk = editing || validProcessName(name)
  const canSubmit = nameOk && command.trim() !== ""

  function toChange(): ProcessChange {
    return {
      command: command.trim(),
      workdir: workdir.trim() || app.workdir,
      env: toEnv(env),
      port: ownPort,
      routes: ownPort ? toProcessRoutes(routes) : [],
    }
  }

  function close(next: boolean) {
    onOpenChange(next)
    if (!next) set.reset()
  }

  return (
    <FormDialog
      open={open}
      onOpenChange={close}
      title={editing ? d.editTitle(process.name) : d.addTitle}
      description={d.description}
      submitLabel={editing ? d.save : d.create}
      disabled={!canSubmit}
      isPending={set.isPending}
      error={set.isError ? errorMessage(set.error) : null}
      onSubmit={() =>
        set.mutate(
          {
            domainId: app.domain_id,
            name: editing ? process.name : name,
            change: toChange(),
          },
          { onSuccess: () => close(false) }
        )
      }
    >
      <Field data-invalid={name !== "" && !nameOk ? true : undefined}>
        <FieldLabel htmlFor="process-name">{d.name}</FieldLabel>
        <Input
          id="process-name"
          value={name}
          onChange={(e) => setName(e.target.value.toLowerCase())}
          disabled={editing}
          placeholder="worker"
          autoComplete="off"
          spellCheck={false}
          aria-invalid={name !== "" && !nameOk ? true : undefined}
          autoFocus={!editing}
          required
        />
        {editing ? null : <FieldDescription>{d.nameHint}</FieldDescription>}
      </Field>
      <Field>
        <FieldLabel htmlFor="process-command">{d.command}</FieldLabel>
        <Input
          id="process-command"
          value={command}
          onChange={(e) => setCommand(e.target.value)}
          className="font-mono"
          placeholder="node worker.js"
          autoComplete="off"
          spellCheck={false}
          autoFocus={editing}
          required
        />
        <FieldDescription>{d.commandHint}</FieldDescription>
      </Field>
      <Field>
        <FieldLabel htmlFor="process-workdir">{d.workdir}</FieldLabel>
        <Input
          id="process-workdir"
          value={workdir}
          onChange={(e) => setWorkdir(e.target.value)}
          className="font-mono"
          placeholder={app.workdir}
          autoComplete="off"
          spellCheck={false}
        />
        <FieldDescription>{d.workdirHint(app.workdir)}</FieldDescription>
      </Field>
      <Field
        orientation="horizontal"
        className="items-center justify-between gap-6"
      >
        <div className="flex flex-col gap-1">
          <FieldLabel htmlFor="process-port">{d.ownPort}</FieldLabel>
          <FieldDescription>{d.ownPortHint}</FieldDescription>
        </div>
        <Switch
          id="process-port"
          checked={ownPort}
          onCheckedChange={setOwnPort}
        />
      </Field>
      <Field>
        <FieldTitle>{d.routes}</FieldTitle>
        <FieldDescription>
          {ownPort ? d.routesHint : d.routesNeedPort}
        </FieldDescription>
        <RoutesEditor rows={routes} onChange={setRoutes} disabled={!ownPort} />
      </Field>
      <Field>
        <FieldTitle>{d.env}</FieldTitle>
        <FieldDescription>{d.envHint}</FieldDescription>
        <EnvEditor rows={env} onChange={setEnv} />
      </Field>
    </FormDialog>
  )
}
