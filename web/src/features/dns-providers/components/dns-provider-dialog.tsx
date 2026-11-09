import { GlobeLockIcon } from "lucide-react"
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
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  useCreateDnsProvider,
  useUpdateDnsProvider,
} from "../hooks/use-dns-providers"
import { dnsProvidersMessages } from "../messages"
import type { DnsProvider, DnsProviderKind } from "../types"

const KINDS: DnsProviderKind[] = ["cloudflare", "manual"]

/** Create (no `provider`) or edit one DNS provider in the right side panel (side panel). */
export function DnsProviderDialog({
  open,
  provider,
  onClose,
}: {
  open: boolean
  provider: DnsProvider | null
  onClose: () => void
}) {
  return open ? (
    <DnsProviderForm
      key={provider?.id ?? "new"}
      provider={provider}
      onClose={onClose}
    />
  ) : null
}

function DnsProviderForm({
  provider,
  onClose,
}: {
  provider: DnsProvider | null
  onClose: () => void
}) {
  const t = useMessages(dnsProvidersMessages)
  const f = t.form
  const errorMessage = useErrorMessage()
  const create = useCreateDnsProvider()
  const update = useUpdateDnsProvider()
  const mutation = provider ? update : create
  const [name, setName] = useState(provider?.name ?? "")
  const [kind, setKind] = useState<DnsProviderKind>(
    provider?.kind === "manual" ? "manual" : "cloudflare"
  )
  const [token, setToken] = useState("")
  const cloudflare = (provider?.kind ?? kind) === "cloudflare"
  const ready =
    name.trim() !== "" &&
    (provider !== null || !cloudflare || token.trim() !== "")

  function close() {
    mutation.reset()
    onClose()
  }

  function submit(): Promise<unknown> {
    if (provider) {
      return update.mutateAsync({
        id: provider.id,
        changes: {
          name: name.trim(),
          ...(token ? { token: token.trim() } : {}),
        },
      })
    }
    return create.mutateAsync({
      name: name.trim(),
      kind,
      ...(cloudflare ? { token: token.trim() } : {}),
    })
  }

  return (
    <SidePeekForm
      open
      width="sm"
      icon={GlobeLockIcon}
      onOpenChange={(next) => !next && close()}
      title={provider ? f.editTitle(provider.name) : f.createTitle}
      description={f.description}
      submitLabel={provider ? f.save : f.submit}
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
        <FieldLabel htmlFor="dns-name">{f.name}</FieldLabel>
        <Input
          id="dns-name"
          value={name}
          maxLength={64}
          autoComplete="off"
          onChange={(event) => setName(event.target.value)}
          autoFocus
          required
        />
      </Field>
      <Field>
        <FieldLabel htmlFor="dns-kind">{f.kind}</FieldLabel>
        <Select
          value={provider?.kind ?? kind}
          disabled={provider !== null}
          onValueChange={(value) => setKind(value as DnsProviderKind)}
        >
          <SelectTrigger id="dns-kind" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {KINDS.map((k) => (
              <SelectItem key={k} value={k}>
                {t.kinds[k]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Field>
      {cloudflare ? (
        <Field>
          <FieldLabel htmlFor="dns-token">{f.token}</FieldLabel>
          <Input
            id="dns-token"
            type="password"
            value={token}
            autoComplete="new-password"
            onChange={(event) => setToken(event.target.value)}
          />
          <FieldDescription>
            {provider ? f.tokenKeep : f.tokenHint}
          </FieldDescription>
        </Field>
      ) : (
        <FieldDescription>{f.manualHint}</FieldDescription>
      )}
    </SidePeekForm>
  )
}
