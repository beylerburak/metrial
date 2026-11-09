import { useState } from "react"

import { FormDialog } from "@/components/shared/form-dialog"
import { Badge } from "@/components/ui/badge"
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
import { useSources } from "@/features/import"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useMailRelayMutations } from "../../hooks/use-relays"
import type { RelayImport } from "../../migration-types"
import { relayMessages } from "../../relay-messages"

/** Modal: pick an import source, read its relay rules, then show what happened. */
export function RelayImportDialog({
  open,
  onClose,
}: {
  open: boolean
  onClose: () => void
}) {
  const t = useMessages(relayMessages).relays.importDialog
  const errorMessage = useErrorMessage()
  const sources = useSources()
  const { importRelays } = useMailRelayMutations()
  const [picked, setPicked] = useState<string | null>(null)
  const [result, setResult] = useState<RelayImport | null>(null)
  const list = sources.data ?? []
  const source = picked ?? (list[0] ? String(list[0].id) : "")

  function close() {
    importRelays.reset()
    setResult(null)
    setPicked(null)
    onClose()
  }

  if (result) {
    return <ImportResult result={result} onClose={close} />
  }

  return (
    <FormDialog
      open={open}
      onOpenChange={(next) => !next && close()}
      title={t.title}
      description={t.description}
      submitLabel={t.submit}
      disabled={!source}
      isPending={importRelays.isPending}
      error={importRelays.isError ? errorMessage(importRelays.error) : null}
      onSubmit={() =>
        importRelays.mutate(Number(source), { onSuccess: setResult })
      }
    >
      <Field>
        <FieldLabel htmlFor="relay-import-source">{t.source}</FieldLabel>
        <Select
          value={source}
          onValueChange={setPicked}
          disabled={list.length === 0}
        >
          <SelectTrigger id="relay-import-source" className="w-full">
            <SelectValue placeholder={t.noSources} />
          </SelectTrigger>
          <SelectContent>
            {list.map((s) => (
              <SelectItem key={s.id} value={String(s.id)}>
                {s.name} · {s.host}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        {sources.isSuccess && list.length === 0 ? (
          <FieldDescription>{t.noSources}</FieldDescription>
        ) : null}
      </Field>
    </FormDialog>
  )
}

function ImportResult({
  result,
  onClose,
}: {
  result: RelayImport
  onClose: () => void
}) {
  const t = useMessages(relayMessages).relays.importDialog
  const nothing =
    result.created.length + result.updated.length + result.skipped.length === 0
  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{t.resultTitle}</DialogTitle>
          <DialogDescription>
            {nothing ? t.nothing : t.description}
          </DialogDescription>
        </DialogHeader>
        {nothing ? null : (
          <div className="flex flex-col gap-4">
            <div className="flex flex-wrap gap-2">
              <Badge variant="success">
                {t.created(result.created.length)}
              </Badge>
              <Badge variant="info">{t.updated(result.updated.length)}</Badge>
              <Badge
                variant={result.skipped.length > 0 ? "warning" : "secondary"}
              >
                {t.skipped(result.skipped.length)}
              </Badge>
            </div>
            {[...result.created, ...result.updated].length > 0 ? (
              <ul className="m-0 flex list-none flex-col gap-1 p-0 text-sm">
                {[...result.created, ...result.updated].map((r) => (
                  <li key={r.id} className="flex justify-between gap-3">
                    <span className="font-medium">{r.name}</span>
                    <span className="text-secondary tabular-nums">
                      {r.host}:{r.port}
                    </span>
                  </li>
                ))}
              </ul>
            ) : null}
            {result.skipped.length > 0 ? (
              <div className="flex flex-col gap-1">
                <p className="text-sm font-medium">{t.skippedTitle}</p>
                <ul className="m-0 flex list-none flex-col gap-1 p-0 text-[13px] leading-[18px] text-secondary">
                  {result.skipped.map((s) => (
                    <li key={s}>{s}</li>
                  ))}
                </ul>
              </div>
            ) : null}
          </div>
        )}
        <DialogFooter>
          <Button onClick={onClose}>{t.done}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
