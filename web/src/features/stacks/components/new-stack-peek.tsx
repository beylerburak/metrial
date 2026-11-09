import { CheckCheckIcon, LayersIcon } from "lucide-react"
import { useState } from "react"

import { CheckboxOption } from "@/components/shared/checkbox-option"
import { SidePeekForm } from "@/components/shared/side-peek"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Spinner } from "@/components/ui/spinner"
import { ErrorLog } from "@/features/apps"
import { useMessages } from "@/i18n"

import { useCheckStack, useStackMutations } from "../hooks/use-stacks"
import { useStackError } from "../lib"
import { stacksMessages } from "../messages"
import { CheckResult } from "./check-result"
import {
  emptySourceForm,
  sourceReady,
  SourceFields,
  toEnvPayload,
  toSourceInput,
} from "./source-fields"

type NewStackPeekProps = {
  subscriptionId: number
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Right-side peek that creates a stack from pasted YAML or a file of a site's git release. */
export function NewStackPeek({
  subscriptionId,
  open,
  onOpenChange,
}: NewStackPeekProps) {
  const t = useMessages(stacksMessages)
  const f = t.form
  const { create } = useStackMutations(subscriptionId)
  const check = useCheckStack(subscriptionId)
  const stackError = useStackError()
  const [name, setName] = useState("")
  const [source, setSource] = useState(emptySourceForm)
  const [start, setStart] = useState(true)
  const [redeploy, setRedeploy] = useState(false)

  const error = create.isError
    ? stackError(create.error)
    : check.isError
      ? stackError(check.error)
      : null

  function reset() {
    setName("")
    setSource(emptySourceForm())
    setStart(true)
    setRedeploy(false)
    create.reset()
    check.reset()
  }

  return (
    <SidePeekForm
      open={open}
      onOpenChange={onOpenChange}
      icon={LayersIcon}
      title={t.new.title}
      description={t.new.description}
      submitLabel={t.new.submit}
      isPending={create.isPending}
      submitDisabled={name.trim() === "" || !sourceReady(source)}
      error={null}
      onSubmit={() =>
        create.mutateAsync({
          name: name.trim(),
          ...toSourceInput(source),
          env: toEnvPayload(source),
          start,
          ...(source.source === "git" ? { redeploy_on_deploy: redeploy } : {}),
        })
      }
      onClose={reset}
    >
      {error ? <ErrorLog message={error} /> : null}
      <Field>
        <FieldLabel htmlFor="stack-name">{f.name}</FieldLabel>
        <Input
          id="stack-name"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder={f.namePlaceholder}
          autoComplete="off"
          autoCapitalize="off"
          spellCheck={false}
          autoFocus
        />
        <FieldDescription>{f.nameHint}</FieldDescription>
      </Field>
      <SourceFields
        subscriptionId={subscriptionId}
        value={source}
        onChange={setSource}
        idPrefix="new-stack"
      />
      <div className="flex flex-col gap-3">
        <div>
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={!sourceReady(source) || check.isPending}
            onClick={() =>
              check.mutate({
                name: name.trim() || undefined,
                ...toSourceInput(source),
                env: toEnvPayload(source),
              })
            }
          >
            {check.isPending ? <Spinner /> : <CheckCheckIcon />}
            {t.check.button}
          </Button>
        </div>
        {check.data ? <CheckResult result={check.data} /> : null}
      </div>
      <div className="flex flex-col gap-4 pb-2">
        {source.source === "git" ? (
          <CheckboxOption
            checked={redeploy}
            onCheckedChange={setRedeploy}
            title={f.redeploy}
            description={f.redeployHint}
          />
        ) : null}
        <CheckboxOption
          checked={start}
          onCheckedChange={setStart}
          title={f.start}
          description={f.startHint}
        />
      </div>
    </SidePeekForm>
  )
}
