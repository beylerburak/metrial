import {
  CircleAlertIcon,
  KeyRoundIcon,
  PlugZapIcon,
  Trash2Icon,
} from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { ConfirmDialog } from "@/components/shared/confirm-dialog"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { SummaryStrip } from "@/components/shared/summary-strip"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"
import { useErrorMessage } from "@/lib/use-error-message"

import { useRemoveSource, useTestSource } from "../hooks/use-import"
import { importMessages } from "../messages"
import type { SourceView } from "../types"

/** The connected source: key facts, a last-error notice and its actions menu. */
export function SourceHeader({
  source,
  onShowKey,
}: {
  source: SourceView
  onShowKey: () => void
}) {
  const t = useMessages(importMessages).source
  const errorMessage = useErrorMessage()
  const { formatRelative } = useFormatters()
  const test = useTestSource()
  const remove = useRemoveSource()
  const [removing, setRemoving] = useState(false)

  function check() {
    test.mutate(source.id, {
      onSuccess: (r) =>
        r.reachable
          ? toast.success(t.reachable(r.name))
          : toast.error(t.unreachable(r.name)),
      onError: (error) => toast.error(errorMessage(error)),
    })
  }

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <SummaryStrip
            items={[
              {
                label: t.server,
                value: (
                  <span className="text-foreground">
                    {source.name}
                    <span className="text-secondary">
                      {" · "}
                      {source.server ?? t.versionUnknown}
                    </span>
                  </span>
                ),
              },
              {
                label: t.address,
                value: (
                  <span className="tabular-nums">
                    {source.username}@{source.host}:{source.port}
                    {source.jump ? (
                      <span className="text-secondary">
                        {" "}
                        {t.jump(source.jump)}
                      </span>
                    ) : null}
                  </span>
                ),
              },
              {
                label: "SSH",
                value: (
                  <span className="flex items-center gap-2">
                    <Badge
                      size="sm"
                      variant={source.pinned ? "success" : "warning"}
                    >
                      {source.pinned ? t.pinned : t.notPinned}
                    </Badge>
                    {source.checked_at ? (
                      <span className="text-secondary">
                        {t.checked(formatRelative(source.checked_at))}
                      </span>
                    ) : null}
                  </span>
                ),
              },
            ]}
          />
        </div>
        <RowActionsMenu
          label={t.actions}
          actions={[
            {
              label: t.check,
              icon: PlugZapIcon,
              onSelect: check,
              disabled: test.isPending,
            },
            { label: t.showKey, icon: KeyRoundIcon, onSelect: onShowKey },
            {
              label: t.remove,
              icon: Trash2Icon,
              destructive: true,
              onSelect: () => {
                remove.reset()
                setRemoving(true)
              },
            },
          ]}
        />
      </div>
      {source.last_error ? (
        <Alert variant="destructive">
          <CircleAlertIcon />
          <AlertDescription>
            <span className="font-medium">{t.lastError}: </span>
            {source.last_error}
          </AlertDescription>
        </Alert>
      ) : null}
      <ConfirmDialog
        open={removing}
        onOpenChange={setRemoving}
        title={t.removeDialog.title(source.name)}
        description={t.removeDialog.description}
        submitLabel={t.removeDialog.submit}
        destructive
        isPending={remove.isPending}
        error={remove.isError ? errorMessage(remove.error) : null}
        onConfirm={() =>
          remove.mutate(source.id, { onSuccess: () => setRemoving(false) })
        }
      />
    </div>
  )
}
