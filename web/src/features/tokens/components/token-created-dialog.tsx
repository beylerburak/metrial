import { TriangleAlertIcon } from "lucide-react"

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
import { Snippet } from "./snippet"

/** Shows a new token once, with ready-to-paste setup commands. Closed while null. */
export function TokenCreatedDialog({
  token,
  onClose,
}: {
  token: CreatedToken | null
  onClose: () => void
}) {
  const t = useMessages(tokensMessages).shown
  const panelUrl = usePanelUrl()
  const secret = token?.token ?? ""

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
          <Button type="button" onClick={onClose}>
            {t.done}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
