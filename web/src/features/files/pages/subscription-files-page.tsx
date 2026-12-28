import { Maximize2Icon, XIcon } from "lucide-react"
import { useCallback, useState } from "react"
import { Link, useNavigate, useParams, useSearchParams } from "react-router"

import { inlineLinkClass } from "@/components/shared/page"
import { ToolPanes } from "@/components/shared/tool-panes"
import { Button } from "@/components/ui/button"
import { TrustedNotice, useTrustedReadOnly } from "@/features/auth"
import { useRecordPath } from "@/features/subscriptions"
import { useLocalizedPath, useMessages } from "@/i18n"
import { usePageCrumb } from "@/lib/page-crumb"
import { projectName } from "@/lib/project-name"

import { DiscardDialog } from "../components/dialogs/discard-dialog"
import { FileEditor } from "../components/file-editor"
import { FilesBrowser } from "../components/files-browser"
import { useSubscriptionHeader } from "../hooks/use-files-queries"
import { cleanPath } from "../lib/paths"
import { filesMessages } from "../messages"

/**
 * `…/:id/files?path=httpdocs&edit=httpdocs/index.html`
 *
 * Two-pane tool layout: one full-height frame under the header. The file list fills
 * it; opening a text file splits it and shows the editor in a result pane on the right (the
 * list keeps its state). Leaving a file with unsaved changes asks first.
 */
export function SubscriptionFilesPage() {
  const { id } = useParams<{ id: string }>()
  const subscriptionId = Number(id) || 0
  const [params, setParams] = useSearchParams()
  const path = cleanPath(params.get("path") ?? "")
  const editing = params.get("edit")
  const t = useMessages(filesMessages)
  const localize = useLocalizedPath()
  const recordPath = useRecordPath()
  const navigate = useNavigate()
  const header = useSubscriptionHeader(subscriptionId)
  const readOnly = useTrustedReadOnly(header.data?.container_tier_effective)
  const [dirty, setDirty] = useState(false)
  const [pending, setPending] = useState<null | (() => void)>(null)
  usePageCrumb(
    header.data ? `${projectName(header.data)} · ${t.title}` : t.title
  )

  const setQuery = useCallback(
    (change: Record<string, string | null>, replace = false) => {
      setParams(
        (current) => {
          const next = new URLSearchParams(current)
          for (const [key, value] of Object.entries(change)) {
            if (value) next.set(key, value)
            else next.delete(key)
          }
          return next
        },
        { replace }
      )
    },
    [setParams]
  )

  const guarded = useCallback(
    (action: () => void) => {
      if (dirty) setPending(() => action)
      else action()
    },
    [dirty]
  )

  const closeEditor = () =>
    guarded(() => {
      setDirty(false)
      setQuery({ edit: null }, true)
    })

  const editor =
    editing !== null ? (
      <FileEditor
        key={editing}
        subscriptionId={subscriptionId}
        path={editing}
        onDirtyChange={setDirty}
        title={(name) => (
          <h2
            className="truncate text-sm font-medium text-foreground"
            title={`/${editing}`}
          >
            {name}
          </h2>
        )}
        actions={
          <>
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={() =>
                guarded(() =>
                  navigate(
                    localize(
                      `${recordPath(subscriptionId)}/files/edit?path=${encodeURIComponent(editing)}`
                    )
                  )
                )
              }
              aria-label={t.editor.openFull}
              title={t.editor.openFull}
            >
              <Maximize2Icon />
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={closeEditor}
              aria-label={t.editor.close}
              title={t.editor.close}
            >
              <XIcon />
            </Button>
          </>
        }
      />
    ) : undefined

  return (
    <div className="stack h-[calc(100svh-var(--header-height))] min-h-[32rem] w-full gap-3 px-5 pt-4 pb-5">
      <div className="hstack items-baseline justify-between gap-3">
        <h1
          data-testid="page-title"
          className="text-md font-medium text-foreground"
        >
          {t.title}
        </h1>
        <Link
          to={localize(recordPath(subscriptionId))}
          className={`text-sm ${inlineLinkClass}`}
        >
          {header.data ? projectName(header.data) : "…"}
        </Link>
      </div>
      {readOnly ? <TrustedNotice /> : null}
      <ToolPanes height="min-h-0 flex-1" right={editor}>
        <FilesBrowser
          subscriptionId={subscriptionId}
          path={path}
          compact={editing !== null}
          readOnly={readOnly}
          activeFile={editing}
          onNavigate={(next) => setQuery({ path: next || null })}
          onEdit={(file) =>
            file === editing
              ? undefined
              : guarded(() => {
                  setDirty(false)
                  setQuery({ edit: file })
                })
          }
        />
      </ToolPanes>
      <DiscardDialog
        open={pending !== null}
        onStay={() => setPending(null)}
        onDiscard={() => {
          const action = pending
          setPending(null)
          setDirty(false)
          action?.()
        }}
      />
    </div>
  )
}
