import { CircleAlertIcon, ServerIcon, XIcon } from "lucide-react"
import { useState, type FormEvent } from "react"
import { toast } from "sonner"

import { CopyButton } from "@/components/shared/copy-button"
import { IconTile } from "@/components/shared/icon-tile"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import {
  Sheet,
  SheetClose,
  SheetContent,
  SheetDescription,
  SheetTitle,
} from "@/components/ui/sheet"
import { Spinner } from "@/components/ui/spinner"
import { commonMessages, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useConnectSource, useTestSource } from "../hooks/use-import"
import { authorizeCommand, authorizedKeysPath } from "../lib/format"
import { importMessages } from "../messages"
import type { SourceView } from "../types"

/**
 * Right side peek for the source: the connect form, and once a source exists the public key
 * with the one-line command to authorize it and a "Check again" button. Pass `source` to open
 * straight on the key (the "Show public key" menu entry).
 */
export function SourceSheet({
  open,
  source: initial,
  onClose,
}: {
  open: boolean
  source: SourceView | null
  onClose: () => void
}) {
  return open ? (
    <SourceSheetBody
      key={initial?.id ?? "new"}
      initial={initial}
      onClose={onClose}
    />
  ) : null
}

function SourceSheetBody({
  initial,
  onClose,
}: {
  initial: SourceView | null
  onClose: () => void
}) {
  const t = useMessages(importMessages)
  const common = useMessages(commonMessages)
  const errorMessage = useErrorMessage()
  const connect = useConnectSource()
  const test = useTestSource()
  const [source, setSource] = useState<SourceView | null>(initial)
  const [checked, setChecked] = useState(false)
  const [form, setForm] = useState({
    host: "",
    port: "22",
    username: "root",
    jump: "",
    name: "",
  })
  const set = (key: keyof typeof form) => (e: { target: { value: string } }) =>
    setForm((f) => ({ ...f, [key]: e.target.value }))
  const pending = connect.isPending || test.isPending
  const error = connect.isError
    ? errorMessage(connect.error)
    : test.isError
      ? errorMessage(test.error)
      : null

  function done(name: string) {
    toast.success(t.connect.connected(name))
    onClose()
  }

  function submit(event: FormEvent) {
    event.preventDefault()
    connect.mutate(
      {
        kind: "plesk",
        host: form.host.trim(),
        port: Number(form.port) || 22,
        username: form.username.trim() || "root",
        jump: form.jump.trim() || undefined,
        name: form.name.trim() || undefined,
      },
      {
        onSuccess: (result) => {
          if (result.reachable) done(result.name)
          else {
            setSource(result)
          }
        },
      }
    )
  }

  function checkAgain() {
    if (!source) return
    test.mutate(source.id, {
      onSuccess: (result) => {
        setSource(result)
        setChecked(true)
        if (result.reachable) done(result.name)
      },
    })
  }

  return (
    <Sheet open onOpenChange={(next) => !next && onClose()}>
      <SheetContent
        side="right"
        showCloseButton={false}
        className="gap-0 p-0 data-[side=right]:w-full data-[side=right]:sm:max-w-[32rem]"
      >
        <form
          onSubmit={
            source
              ? (e) => {
                  e.preventDefault()
                  checkAgain()
                }
              : submit
          }
          className="flex h-full min-h-0 flex-col"
        >
          <div className="flex items-center px-6 pt-6">
            <SheetTitle className="flex items-center gap-2 text-lg font-medium text-foreground">
              <IconTile size="sm" className="size-11 border-border shadow-none">
                <ServerIcon />
              </IconTile>
              {source ? t.key.peekTitle(source.name) : t.connect.title}
            </SheetTitle>
            <SheetDescription className="sr-only">
              {t.connect.description}
            </SheetDescription>
            <SheetClose
              className="absolute top-5 right-5 rounded-xs opacity-70 focus-ring transition-opacity hover:opacity-100 [&_svg]:size-5 [&_svg]:stroke-[1.5]"
              aria-label={common.close}
            >
              <XIcon />
            </SheetClose>
          </div>

          <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-7 pt-4">
            {error ? (
              <Alert variant="destructive">
                <CircleAlertIcon />
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            {source ? (
              <KeyPanel source={source} checked={checked} />
            ) : (
              <>
                <p className="text-sm text-secondary">
                  {t.connect.description}
                </p>
                <Field>
                  <FieldLabel htmlFor="imp-host">{t.connect.host}</FieldLabel>
                  <Input
                    id="imp-host"
                    value={form.host}
                    onChange={set("host")}
                    autoComplete="off"
                    placeholder="plesk.example.com"
                    autoFocus
                    required
                  />
                  <FieldDescription>{t.connect.hostHint}</FieldDescription>
                </Field>
                <div className="grid grid-cols-[7rem_1fr] gap-3">
                  <Field>
                    <FieldLabel htmlFor="imp-port">{t.connect.port}</FieldLabel>
                    <Input
                      id="imp-port"
                      type="number"
                      min={1}
                      max={65535}
                      value={form.port}
                      onChange={set("port")}
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="imp-user">
                      {t.connect.username}
                    </FieldLabel>
                    <Input
                      id="imp-user"
                      value={form.username}
                      onChange={set("username")}
                      autoComplete="off"
                    />
                  </Field>
                </div>
                <FieldDescription className="-mt-2">
                  {t.connect.usernameHint}
                </FieldDescription>
                <Field>
                  <FieldLabel htmlFor="imp-jump">{t.connect.jump}</FieldLabel>
                  <Input
                    id="imp-jump"
                    value={form.jump}
                    onChange={set("jump")}
                    autoComplete="off"
                    placeholder="user@bastion.example.com:22"
                  />
                  <FieldDescription>{t.connect.jumpHint}</FieldDescription>
                </Field>
                <Field>
                  <FieldLabel htmlFor="imp-name">{t.connect.name}</FieldLabel>
                  <Input
                    id="imp-name"
                    value={form.name}
                    onChange={set("name")}
                    autoComplete="off"
                  />
                  <FieldDescription>{t.connect.nameHint}</FieldDescription>
                </Field>
              </>
            )}
          </div>

          <div className="mt-6 flex justify-end gap-2 border-t p-4">
            <SheetClose asChild>
              <Button type="button" variant="outline">
                {source ? t.connect.done : common.cancel}
              </Button>
            </SheetClose>
            <Button
              type="submit"
              disabled={pending || (!source && form.host.trim() === "")}
            >
              {pending ? <Spinner /> : null}
              {source
                ? pending
                  ? t.key.checking
                  : t.key.checkAgain
                : pending
                  ? t.connect.connecting
                  : t.connect.submit}
            </Button>
          </div>
        </form>
      </SheetContent>
    </Sheet>
  )
}

function CodeBox({
  value,
  copyLabel,
  copiedLabel,
}: {
  value: string
  copyLabel: string
  copiedLabel: string
}) {
  return (
    <div className="relative rounded-xl border bg-gray-alpha-50">
      <pre className="m-0 overflow-x-auto p-3 pr-12 font-mono text-xs break-all whitespace-pre-wrap text-foreground">
        {value}
      </pre>
      <CopyButton
        value={value}
        label={copyLabel}
        copiedLabel={copiedLabel}
        size="icon-xs"
        variant="outline"
        className="absolute top-2 right-2"
      />
    </div>
  )
}

function KeyPanel({
  source,
  checked,
}: {
  source: SourceView
  checked: boolean
}) {
  const t = useMessages(importMessages).key
  return (
    <div className="flex flex-col gap-4">
      {source.last_error ? (
        <Alert variant="destructive">
          <CircleAlertIcon />
          <AlertDescription>
            <span className="font-medium">{t.error}: </span>
            {source.last_error}
            {checked ? <p className="mt-1">{t.stillFailing}</p> : null}
          </AlertDescription>
        </Alert>
      ) : null}
      <p className="text-sm text-secondary">
        {t.description(authorizedKeysPath(source.username))}
      </p>
      <div className="flex flex-col gap-2">
        <h3 className="text-sm font-medium text-foreground">{t.title}</h3>
        <CodeBox
          value={source.public_key}
          copyLabel={t.copyKey}
          copiedLabel={t.copied}
        />
      </div>
      <div className="flex flex-col gap-2">
        <h3 className="text-sm font-medium text-foreground">{t.command}</h3>
        <CodeBox
          value={authorizeCommand(source.public_key, source.username)}
          copyLabel={t.copyCommand}
          copiedLabel={t.copied}
        />
      </div>
    </div>
  )
}
