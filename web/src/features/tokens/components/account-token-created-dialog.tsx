import { TriangleAlertIcon } from "lucide-react"
import { useState } from "react"

import { Callout } from "@/components/shared/callout"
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

import { usePanelUrl } from "../hooks/use-panel-url"
import { tokensMessages } from "../messages"
import type { CreatedToken } from "../types"
import { ConnectionDetailsDialog } from "./connection-details"
import { Snippet } from "./snippet"

/** Shows a new own token once, with the MCP endpoint and header to paste. Closed while null. */
export function AccountTokenCreatedDialog({
  token,
  onClose,
}: {
  token: CreatedToken | null
  onClose: () => void
}) {
  const t = useMessages(tokensMessages)
  const a = t.account.shown
  const panelUrl = usePanelUrl().replace(/\/+$/, "")
  const secret = token?.token ?? ""
  const [connecting, setConnecting] = useState(false)

  return (
    <Dialog open={token !== null} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{a.title(token?.name ?? "")}</DialogTitle>
          <DialogDescription className="sr-only">{a.warning}</DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-4">
          <Callout
            icon={TriangleAlertIcon}
            variant="caution"
            lead={a.warning}
          />
          <Snippet
            label={a.token}
            value={secret}
            copyLabel={t.shown.copy}
            copiedLabel={t.shown.copied}
          />
          <p className="text-sm font-medium text-foreground">{a.mcpHint}</p>
          <Snippet
            label={a.endpoint}
            value={`${panelUrl}/mcp`}
            copyLabel={t.shown.copy}
            copiedLabel={t.shown.copied}
          />
          <Snippet
            label={a.header}
            value={`Authorization: Bearer ${secret}`}
            copyLabel={t.shown.copy}
            copiedLabel={t.shown.copied}
          />
        </div>
        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            onClick={() => setConnecting(true)}
          >
            {t.setup.connect}
          </Button>
          <Button type="button" onClick={onClose}>
            {a.done}
          </Button>
        </DialogFooter>
      </DialogContent>
      <ConnectionDetailsDialog
        open={connecting && token !== null}
        onOpenChange={setConnecting}
        token={secret}
      />
    </Dialog>
  )
}
