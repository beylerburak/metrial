import { KeyRoundIcon } from "lucide-react"

import { CopyButton } from "@/components/shared/copy-button"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { useMessages } from "@/i18n"

import { backupsMessages } from "../messages"
import type { RecoveryKey } from "../types"

function Item({ label, value }: { label: string; value: string }) {
  const t = useMessages(backupsMessages)
  return (
    <div className="flex flex-col gap-1">
      <span className="text-sm font-medium text-secondary">{label}</span>
      <div className="flex items-center gap-1">
        <code className="min-w-0 flex-1 rounded-lg bg-gray-alpha-100 px-2 py-1.5 font-mono text-[13px] break-all text-foreground">
          {value}
        </code>
        <CopyButton
          value={value}
          label={`${t.recoveryKey.copy}: ${label}`}
          copiedLabel={t.recoveryKey.copied}
          size="icon-xs"
          variant="outline"
        />
      </div>
    </div>
  )
}

/** Shows destination, repository location and password of an incremental backup. */
export function RecoveryKeyDialog({
  recoveryKey,
  onClose,
  panel = false,
}: {
  recoveryKey: RecoveryKey | null
  onClose: () => void
  /** The panel's own snapshot: disaster-recovery steps instead of the offline extract. */
  panel?: boolean
}) {
  const t = useMessages(backupsMessages)
  const p = t.recoveryKey
  const explanation = panel ? p.panelExplanation : p.explanation
  const commands = panel ? p.panelCommands : p.commands
  return (
    <Dialog open={!!recoveryKey} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-xl">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <KeyRoundIcon className="size-5" strokeWidth={1.5} />
            {p.title}
          </DialogTitle>
          <DialogDescription>{p.note}</DialogDescription>
        </DialogHeader>
        {recoveryKey ? (
          <div className="flex flex-col gap-4">
            <Item label={p.destination} value={recoveryKey.destination} />
            <Item label={p.location} value={recoveryKey.location} />
            <Item label={p.password} value={recoveryKey.password} />
            <p className="text-sm text-secondary">{explanation}</p>
            <div className="flex items-start gap-1">
              <pre className="min-w-0 flex-1 overflow-x-auto rounded-lg bg-gray-alpha-100 p-3 font-mono text-[13px] whitespace-pre text-foreground">
                {commands}
              </pre>
              <CopyButton
                value={commands}
                label={p.copy}
                copiedLabel={p.copied}
                size="icon-xs"
                variant="outline"
              />
            </div>
          </div>
        ) : null}
        <DialogFooter>
          <Button type="button" onClick={onClose}>
            {p.close}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
