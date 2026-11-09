import { useState } from "react"

import { Checkbox } from "@/components/ui/checkbox"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"

import { modeOctal } from "../../lib/format"
import { filesMessages } from "../../messages"
import { FormDialog } from "@/components/shared/form-dialog"

type ChmodDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  name: string
  mode: number
  isPending: boolean
  error?: string | null
  onSubmit: (octal: string) => void
}

const OCTAL = /^[0-7]{3}$/

/** Read/write/execute grid for owner, group and others, synced with the octal value. */
export function ChmodDialog(props: ChmodDialogProps) {
  return props.open ? <ChmodDialogBody {...props} /> : null
}

function ChmodDialogBody({
  open,
  onOpenChange,
  name,
  mode,
  isPending,
  error,
  onSubmit,
}: ChmodDialogProps) {
  const t = useMessages(filesMessages).dialogs
  const [octal, setOctal] = useState(modeOctal(mode))
  const valid = OCTAL.test(octal)
  const bits = valid ? parseInt(octal, 8) : 0
  const who = [t.chmod.owner, t.chmod.group, t.chmod.others]
  const what = [t.chmod.read, t.chmod.write, t.chmod.execute]

  function toggle(bit: number, on: boolean) {
    setOctal(modeOctal(on ? bits | bit : bits & ~bit))
  }

  return (
    <FormDialog
      open={open}
      onOpenChange={onOpenChange}
      title={t.chmod.title}
      description={t.chmod.description(name)}
      submitLabel={t.chmod.submit}
      disabled={!valid}
      isPending={isPending}
      error={error}
      onSubmit={() => onSubmit(octal)}
    >
      <div
        role="grid"
        className="grid grid-cols-[1fr_repeat(3,4.5rem)] items-center gap-y-3 rounded-card-inner border border-gray-alpha-150 bg-gray-alpha-50 px-4 py-3 text-sm"
      >
        <span />
        {what.map((label) => (
          <span
            key={label}
            className="text-center text-caption text-muted-foreground"
          >
            {label}
          </span>
        ))}
        {who.map((label, row) => (
          <div key={label} role="row" className="contents">
            <span className="font-medium">{label}</span>
            {what.map((action, col) => {
              const bit = 0o400 >> (row * 3 + col)
              return (
                <span key={action} className="flex justify-center">
                  <Checkbox
                    checked={valid && (bits & bit) !== 0}
                    disabled={!valid}
                    onCheckedChange={(on) => toggle(bit, on === true)}
                    aria-label={`${label} ${action}`}
                  />
                </span>
              )
            })}
          </div>
        ))}
      </div>
      <Field>
        <FieldLabel htmlFor="chmod-octal">{t.chmod.octal}</FieldLabel>
        <Input
          id="chmod-octal"
          value={octal}
          onChange={(event) => setOctal(event.target.value.trim())}
          className="w-24 tabular-nums"
          inputMode="numeric"
          maxLength={3}
          aria-invalid={!valid}
          autoComplete="off"
        />
        {!valid ? (
          <FieldDescription className="text-error">
            {t.invalidMode}
          </FieldDescription>
        ) : null}
      </Field>
    </FormDialog>
  )
}
