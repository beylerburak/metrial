import { useState } from "react"
import { toast } from "sonner"

import { FormDialog } from "@/components/shared/form-dialog"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useSaveSiteBuild } from "../hooks/use-builds"
import { buildsMessages } from "../messages"
import type { SiteBuild } from "../types"

const MIN_MB = 256

/** Admin dialog: the site's build memory in MB, or back to the server default. */
export function BuildMemoryDialog({
  build,
  open,
  onOpenChange,
}: {
  build: SiteBuild
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const { memory: t } = useMessages(buildsMessages)
  const errorMessage = useErrorMessage()
  const save = useSaveSiteBuild(build.domain_id)
  const [value, setValue] = useState(
    String(build.memory_mb ?? build.effective_mb)
  )

  function submit(memoryMb: number | null) {
    save.mutate(memoryMb, {
      onSuccess: () => {
        toast.success(memoryMb === null ? t.reset : t.saved)
        onOpenChange(false)
      },
    })
  }

  const parsed = Number(value)
  const valid = Number.isInteger(parsed) && parsed >= MIN_MB

  return (
    <FormDialog
      open={open}
      onOpenChange={onOpenChange}
      title={t.title}
      description={t.description}
      submitLabel={t.save}
      disabled={!valid}
      isPending={save.isPending}
      error={save.isError ? errorMessage(save.error) : null}
      onSubmit={() => submit(parsed)}
    >
      <Field>
        <FieldLabel htmlFor="build-memory">{t.field}</FieldLabel>
        <Input
          id="build-memory"
          type="number"
          min={MIN_MB}
          step={64}
          value={value}
          onChange={(e) => setValue(e.target.value)}
        />
        <FieldDescription>{t.hint(MIN_MB)}</FieldDescription>
      </Field>
      {build.memory_mb !== null ? (
        <div>
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={save.isPending}
            onClick={() => submit(null)}
          >
            {t.useDefault}
          </Button>
        </div>
      ) : null}
    </FormDialog>
  )
}
