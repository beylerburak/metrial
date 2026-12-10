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
import { mcpSnippet, remoteSnippet } from "../lib/mcp-snippet"
import { tokensMessages } from "../messages"
import type { CreatedToken } from "../types"
import { ConnectionDetailsDialog } from "./connection-details"
import { Snippet } from "./snippet"

/** Shows a new token once, with ready-to-paste setup commands. Closed while null. */
export function TokenCreatedDialog({
  token,
  onClose,
}: {
  token: CreatedToken | null
  onClose: () => void
}) {
  const all = useMessages(tokensMessages)
  const t = all.shown
  const setup = all.setup
  const panelUrl = usePanelUrl()
  const secret = token?.token ?? ""
  const [connecting, setConnecting] = useState(false)

  return (
    <Dialog open={token !== null} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t.title(token?.name ?? "")}</DialogTitle>
          <DialogDescription className="sr-only">
            {t.description}
          </DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-4">
          <Callout
            icon={TriangleAlertIcon}
            variant="caution"
            lead={t.description}
          />
          <Snippet
            label={t.token}
            value={secret}
            copyLabel={t.copy}
            copiedLabel={t.copied}
          />
          <Snippet
            label={t.mcp}
            value={mcpSnippet(panelUrl, secret)}
            copyLabel={t.copy}
            copiedLabel={t.copied}
          />
          <Snippet
            label={t.remote}
            value={remoteSnippet(panelUrl, secret)}
            copyLabel={t.copy}
            copiedLabel={t.copied}
          />
        </div>
        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            onClick={() => setConnecting(true)}
          >
            {setup.connect}
          </Button>
          <Button type="button" onClick={onClose}>
            {t.done}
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
