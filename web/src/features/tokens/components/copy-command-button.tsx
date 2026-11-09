import { CheckIcon, CopyIcon } from "lucide-react"
import { useEffect, useState } from "react"

import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"

import { usePanelUrl } from "../hooks/use-panel-url"
import { mcpSnippet } from "../lib/mcp-snippet"
import { tokensMessages } from "../messages"

/** Copies the `claude mcp add` command (with the `<TOKEN>` placeholder) and confirms for a moment. */
export function CopyCommandButton() {
  const t = useMessages(tokensMessages).setup.callout
  const panelUrl = usePanelUrl()
  const [copied, setCopied] = useState(false)

  useEffect(() => {
    if (!copied) return
    const timer = window.setTimeout(() => setCopied(false), 1500)
    return () => window.clearTimeout(timer)
  }, [copied])

  async function copy() {
    try {
      await navigator.clipboard.writeText(mcpSnippet(panelUrl, "<TOKEN>"))
      setCopied(true)
    } catch {
      // Clipboard access can be denied; the command is also listed under Connection details.
    }
  }

  return (
    <Button variant="outline" size="sm" onClick={() => void copy()}>
      {copied ? <CheckIcon /> : <CopyIcon />}
      {copied ? t.copied : t.copy}
    </Button>
  )
}
