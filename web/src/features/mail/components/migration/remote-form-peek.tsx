import { GlobeIcon } from "lucide-react"
import { useState } from "react"

import { SidePeekForm } from "@/components/shared/side-peek"
import { Field, FieldLabel } from "@/components/ui/field"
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
  useMailSources,
  useRemoteDomainMutations,
} from "../../hooks/use-migration"
import { migrationMessages } from "../../migration-messages"
import type { RemoteDomain } from "../../migration-types"

/** Add a remote domain, or (with `domain`) change the source it lives on. */
export function RemoteFormPeek({
  open,
  domain,
  onClose,
}: {
  open: boolean
  domain: RemoteDomain | null
  onClose: () => void
}) {
  return open ? (
    <RemoteForm key={domain?.id ?? "new"} domain={domain} onClose={onClose} />
  ) : null
}

function RemoteForm({
  domain,
  onClose,
}: {
  domain: RemoteDomain | null
  onClose: () => void
}) {
  const t = useMessages(migrationMessages).remote
  const errorMessage = useErrorMessage()
  const sources = useMailSources()
  const { create, update } = useRemoteDomainMutations()
  const mutation = domain ? update : create
  const [name, setName] = useState(domain?.name ?? "")
  const [chosen, setChosen] = useState<string | null>(
    domain ? String(domain.source_id) : null
  )
  const list = sources.data ?? []
  const source = chosen ?? (list[0] ? String(list[0].id) : "")
  const copy = domain ? t.editSource : t.create

  function close() {
    mutation.reset()
    onClose()
  }

  return (
    <SidePeekForm
      open
      width="sm"
      icon={GlobeIcon}
      onOpenChange={(next) => !next && close()}
      title={domain ? t.editSource.title(domain.name) : t.create.title}
      description={copy.description}
      submitLabel={copy.submit}
      isPending={mutation.isPending}
      submitDisabled={source === "" || (!domain && name.trim() === "")}
      error={mutation.isError ? errorMessage(mutation.error) : null}
      onSubmit={() =>
        domain
          ? update.mutateAsync({ id: domain.id, source: Number(source) })
          : create.mutateAsync({ name: name.trim(), source: Number(source) })
      }
    >
      <p className="text-sm text-secondary">{copy.description}</p>
      {domain ? null : (
        <Field>
          <FieldLabel htmlFor="remote-name">{t.create.name}</FieldLabel>
          <Input
            id="remote-name"
            value={name}
            autoComplete="off"
            spellCheck={false}
            placeholder="old.example.com"
            autoFocus
            onChange={(e) => setName(e.target.value)}
          />
        </Field>
      )}
      <Field>
        <FieldLabel htmlFor="remote-source">{t.create.source}</FieldLabel>
        <Select value={source} onValueChange={setChosen}>
          <SelectTrigger id="remote-source" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {list.map((s) => (
              <SelectItem key={s.id} value={String(s.id)}>
                {s.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Field>
    </SidePeekForm>
  )
}
