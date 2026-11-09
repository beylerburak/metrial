import { CircleAlertIcon } from "lucide-react"
import { useMemo, useState, type FormEvent, type ReactNode } from "react"
import { toast } from "sonner"

import { Callout } from "@/components/shared/callout"
import { SectionHeader } from "@/components/shared/section-card"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
  InputGroupText,
} from "@/components/ui/input-group"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Spinner } from "@/components/ui/spinner"
import { Switch } from "@/components/ui/switch"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { PhpFieldError } from "../api"
import { useUpdatePhp } from "../hooks/use-php"
import { phpMessages } from "../messages"
import type { PhpSettings, PhpView } from "../types"
import {
  AddDirectiveButton,
  DirectivesEditor,
  newDirectiveRow,
  parseDirectives,
  serializeDirectives,
} from "./directives-editor"
import { SizeSelect } from "./size-select"

const MEMORY = ["64M", "128M", "256M", "512M", "1024M", "2048M"]
const UPLOAD = [
  "2M",
  "8M",
  "16M",
  "32M",
  "64M",
  "128M",
  "256M",
  "512M",
  "1024M",
  "2048M",
]

type Form = Omit<PhpSettings, "additional" | "mail_from"> & {
  version: string
  /** Empty = automatic. */
  mail_from: string
}

function initial(view: PhpView): Form {
  const s = view.settings
  return {
    memory_limit: s.memory_limit,
    upload_max_filesize: s.upload_max_filesize,
    post_max_size: s.post_max_size,
    max_execution_time: s.max_execution_time,
    max_input_vars: s.max_input_vars,
    display_errors: s.display_errors,
    opcache: s.opcache,
    timezone: s.timezone,
    mail_from: s.mail_from ?? "",
    version: view.version,
  }
}

function timeZones(): string[] {
  try {
    return Intl.supportedValuesOf("timeZone")
  } catch {
    return ["UTC"]
  }
}

const ZONES = timeZones()

/** Version and pool settings; validation errors from the server show at their field. */
export function PhpSettingsForm({
  subscriptionId,
  view,
}: {
  subscriptionId: number
  view: PhpView
}) {
  const t = useMessages(phpMessages)
  const mutation = useUpdatePhp(subscriptionId)
  const errorMessage = useErrorMessage()
  const start = useMemo(() => initial(view), [view])
  const [form, setForm] = useState<Form>(start)
  const [rows, setRows] = useState(() => parseDirectives(view.directives))
  const directives = serializeDirectives(rows)
  const dirty =
    JSON.stringify(form) !== JSON.stringify(start) ||
    directives !== serializeDirectives(parseDirectives(view.directives))
  const versions = view.installed.length > 0 ? view.installed : [view.version]

  const fieldError =
    mutation.error instanceof PhpFieldError ? mutation.error : null
  const errorFor = (field: string) =>
    fieldError?.field === field ? fieldError.message : null
  const generalError =
    mutation.isError && !fieldError ? errorMessage(mutation.error) : null

  function set<K extends keyof Form>(key: K, value: Form[K]) {
    setForm((f) => ({ ...f, [key]: value }))
  }

  function handleSubmit(event: FormEvent) {
    event.preventDefault()
    const { version, ...settings } = form
    mutation.mutate(
      {
        version: version === view.version ? undefined : version,
        settings: {
          ...settings,
          timezone: settings.timezone.trim(),
          mail_from: settings.mail_from.trim() || null,
        },
        directives,
      },
      { onSuccess: () => toast.success(t.saved) }
    )
  }

  const control = "w-full sm:w-52"

  return (
    <form onSubmit={handleSubmit} className="flex flex-col gap-8">
      <SettingsRows>
        <Row
          title={t.version}
          description={t.versionHint(view.plan_version)}
          error={errorFor("version")}
          htmlFor="php-version"
        >
          <Select value={form.version} onValueChange={(v) => set("version", v)}>
            <SelectTrigger
              id="php-version"
              className={control}
              aria-invalid={!!errorFor("version") || undefined}
            >
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {versions.map((v) => (
                <SelectItem key={v} value={v}>
                  PHP {v}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Row>
        <Row
          title={t.memoryLimit}
          error={errorFor("memory_limit")}
          htmlFor="php-memory"
        >
          <SizeSelect
            id="php-memory"
            className={control}
            value={form.memory_limit}
            options={MEMORY}
            invalid={!!errorFor("memory_limit")}
            onChange={(v) => set("memory_limit", v)}
          />
        </Row>
        <Row
          title={t.uploadMax}
          error={errorFor("upload_max_filesize")}
          htmlFor="php-upload"
        >
          <SizeSelect
            id="php-upload"
            className={control}
            value={form.upload_max_filesize}
            options={UPLOAD}
            invalid={!!errorFor("upload_max_filesize")}
            onChange={(v) => set("upload_max_filesize", v)}
          />
        </Row>
        <Row
          title={t.postMax}
          description={t.postMaxHint}
          error={errorFor("post_max_size")}
          htmlFor="php-post"
        >
          <SizeSelect
            id="php-post"
            className={control}
            value={form.post_max_size}
            options={UPLOAD}
            invalid={!!errorFor("post_max_size")}
            onChange={(v) => set("post_max_size", v)}
          />
        </Row>
        <Row
          title={t.maxExecutionTime}
          error={errorFor("max_execution_time")}
          htmlFor="php-time"
        >
          <InputGroup className={control}>
            <InputGroupInput
              id="php-time"
              type="number"
              min={1}
              max={600}
              value={form.max_execution_time}
              onChange={(e) =>
                set("max_execution_time", Number(e.target.value))
              }
              aria-invalid={!!errorFor("max_execution_time") || undefined}
              required
            />
            <InputGroupAddon align="inline-end">
              <InputGroupText>{t.seconds}</InputGroupText>
            </InputGroupAddon>
          </InputGroup>
        </Row>
        <Row
          title={t.maxInputVars}
          error={errorFor("max_input_vars")}
          htmlFor="php-vars"
        >
          <Input
            id="php-vars"
            type="number"
            className={control}
            min={100}
            max={100000}
            value={form.max_input_vars}
            onChange={(e) => set("max_input_vars", Number(e.target.value))}
            aria-invalid={!!errorFor("max_input_vars") || undefined}
            required
          />
        </Row>
        <Row
          title={t.timezone}
          error={errorFor("timezone")}
          htmlFor="php-timezone"
        >
          <Input
            id="php-timezone"
            className={control}
            list="php-timezones"
            value={form.timezone}
            onChange={(e) => set("timezone", e.target.value)}
            aria-invalid={!!errorFor("timezone") || undefined}
            autoComplete="off"
            spellCheck={false}
            required
          />
          <datalist id="php-timezones">
            {ZONES.map((z) => (
              <option key={z} value={z} />
            ))}
          </datalist>
        </Row>
        <Row
          title={t.mailFrom}
          description={t.mailFromHint(view.mail_sender)}
          error={errorFor("mail_from")}
          htmlFor="php-mail-from"
        >
          <Input
            id="php-mail-from"
            type="email"
            className={control}
            placeholder={t.mailFromAuto}
            value={form.mail_from}
            onChange={(e) => set("mail_from", e.target.value)}
            aria-invalid={!!errorFor("mail_from") || undefined}
            autoComplete="off"
            spellCheck={false}
          />
        </Row>
        <Row
          title={t.displayErrors}
          description={t.displayErrorsHint}
          htmlFor="php-display-errors"
        >
          <Switch
            id="php-display-errors"
            checked={form.display_errors}
            onCheckedChange={(v) => set("display_errors", v)}
          />
        </Row>
        <Row
          title={t.opcache}
          description={t.opcacheHint}
          htmlFor="php-opcache"
        >
          <Switch
            id="php-opcache"
            checked={form.opcache}
            onCheckedChange={(v) => set("opcache", v)}
          />
        </Row>
      </SettingsRows>

      <section className="flex min-w-0 flex-col gap-3">
        <SectionHeader
          title={t.directives}
          description={t.directivesHint}
          actions={
            <AddDirectiveButton
              onClick={() => setRows((r) => [...r, newDirectiveRow()])}
            />
          }
        />
        <DirectivesEditor
          rows={rows}
          allowed={view.allowed_directives}
          error={errorFor("directives")}
          onChange={setRows}
        />
        {errorFor("directives") ? (
          <p className="text-sm text-error">{errorFor("directives")}</p>
        ) : null}
        <details className="text-sm text-secondary">
          <summary className="cursor-pointer select-none">
            {t.allowedKeys}
          </summary>
          <p className="mt-2 text-xm leading-5">
            {view.allowed_directives.join(", ")}
          </p>
        </details>
      </section>

      {generalError ? (
        <Callout icon={CircleAlertIcon} variant="warning" lead={generalError} />
      ) : null}

      <div className="flex justify-end gap-2">
        <Button
          type="button"
          variant="outline"
          disabled={!dirty || mutation.isPending}
          onClick={() => {
            setForm(start)
            setRows(parseDirectives(view.directives))
            mutation.reset()
          }}
        >
          {t.reset}
        </Button>
        <Button type="submit" disabled={!dirty || mutation.isPending}>
          {mutation.isPending ? <Spinner /> : null}
          {t.save}
        </Button>
      </div>
    </form>
  )
}

/** One setting: title and hint on the left, the control on the right. */
function Row({
  title,
  description,
  error,
  htmlFor,
  children,
}: {
  title: string
  description?: string
  error?: string | null
  htmlFor: string
  children: ReactNode
}) {
  return (
    <SettingsRow
      title={<label htmlFor={htmlFor}>{title}</label>}
      description={description}
      action={children}
    >
      {error ? <p className="text-sm text-error">{error}</p> : null}
    </SettingsRow>
  )
}
