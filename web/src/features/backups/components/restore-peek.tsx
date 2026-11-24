import { ArchiveRestoreIcon, TriangleAlertIcon } from "lucide-react"
import { useState } from "react"

import { Callout } from "@/components/shared/callout"
import { FormSection } from "@/components/shared/form-section"
import { SegmentedControl } from "@/components/shared/segmented-control"
import { SidePeekForm } from "@/components/shared/side-peek"
import { Checkbox } from "@/components/ui/checkbox"
import {
  Field,
  FieldDescription,
  FieldLabel,
  FieldTitle,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useIsOperator } from "@/features/auth"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useRestoreBackup, useSubscriptionOptions } from "../hooks/use-backups"
import { backupsMessages } from "../messages"
import type { Backup, Restored, RestoreMode } from "../types"

/** Database passwords as `{ "engine:name": "secret" }`; anything else is rejected. */
function parsePasswords(raw: string): Record<string, string> | null {
  try {
    const value: unknown = JSON.parse(raw || "{}")
    if (
      !value ||
      Array.isArray(value) ||
      typeof value !== "object" ||
      Object.values(value).some((v) => typeof v !== "string")
    )
      return null
    return value as Record<string, string>
  } catch {
    return null
  }
}

type Props = {
  backup: Backup | null
  onClose: () => void
  onRestored: (result: Restored) => void
}

export function RestorePeek({ backup, onClose, onRestored }: Props) {
  const t = useMessages(backupsMessages)
  const isOperator = useIsOperator()
  const errorMessage = useErrorMessage()
  const subscriptions = useSubscriptionOptions()
  const restore = useRestoreBackup()
  const [mode, setMode] = useState<RestoreMode>("files")
  const [database, setDatabase] = useState("")
  const [mailbox, setMailbox] = useState("")
  const databases = backup?.manifest?.databases?.map((d) => d.name) ?? []
  const mailboxes = backup?.manifest?.mailboxes ?? []
  const missing =
    (mode === "database" && !database) || (mode === "mail" && !mailbox)
  const [formError, setFormError] = useState<string | null>(null)
  const p = t.restorePeek
  const error =
    formError ?? (restore.error ? errorMessage(restore.error) : undefined)

  return (
    <SidePeekForm
      open={!!backup}
      onOpenChange={(open) => {
        if (open) return
        restore.reset()
        setFormError(null)
        setMode("files")
        setDatabase("")
        setMailbox("")
        onClose()
      }}
      icon={ArchiveRestoreIcon}
      title={p.title}
      description={`${p.noteLead} ${p.noteBody}`}
      submitLabel={p.submit}
      isPending={restore.isPending}
      submitDisabled={missing}
      error={error}
      onSubmit={async (form) => {
        if (!backup) return
        setFormError(null)
        const passwords = parsePasswords(String(form.get("passwords") ?? ""))
        if (!passwords) {
          setFormError(p.invalidPasswords)
          throw new Error(p.invalidPasswords)
        }
        const result = await restore.mutateAsync({
          id: backup.id,
          subscription_id: Number(form.get("subscription")),
          confirm: String(form.get("domain")),
          path:
            mode === "files" ? String(form.get("path") || "") || null : null,
          safety_snapshot: form.get("safety") === "on",
          mode,
          database: mode === "database" ? database || null : null,
          mailbox: mode === "mail" ? mailbox || null : null,
          clone_domain: String(form.get("clone") || "") || null,
          passwords,
        })
        onRestored(result)
      }}
    >
      <Callout variant="caution" icon={TriangleAlertIcon} lead={p.noteLead}>
        {p.noteBody}
      </Callout>
      <FormSection title={p.what}>
        <Field>
          <FieldTitle>{p.mode}</FieldTitle>
          <SegmentedControl<RestoreMode>
            aria-label={p.mode}
            value={mode}
            onValueChange={setMode}
            fullWidth
            options={[
              { value: "files", label: p.files },
              { value: "database", label: p.database },
              { value: "mail", label: p.mail },
              ...(isOperator
                ? [{ value: "full" as const, label: p.full }]
                : []),
            ]}
          />
        </Field>
        {mode === "files" ? (
          <Field>
            <FieldLabel htmlFor="restore-path">{p.path}</FieldLabel>
            <Input
              id="restore-path"
              name="path"
              placeholder="httpdocs/index.html"
            />
            <FieldDescription>{p.pathHint}</FieldDescription>
          </Field>
        ) : null}
        {mode === "database" ? (
          <PickOrType
            id="restore-database"
            label={p.databaseName}
            placeholder={p.databasePlaceholder}
            empty={p.noDatabases}
            options={databases}
            value={database}
            onChange={setDatabase}
            known={!!backup?.manifest?.databases}
          />
        ) : null}
        {mode === "mail" ? (
          <PickOrType
            id="restore-mailbox"
            label={p.mailbox}
            placeholder={p.mailboxPlaceholder}
            empty={p.noMailboxes}
            options={mailboxes}
            value={mailbox}
            onChange={setMailbox}
            known={!!backup?.manifest?.mailboxes}
          />
        ) : null}
        {mode === "database" || mode === "full" ? (
          <Field>
            <FieldLabel htmlFor="restore-passwords">{p.passwords}</FieldLabel>
            <Input
              id="restore-passwords"
              name="passwords"
              type="password"
              autoComplete="off"
              placeholder="{}"
            />
          </Field>
        ) : null}
      </FormSection>
      <FormSection title={p.where}>
        <Field>
          <FieldLabel htmlFor="restore-subscription">
            {p.subscription}
          </FieldLabel>
          <Select
            // Remount once the list arrives so the default can be selected.
            key={`${backup?.id}-${subscriptions.data ? "ready" : "loading"}`}
            name="subscription"
            required
            defaultValue={backup ? String(backup.subscription_id) : undefined}
          >
            <SelectTrigger id="restore-subscription">
              <SelectValue placeholder={p.subscriptionPlaceholder} />
            </SelectTrigger>
            <SelectContent>
              {subscriptions.data?.map((s) => (
                <SelectItem key={s.id} value={String(s.id)}>
                  {s.domain}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>
        <Field>
          <FieldLabel htmlFor="restore-domain">{p.confirmDomain}</FieldLabel>
          <Input
            id="restore-domain"
            name="domain"
            required
            autoComplete="off"
          />
        </Field>
        {isOperator ? (
          <Field>
            <FieldLabel htmlFor="restore-clone">{p.clone}</FieldLabel>
            <Input id="restore-clone" name="clone" />
          </Field>
        ) : null}
        <Field orientation="horizontal">
          <Checkbox id="restore-safety" name="safety" defaultChecked />
          <Label htmlFor="restore-safety">{p.safety}</Label>
        </Field>
      </FormSection>
    </SidePeekForm>
  )
}

/** A select over what the backup's manifest lists; free text when the list isn't available. */
function PickOrType({
  id,
  label,
  placeholder,
  empty,
  options,
  value,
  onChange,
  known,
}: {
  id: string
  label: string
  placeholder: string
  empty: string
  options: string[]
  value: string
  onChange: (value: string) => void
  known: boolean
}) {
  if (!known)
    return (
      <Field>
        <FieldLabel htmlFor={id}>{label}</FieldLabel>
        <Input
          id={id}
          required
          value={value}
          onChange={(e) => onChange(e.target.value)}
          autoComplete="off"
        />
      </Field>
    )
  return (
    <Field>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      {options.length === 0 ? (
        <FieldDescription>{empty}</FieldDescription>
      ) : (
        <Select value={value} onValueChange={onChange}>
          <SelectTrigger id={id}>
            <SelectValue placeholder={placeholder} />
          </SelectTrigger>
          <SelectContent>
            {options.map((name) => (
              <SelectItem key={name} value={name}>
                {name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      )}
    </Field>
  )
}
