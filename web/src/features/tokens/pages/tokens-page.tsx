import { PlugZapIcon, PlusIcon } from "lucide-react"
import { useState } from "react"
import { useSearchParams } from "react-router"

import { Callout } from "@/components/shared/callout"
import { CREATE_PARAM } from "@/components/shared/create-side-peek"
import { inlineLinkClass, Page, PageFootnote } from "@/components/shared/page"
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"

import { ConnectionDetailsDialog } from "../components/connection-details"
import { CopyCommandButton } from "../components/copy-command-button"
import { CreateTokenPanel } from "../components/create-token-dialog"
import { TokenCreatedDialog } from "../components/token-created-dialog"
import { TokensTable } from "../components/tokens-table"
import { useTokens } from "../hooks/use-tokens"
import { tokensMessages } from "../messages"
import type { CreatedToken } from "../types"

/** API tokens: callout, table, footnote. */
export function TokensPage() {
  const t = useMessages(tokensMessages)
  const query = useTokens()
  const [params, setParams] = useSearchParams()
  const [created, setCreated] = useState<CreatedToken | null>(null)
  const [connection, setConnection] = useState(false)
  const creating = params.get(CREATE_PARAM) === "1"

  function setCreating(open: boolean) {
    setParams(
      (current) => {
        const next = new URLSearchParams(current)
        if (open) next.set(CREATE_PARAM, "1")
        else next.delete(CREATE_PARAM)
        return next
      },
      { replace: true }
    )
  }

  return (
    <Page
      title={t.title}
      description={t.description}
      actions={
        <>
          <Button variant="outline" onClick={() => setConnection(true)}>
            {t.connection}
          </Button>
          <Button onClick={() => setCreating(true)}>
            <PlusIcon />
            {t.add}
          </Button>
        </>
      }
    >
      <div className="flex flex-col">
        <Callout
          icon={PlugZapIcon}
          lead={t.setup.callout.lead}
          action={<CopyCommandButton />}
          className="mb-4"
        >
          {t.setup.callout.text}
        </Callout>
        <TokensTable query={query} onCreate={() => setCreating(true)} />
        <PageFootnote className="mt-5">
          {t.footnote.before}
          <button
            type="button"
            className={inlineLinkClass}
            onClick={() => setConnection(true)}
          >
            {t.footnote.link}
          </button>
          {t.footnote.after}
        </PageFootnote>
      </div>
      <CreateTokenPanel
        open={creating}
        onOpenChange={setCreating}
        onCreated={setCreated}
      />
      <ConnectionDetailsDialog open={connection} onOpenChange={setConnection} />
      <TokenCreatedDialog token={created} onClose={() => setCreated(null)} />
    </Page>
  )
}
