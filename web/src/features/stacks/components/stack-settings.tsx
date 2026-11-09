import { Trash2Icon } from "lucide-react"
import { useState } from "react"

import { ConfirmDeleteDialog } from "@/components/shared/confirm-delete-dialog"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { Switch } from "@/components/ui/switch"
import { ErrorLog } from "@/features/apps"
import { commonMessages, useMessages } from "@/i18n"

import { useStackMutations } from "../hooks/use-stacks"
import { useStackError } from "../lib"
import { stacksMessages } from "../messages"
import type { Stack } from "../types"
import {
  SourceFields,
  sourceReady,
  toEnvPayload,
  toSourceForm,
  toSourceInput,
} from "./source-fields"

/** Edit source, environment and redeploy switch; saving rebuilds a running stack. Also removal. */
export function StackSettings({
  stack,
  onRemoved,
}: {
  stack: Stack
  onRemoved: () => void
}) {
  const t = useMessages(stacksMessages)
  const common = useMessages(commonMessages)
  const s = t.settings
  const { update, remove } = useStackMutations(stack.subscription_id)
  const stackError = useStackError()
  const [form, setForm] = useState(() => toSourceForm(stack))
  const [redeploy, setRedeploy] = useState(stack.redeploy_on_deploy)
  const [removing, setRemoving] = useState(false)

  function submit(event: React.FormEvent) {
    event.preventDefault()
    update.mutate({
      id: stack.id,
      change: {
        ...toSourceInput(form),
        env: toEnvPayload(form),
        redeploy_on_deploy: redeploy,
      },
    })
  }

  return (
    <div className="flex flex-col gap-8">
      <form onSubmit={submit} className="flex flex-col gap-4">
        {update.isError ? (
          <ErrorLog message={stackError(update.error)} />
        ) : null}
        <SourceFields
          subscriptionId={stack.subscription_id}
          value={form}
          onChange={setForm}
          idPrefix={`stack-${stack.id}`}
        />
        <SettingsRows>
          <SettingsRow
            title={s.redeploy}
            description={s.redeployHint}
            action={
              <Switch
                aria-label={s.redeploy}
                checked={redeploy}
                onCheckedChange={setRedeploy}
              />
            }
          />
        </SettingsRows>
        {stack.running ? (
          <p className="text-[13px] leading-[18px] text-secondary">
            {s.rebuildHint}
          </p>
        ) : null}
        <div>
          <Button
            type="submit"
            disabled={update.isPending || !sourceReady(form)}
          >
            {update.isPending ? <Spinner /> : null}
            {common.save}
          </Button>
        </div>
      </form>

      <SettingsRows>
        <SettingsRow
          title={s.removeTitle}
          description={s.removeHint}
          action={
            <Button variant="destructive" onClick={() => setRemoving(true)}>
              <Trash2Icon />
              {s.remove}
            </Button>
          }
        />
      </SettingsRows>
      <ConfirmDeleteDialog
        open={removing}
        onOpenChange={(next) => {
          setRemoving(next)
          if (!next) remove.reset()
        }}
        title={s.removeDialog.title}
        description={s.removeDialog.description}
        consequences={s.removeDialog.consequences}
        confirmValue={stack.name}
        confirmLabel={s.removeDialog.confirm(stack.name)}
        submitLabel={s.removeDialog.submit}
        isPending={remove.isPending}
        error={remove.isError ? stackError(remove.error) : null}
        onConfirm={() =>
          remove.mutate(
            { id: stack.id, confirm: stack.name },
            {
              onSuccess: () => {
                setRemoving(false)
                onRemoved()
              },
            }
          )
        }
      />
    </div>
  )
}
