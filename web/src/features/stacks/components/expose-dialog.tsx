import { useState } from "react"

import { FormDialog } from "@/components/shared/form-dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Switch } from "@/components/ui/switch"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useDomains } from "@/features/domains"
import { useMessages } from "@/i18n"

import { useStackMutations } from "../hooks/use-stacks"
import { useStackError } from "../lib"
import { stacksMessages } from "../messages"
import type { Stack } from "../types"

type ExposeDialogProps = {
  stack: Stack
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Routes one of the subscription's domains to a service (and port) of the stack. */
export function ExposeDialog({ stack, open, onOpenChange }: ExposeDialogProps) {
  const t = useMessages(stacksMessages)
  const r = t.routes
  const domains = useDomains(stack.subscription_id)
  const { expose } = useStackMutations(stack.subscription_id)
  const stackError = useStackError()
  const [domainId, setDomainId] = useState("")
  const [service, setService] = useState("")
  const [port, setPort] = useState("")
  const [path, setPath] = useState("/")
  const [strip, setStrip] = useState(false)
  const routed = new Set(stack.routes.map((x) => x.domain_id))
  const normalizedPath = normalizePath(path)
  const isRoot = normalizedPath === "/"
  const replaces = stack.routes.some(
    (x) => String(x.domain_id) === domainId && x.path === normalizedPath
  )
  const options = (domains.data ?? []).filter((d) => d.kind !== "redirect")

  function chooseService(name: string) {
    setService(name)
    const first = stack.services.find((s) => s.name === name)?.ports[0]
    setPort(first !== undefined ? String(first) : "")
  }

  function handleOpenChange(next: boolean) {
    onOpenChange(next)
    if (!next) {
      setDomainId("")
      setService("")
      setPort("")
      setPath("/")
      setStrip(false)
      expose.reset()
    }
  }

  const portNumber = Number(port)
  const valid =
    domainId !== "" &&
    service !== "" &&
    Number.isInteger(portNumber) &&
    portNumber >= 1 &&
    portNumber <= 65535

  return (
    <FormDialog
      open={open}
      onOpenChange={handleOpenChange}
      title={r.exposeTitle}
      description={r.exposeDescription}
      submitLabel={r.exposeSubmit}
      disabled={!valid}
      isPending={expose.isPending}
      error={expose.isError ? stackError(expose.error) : null}
      onSubmit={() =>
        expose.mutate(
          {
            id: stack.id,
            route: {
              domain_id: Number(domainId),
              service,
              port: portNumber,
              path: normalizedPath,
              strip_prefix: !isRoot && strip,
            },
          },
          { onSuccess: () => handleOpenChange(false) }
        )
      }
    >
      <Field>
        <FieldLabel htmlFor="expose-domain">{r.domain}</FieldLabel>
        <Select value={domainId} onValueChange={setDomainId}>
          <SelectTrigger id="expose-domain">
            <SelectValue placeholder={r.domainPlaceholder} />
          </SelectTrigger>
          <SelectContent>
            {options.map((d) => (
              <SelectItem key={d.id} value={String(d.id)}>
                {routed.has(d.id) ? `${d.name} · ${r.replaces}` : d.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Field>
      <Field>
        <FieldLabel htmlFor="expose-service">{r.service}</FieldLabel>
        <Select value={service} onValueChange={chooseService}>
          <SelectTrigger id="expose-service">
            <SelectValue placeholder={r.servicePlaceholder} />
          </SelectTrigger>
          <SelectContent>
            {stack.services.map((s) => (
              <SelectItem key={s.name} value={s.name}>
                {s.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Field>
      <Field>
        <FieldLabel htmlFor="expose-port">{r.port}</FieldLabel>
        <Input
          id="expose-port"
          type="number"
          inputMode="numeric"
          min={1}
          max={65535}
          value={port}
          onChange={(e) => setPort(e.target.value)}
          className="tabular-nums"
        />
        <FieldDescription>{r.portHint}</FieldDescription>
      </Field>
      <Field>
        <FieldLabel htmlFor="expose-path">{r.path}</FieldLabel>
        <Input
          id="expose-path"
          value={path}
          onChange={(e) => setPath(e.target.value)}
          placeholder="/"
          className="font-mono"
          autoComplete="off"
          spellCheck={false}
        />
        <FieldDescription>
          {replaces ? r.replacesPath : r.pathHint}
        </FieldDescription>
      </Field>
      <Field
        orientation="horizontal"
        className="items-center justify-between gap-6"
      >
        <div className="flex flex-col gap-1">
          <FieldLabel htmlFor="expose-strip">{r.strip}</FieldLabel>
          <FieldDescription>{r.stripHint}</FieldDescription>
        </div>
        <Switch
          id="expose-strip"
          checked={!isRoot && strip}
          disabled={isRoot}
          onCheckedChange={setStrip}
        />
      </Field>
    </FormDialog>
  )
}

/** `api` -> `/api/`, empty -> `/` (the server validates the characters). */
function normalizePath(raw: string): string {
  const p = raw.trim()
  if (p === "" || p === "/") return "/"
  return `${p.startsWith("/") ? "" : "/"}${p}${p.endsWith("/") ? "" : "/"}`
}
