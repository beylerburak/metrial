import { useState } from "react"

import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useDnsProviders } from "@/features/dns-providers"
import { commonMessages, useMessages } from "@/i18n"

import { useDomainError } from "../hooks/use-domain-error"
import { usePublishPrivateDns } from "../hooks/use-domain-mutations"
import { domainsMessages } from "../messages"
import type { DnsRecord, Domain, PrivateDnsResult } from "../types"

function RecordList({ records }: { records: DnsRecord[] }) {
  return (
    <ul className="flex flex-col gap-1 font-mono text-xs break-all">
      {records.map((r) => (
        <li key={`${r.type}/${r.name}/${r.value}`}>
          {r.type} {r.name} → {r.value}
        </li>
      ))}
    </ul>
  )
}

export function PrivateDns({ domain }: { domain: Domain }) {
  const { privateDns: t } = useMessages(domainsMessages)
  const common = useMessages(commonMessages)
  const errorMessage = useDomainError()
  const providers = useDnsProviders()
  const mutation = usePublishPrivateDns(domain)
  const [picked, setPicked] = useState<number>()
  const [conflict, setConflict] = useState<Extract<
    PrivateDnsResult,
    { status: "conflict" }
  > | null>(null)
  const supported = providers.data?.filter(
    (p) => p.kind === "cloudflare" && p.has_credentials
  )
  const provider =
    picked ??
    supported?.find((p) => p.name === domain.dns_provider)?.id ??
    (supported?.length === 1 ? supported[0].id : undefined)
  const result = mutation.data
  const complete = result && result.status !== "conflict" ? result : null
  const error = mutation.error ?? providers.error
  const errorText = error ? errorMessage(error) : null
  const submit = (confirm?: string) => {
    if (provider === undefined) return
    mutation.mutate(
      { provider, confirm },
      {
        onSuccess: (outcome) =>
          setConflict(outcome.status === "conflict" ? outcome : null),
      }
    )
  }

  return (
    <div className="flex flex-col gap-3">
      <Field>
        <FieldLabel htmlFor="private-dns-provider">{t.provider}</FieldLabel>
        <FieldDescription>{t.description}</FieldDescription>
        {supported?.length ? (
          <Select
            value={provider === undefined ? "" : String(provider)}
            disabled={mutation.isPending}
            onValueChange={(value) => {
              mutation.reset()
              setPicked(Number(value))
            }}
          >
            <SelectTrigger id="private-dns-provider">
              <SelectValue placeholder={t.choose} />
            </SelectTrigger>
            <SelectContent>
              {supported.map((p) => (
                <SelectItem key={p.id} value={String(p.id)}>
                  {p.name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        ) : providers.data ? (
          <FieldDescription>{t.noProvider}</FieldDescription>
        ) : null}
      </Field>
      {supported?.length ? (
        <div>
          <Button
            type="button"
            variant="outline"
            onClick={() => submit()}
            disabled={provider === undefined || mutation.isPending}
          >
            {t.create}
          </Button>
        </div>
      ) : null}
      {errorText && !conflict ? (
        <p role="alert" className="text-sm text-error">
          {errorText}
        </p>
      ) : null}
      {complete ? (
        <div role="status" className="flex flex-col gap-2 text-sm">
          <p>
            {complete.status === "incomplete"
              ? t.incomplete(
                  complete.failed.type,
                  complete.failed.name,
                  complete.failed.value
                )
              : t.applied}
          </p>
          <p className="text-secondary">{t.created(complete.created.length)}</p>
          <RecordList records={complete.created} />
          {complete.removed.length ? (
            <p className="text-secondary">
              {t.removed(complete.removed.length)}
            </p>
          ) : null}
        </div>
      ) : null}
      <Dialog
        open={!!conflict}
        onOpenChange={(open) => {
          if (!open && !mutation.isPending) setConflict(null)
        }}
      >
        {conflict ? (
          <DialogContent className="max-h-[85dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
              <DialogTitle>{t.replaceTitle}</DialogTitle>
              <DialogDescription>{t.replaceDescription}</DialogDescription>
            </DialogHeader>
            <div className="flex flex-col gap-2">
              <p className="text-sm font-medium">{t.existing}</p>
              <ul className="flex flex-col gap-1 font-mono text-xs break-all">
                {conflict.existing.map((r, i) => (
                  <li key={i}>
                    {r.type} {r.name} → {r.content}
                    {r.proxied ? ` (${t.proxied})` : ""}
                  </li>
                ))}
              </ul>
              <p className="text-sm font-medium">{t.desired}</p>
              <RecordList records={conflict.desired} />
              {errorText ? (
                <p role="alert" className="text-sm text-error">
                  {errorText}
                </p>
              ) : null}
            </div>
            <DialogFooter>
              <Button
                type="button"
                variant="outline"
                disabled={mutation.isPending}
                onClick={() => setConflict(null)}
              >
                {common.cancel}
              </Button>
              <Button
                type="button"
                variant="destructive"
                disabled={mutation.isPending}
                onClick={() => submit(conflict.confirmation)}
              >
                {t.replace}
              </Button>
            </DialogFooter>
          </DialogContent>
        ) : null}
      </Dialog>
    </div>
  )
}
