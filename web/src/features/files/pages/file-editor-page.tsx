import { useEffect, useState } from "react"
import { useBlocker, useParams, useSearchParams } from "react-router"

import { ArrowLeftIcon } from "lucide-react"
import { Link } from "react-router"

import { ToolPanes } from "@/components/shared/tool-panes"
import { Button } from "@/components/ui/button"
import { useRecordPath } from "@/features/subscriptions"
import { useLocalizedPath, useMessages } from "@/i18n"
import { usePageCrumb } from "@/lib/page-crumb"

import { DiscardDialog } from "../components/dialogs/discard-dialog"
import { FileEditor } from "../components/file-editor"
import { baseName, cleanPath, parentPath } from "../lib/paths"
import { filesMessages } from "../messages"

/** `…/:id/files/edit?path=httpdocs/index.html`: the editor on a full page. */
export function FileEditorPage() {
  const { id } = useParams<{ id: string }>()
  const subscriptionId = Number(id) || 0
  const [params] = useSearchParams()
  const path = cleanPath(params.get("path") ?? "")
  const t = useMessages(filesMessages)
  const localize = useLocalizedPath()
  const recordPath = useRecordPath()
  const [dirty, setDirty] = useState(false)
  usePageCrumb(baseName(path) || t.title)
  const blocker = useBlocker(
    ({ currentLocation, nextLocation }) =>
      dirty &&
      currentLocation.pathname + currentLocation.search !==
        nextLocation.pathname + nextLocation.search
  )

  useEffect(() => {
    if (!dirty) return
    const warn = (event: BeforeUnloadEvent) => event.preventDefault()
    window.addEventListener("beforeunload", warn)
    return () => window.removeEventListener("beforeunload", warn)
  }, [dirty])

  const folder = parentPath(path)
  const back = localize(
    `${recordPath(subscriptionId)}/files${folder ? `?path=${encodeURIComponent(folder)}` : ""}`
  )

  return (
    <div className="stack h-[calc(100svh-var(--header-height))] min-h-[28rem] w-full px-5 pt-4 pb-5">
      <ToolPanes height="min-h-0 flex-1">
        <FileEditor
          key={path}
          subscriptionId={subscriptionId}
          path={path}
          onDirtyChange={setDirty}
          title={(name) => (
            <>
              <Button
                variant="ghost"
                size="icon-sm"
                asChild
                aria-label={t.editor.back}
                title={t.editor.back}
              >
                <Link to={back}>
                  <ArrowLeftIcon />
                </Link>
              </Button>
              <h1
                data-testid="page-title"
                className="truncate text-sm font-medium text-foreground"
                title={`/${path}`}
              >
                {name}
              </h1>
            </>
          )}
        />
      </ToolPanes>
      <DiscardDialog
        open={blocker.state === "blocked"}
        onStay={() => blocker.reset?.()}
        onDiscard={() => blocker.proceed?.()}
      />
    </div>
  )
}
