import { CircleAlertIcon } from "lucide-react"
import { useState } from "react"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import { LoadingSkeleton } from "@/components/shared/loading-skeleton"
import { QueryError } from "@/components/shared/query-error"
import { Alert, AlertDescription } from "@/components/ui/alert"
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
import { Spinner } from "@/components/ui/spinner"
import { commonMessages, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import {
  useDatabaseExtensions,
  useToggleDatabaseExtension,
} from "../hooks/use-database-extensions"
import { databasesMessages } from "../messages"
import type { Database, DatabaseExtension, ExtensionName } from "../types"

type ExtensionsDialogProps = {
  database: Database
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** PostgreSQL extensions of one database: the allowlist with enable / disable. */
export function ExtensionsDialog({
  database,
  open,
  onOpenChange,
}: ExtensionsDialogProps) {
  const t = useMessages(databasesMessages).extensions
  const common = useMessages(commonMessages)
  const errorMessage = useErrorMessage()
  const query = useDatabaseExtensions(database.id, open)
  const toggle = useToggleDatabaseExtension(database.id)
  const [confirming, setConfirming] = useState<ExtensionName | null>(null)
  const pendingName = toggle.isPending ? toggle.variables?.name : undefined

  function handleOpenChange(next: boolean) {
    if (toggle.isPending) return
    onOpenChange(next)
    if (!next) toggle.reset()
  }

  return (
    <>
      <Dialog open={open} onOpenChange={handleOpenChange}>
        <DialogContent className="sm:max-w-lg">
          <div className="flex flex-col gap-5">
            <DialogHeader>
              <DialogTitle>{t.title}</DialogTitle>
              <DialogDescription>
                {t.description(database.name)}
              </DialogDescription>
            </DialogHeader>
            {toggle.isError && confirming === null ? (
              <Alert variant="destructive">
                <CircleAlertIcon />
                <AlertDescription>
                  {errorMessage(toggle.error)}
                </AlertDescription>
              </Alert>
            ) : null}
            {query.isPending ? (
              <LoadingSkeleton kind="lines" rows={3} />
            ) : query.isError ? (
              <QueryError
                error={query.error}
                onRetry={() => void query.refetch()}
                retrying={query.isFetching}
              />
            ) : (
              <ul className="flex flex-col divide-y divide-gray-alpha-150 rounded-xl border border-gray-alpha-150">
                {query.data.map((ext) => (
                  <ExtensionRow
                    key={ext.name}
                    ext={ext}
                    pending={pendingName === ext.name}
                    disabled={toggle.isPending}
                    onEnable={() =>
                      toggle.mutate({ name: ext.name, enable: true })
                    }
                    onDisable={() => {
                      toggle.reset()
                      setConfirming(ext.name)
                    }}
                  />
                ))}
              </ul>
            )}
            <DialogFooter>
              <Button
                type="button"
                variant="outline"
                disabled={toggle.isPending}
                onClick={() => handleOpenChange(false)}
              >
                {common.close}
              </Button>
            </DialogFooter>
          </div>
        </DialogContent>
      </Dialog>
      <ConfirmDialog
        open={confirming !== null}
        onOpenChange={(next) => {
          if (!next) {
            setConfirming(null)
            toggle.reset()
          }
        }}
        title={t.disableTitle(confirming ?? "")}
        description={t.disableDescription(confirming ?? "", database.name)}
        submitLabel={t.disable}
        destructive
        isPending={toggle.isPending}
        error={toggle.isError ? errorMessage(toggle.error) : null}
        onConfirm={() => {
          if (!confirming) return
          toggle.mutate(
            { name: confirming, enable: false },
            { onSuccess: () => setConfirming(null) }
          )
        }}
      />
    </>
  )
}

type ExtensionRowProps = {
  ext: DatabaseExtension
  pending: boolean
  disabled: boolean
  onEnable: () => void
  onDisable: () => void
}

function ExtensionRow({
  ext,
  pending,
  disabled,
  onEnable,
  onDisable,
}: ExtensionRowProps) {
  const t = useMessages(databasesMessages).extensions
  const description = t.descriptions[ext.name] ?? ext.description

  return (
    <li className="flex items-center justify-between gap-4 px-4 py-3">
      <div className="flex min-w-0 flex-col">
        <div className="flex items-center gap-2">
          <span className="text-sm font-medium">{ext.name}</span>
          {ext.version ? (
            <span className="text-xm text-secondary tabular-nums">
              {ext.version}
            </span>
          ) : null}
          {ext.installed ? (
            <Badge variant="success" size="sm">
              {t.installed}
            </Badge>
          ) : !ext.available ? (
            <Badge variant="warning" size="sm">
              {t.notOnServer}
            </Badge>
          ) : null}
        </div>
        <span className="text-xm text-secondary">
          {ext.available || ext.installed
            ? description
            : t.missingHint(ext.name)}
        </span>
      </div>
      {ext.installed ? (
        <Button
          type="button"
          variant="destructive"
          size="sm"
          disabled={disabled}
          onClick={onDisable}
        >
          {t.disable}
        </Button>
      ) : (
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={disabled || !ext.available}
          onClick={onEnable}
        >
          {pending ? <Spinner /> : null}
          {t.enable}
        </Button>
      )}
    </li>
  )
}
