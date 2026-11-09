import { SendIcon } from "lucide-react"
import { useState } from "react"

import { SidePeekForm } from "@/components/shared/side-peek"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Switch } from "@/components/ui/switch"
import { Textarea } from "@/components/ui/textarea"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useMailRelayMutations } from "../../hooks/use-relays"
import type {
  MailRelay,
  NewMailRelay,
  OutboundRelayTls,
} from "../../migration-types"
import { relayMessages } from "../../relay-messages"

const TLS: OutboundRelayTls[] = ["encrypt", "tls", "may", "none"]

/** One domain per line (commas and spaces work too), lower-cased, without duplicates. */
export function parseDomains(text: string): string[] {
  const seen = new Set<string>()
  for (const part of text.split(/[\s,;]+/)) {
    const d = part.trim().toLowerCase()
    if (d) seen.add(d)
  }
  return [...seen]
}

/** Create (no `relay`) or edit an outbound relay in the right side panel. */
export function RelayPeek({
  open,
  relay,
  onClose,
}: {
  open: boolean
  relay: MailRelay | null
  onClose: () => void
}) {
  return open ? (
    <RelayForm key={relay?.id ?? "new"} relay={relay} onClose={onClose} />
  ) : null
}

function RelayForm({
  relay,
  onClose,
}: {
  relay: MailRelay | null
  onClose: () => void
}) {
  const t = useMessages(relayMessages).relays
  const f = t.form
  const errorMessage = useErrorMessage()
  const { create, update } = useMailRelayMutations()
  const mutation = relay ? update : create

  const [name, setName] = useState(relay?.name ?? "")
  const [host, setHost] = useState(relay?.host ?? "")
  const [port, setPort] = useState(String(relay?.port ?? 587))
  const [tls, setTls] = useState<OutboundRelayTls>(relay?.tls ?? "encrypt")
  const [username, setUsername] = useState(relay?.username ?? "")
  const [password, setPassword] = useState("")
  const [recipients, setRecipients] = useState(
    relay?.recipient_domains.join("\n") ?? ""
  )
  const [senders, setSenders] = useState(relay?.sender_domains.join("\n") ?? "")
  const [isDefault, setIsDefault] = useState(relay?.is_default ?? false)

  const hasLogin = username.trim() !== ""
  const needsTls = hasLogin && tls !== "encrypt" && tls !== "tls"
  const ready = name.trim() !== "" && host.trim() !== "" && !needsTls

  function close() {
    mutation.reset()
    onClose()
  }

  function submit(): Promise<unknown> {
    const body: NewMailRelay = {
      name: name.trim(),
      host: host.trim(),
      port: Number(port) || undefined,
      tls,
      username: username.trim(),
      recipient_domains: parseDomains(recipients),
      sender_domains: parseDomains(senders),
      is_default: isDefault,
      ...(password ? { password } : {}),
    }
    if (relay) return update.mutateAsync({ id: relay.id, changes: body })
    return create.mutateAsync(body)
  }

  return (
    <SidePeekForm
      open
      icon={SendIcon}
      onOpenChange={(next) => !next && close()}
      title={relay ? f.editTitle(relay.name) : f.createTitle}
      description={f.description}
      submitLabel={relay ? f.save : f.submit}
      isPending={mutation.isPending}
      submitDisabled={!ready}
      error={
        mutation.isError
          ? errorMessage(mutation.error, { 409: f.duplicate })
          : null
      }
      onSubmit={submit}
    >
      <p className="text-sm text-secondary">{f.description}</p>
      <Field>
        <FieldLabel htmlFor="relay-name">{f.name}</FieldLabel>
        <Input
          id="relay-name"
          value={name}
          maxLength={64}
          autoComplete="off"
          autoFocus
          placeholder="office365"
          onChange={(e) => setName(e.target.value)}
        />
      </Field>
      <div className="grid grid-cols-[minmax(0,1fr)_7rem] gap-4">
        <Field>
          <FieldLabel htmlFor="relay-host">{f.host}</FieldLabel>
          <Input
            id="relay-host"
            value={host}
            autoComplete="off"
            spellCheck={false}
            placeholder="smtp.example.com"
            onChange={(e) => setHost(e.target.value)}
          />
        </Field>
        <Field>
          <FieldLabel htmlFor="relay-port">{f.port}</FieldLabel>
          <Input
            id="relay-port"
            inputMode="numeric"
            value={port}
            className="tabular-nums"
            onChange={(e) => setPort(e.target.value.replace(/\D/g, ""))}
          />
        </Field>
      </div>
      <Field>
        <FieldLabel htmlFor="relay-tls">{f.tlsLabel}</FieldLabel>
        <Select
          value={tls}
          onValueChange={(v) => {
            const next = v as OutboundRelayTls
            setTls(next)
            // 465 speaks TLS from the first byte; 587 is the STARTTLS port.
            if (next === "tls" && port === "587") setPort("465")
            if (next === "encrypt" && port === "465") setPort("587")
          }}
        >
          <SelectTrigger id="relay-tls" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {TLS.map((v) => (
              <SelectItem key={v} value={v}>
                {t.tls[v]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Field>
      <div className="grid grid-cols-2 gap-4">
        <Field>
          <FieldLabel htmlFor="relay-user">{f.username}</FieldLabel>
          <Input
            id="relay-user"
            value={username}
            autoComplete="off"
            spellCheck={false}
            onChange={(e) => setUsername(e.target.value)}
          />
        </Field>
        <Field>
          <FieldLabel htmlFor="relay-pass">{f.password}</FieldLabel>
          <Input
            id="relay-pass"
            type="password"
            value={password}
            autoComplete="new-password"
            placeholder={relay?.has_password ? f.stored : undefined}
            onChange={(e) => setPassword(e.target.value)}
          />
        </Field>
      </div>
      <FieldDescription>{f.loginHint}</FieldDescription>
      {needsTls ? <p className="text-sm text-error">{f.needsTls}</p> : null}

      <Field>
        <FieldLabel htmlFor="relay-recipients">{f.recipients}</FieldLabel>
        <Textarea
          id="relay-recipients"
          value={recipients}
          rows={5}
          spellCheck={false}
          placeholder={"hotmail.com\noutlook.com\nlive.com"}
          onChange={(e) => setRecipients(e.target.value)}
        />
        <FieldDescription>{f.recipientsHint}</FieldDescription>
      </Field>
      <Field>
        <FieldLabel htmlFor="relay-senders">{f.senders}</FieldLabel>
        <Textarea
          id="relay-senders"
          value={senders}
          rows={3}
          spellCheck={false}
          placeholder="example.com"
          onChange={(e) => setSenders(e.target.value)}
        />
        <FieldDescription>{f.sendersHint}</FieldDescription>
      </Field>
      <div className="flex items-center justify-between gap-4">
        <div className="flex flex-col">
          <FieldLabel htmlFor="relay-default">{f.isDefault}</FieldLabel>
          <FieldDescription>{f.isDefaultHint}</FieldDescription>
        </div>
        <Switch
          id="relay-default"
          checked={isDefault}
          onCheckedChange={setIsDefault}
        />
      </div>
    </SidePeekForm>
  )
}
