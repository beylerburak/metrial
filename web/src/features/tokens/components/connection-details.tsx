import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"

import { usePanelUrl } from "../hooks/use-panel-url"
import { mcpSnippet, remoteSnippet } from "../lib/mcp-snippet"
import { tokensMessages } from "../messages"
import { Snippet } from "./snippet"

/** How to connect an agent or a remote CLI, with `<TOKEN>` as placeholder. */
export function ConnectionDetailsDialog({
  open,
  onOpenChange,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const t = useMessages(tokensMessages).setup
  const panelUrl = usePanelUrl()
  const rows = [
    { label: t.endpoint, value: `${panelUrl.replace(/\/+$/, "")}/mcp` },
    { label: t.claude, value: mcpSnippet(panelUrl, "<TOKEN>") },
    { label: t.remote, value: remoteSnippet(panelUrl, "<TOKEN>") },
  ]

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t.title}</DialogTitle>
          <DialogDescription>{t.description}</DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-4">
          {rows.map((row) => (
            <Snippet
              key={row.label}
              label={row.label}
              value={row.value}
              copyLabel={t.copy}
              copiedLabel={t.copied}
            />
          ))}
        </div>
        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            onClick={() => onOpenChange(false)}
          >
            {t.close}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
