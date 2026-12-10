import { CheckIcon, CopyIcon } from "lucide-react"
import { useEffect, useState } from "react"

import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { useMessages } from "@/i18n"

import { usePanelUrl } from "../hooks/use-panel-url"
import {
  AGENTS,
  agentSnippet,
  mcpUrl,
  setupPrompt,
  type Agent,
} from "../lib/agents"
import { remoteSnippet } from "../lib/mcp-snippet"
import { tokensMessages } from "../messages"
import { Snippet } from "./snippet"

const PLACEHOLDER = "<token>"

/**
 * How to connect an agent or the remote CLI: a tab per agent with its config, and a setup prompt
 * for any agent. `token` is a freshly created token; without it the snippets use `<token>`.
 */
export function ConnectionDetailsDialog({
  open,
  onOpenChange,
  token,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  token?: string
}) {
  const t = useMessages(tokensMessages).setup
  const panelUrl = usePanelUrl()
  const secret = token || PLACEHOLDER
  const prompt = setupPrompt(panelUrl, secret)
  const [agent, setAgent] = useState<Agent>("claude")
  const [copied, setCopied] = useState(false)

  useEffect(() => {
    if (!copied) return
    const timer = window.setTimeout(() => setCopied(false), 1500)
    return () => window.clearTimeout(timer)
  }, [copied])

  async function copyPrompt() {
    try {
      await navigator.clipboard.writeText(prompt)
      setCopied(true)
    } catch {
      // Clipboard access can be denied; the prompt is shown below to select.
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t.title}</DialogTitle>
          <DialogDescription>
            {token ? t.descriptionFresh : t.description}
          </DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-4">
          <Snippet
            label={t.endpoint}
            value={mcpUrl(panelUrl)}
            copyLabel={t.copy}
            copiedLabel={t.copied}
          />
          <Tabs value={agent} onValueChange={(v) => setAgent(v as Agent)}>
            <TabsList variant="muted-pill" className="w-full">
              {AGENTS.map((a) => (
                <TabsTrigger key={a} value={a} className="px-2">
                  {t.agents[a].name}
                </TabsTrigger>
              ))}
            </TabsList>
            {AGENTS.map((a) => (
              <TabsContent
                key={a}
                value={a}
                className="mt-2 flex flex-col gap-2"
              >
                <p className="m-0 text-sm text-secondary">
                  {t.agents[a].where}
                </p>
                <Snippet
                  value={agentSnippet(a, panelUrl, secret)}
                  multiline
                  copyLabel={t.copy}
                  copiedLabel={t.copied}
                />
              </TabsContent>
            ))}
          </Tabs>
          <Snippet
            label={t.prompt}
            value={prompt}
            multiline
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
            onClick={() => onOpenChange(false)}
          >
            {t.close}
          </Button>
          <Button type="button" onClick={() => void copyPrompt()}>
            {copied ? <CheckIcon /> : <CopyIcon />}
            {copied ? t.copied : t.copyPrompt}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
