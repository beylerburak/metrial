import { CircleAlertIcon, DownloadIcon, SaveIcon } from "lucide-react"
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react"

import { Alert, AlertDescription } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"

import { downloadUrl, saveTextFile } from "../api"
import { useFileAction, useFileErrorMessage } from "../hooks/use-file-action"
import { useTextFile } from "../hooks/use-files-queries"
import { baseName } from "../lib/paths"
import { filesMessages } from "../messages"
import { LazyCodeEditor } from "./lazy-code-editor"

type FileEditorProps = {
  subscriptionId: number
  path: string
  onDirtyChange: (dirty: boolean) => void
  /** Extra buttons at the end of the header (open full page, close). */
  actions?: ReactNode
  /** Heading element: the page title or the sheet title. */
  title: (name: string) => ReactNode
}

/** Loads a text file into CodeMirror; ⌘S / Ctrl+S or the button saves. */
export function FileEditor({
  subscriptionId,
  path,
  onDirtyChange,
  actions,
  title,
}: FileEditorProps) {
  const t = useMessages(filesMessages)
  const query = useTextFile(subscriptionId, path)
  const errorMessage = useFileErrorMessage()
  /** The editor's current text; `null` until the first change. */
  const text = useRef<string | null>(null)
  /** What is on disk after our last save; before that, what was loaded. */
  const [savedText, setSavedText] = useState<string | null>(null)
  const saved = savedText ?? query.data?.text ?? ""
  const [dirty, setDirty] = useState(false)
  const save = useFileAction(
    subscriptionId,
    (body: string) => saveTextFile(subscriptionId, path, body),
    () => t.toasts.saved
  )

  useEffect(() => onDirtyChange(dirty), [dirty, onDirtyChange])

  const handleChange = useCallback(
    (next: string) => {
      text.current = next
      setDirty(next !== saved)
    },
    [saved]
  )

  const { mutate, isPending } = save
  const handleSave = useCallback(() => {
    if (isPending || !query.data) return
    const body = text.current ?? query.data.text
    mutate(body, {
      onSuccess: () => {
        setSavedText(body)
        setDirty((text.current ?? body) !== body)
      },
    })
  }, [isPending, mutate, query.data])

  const name = baseName(path)
  let body: ReactNode
  if (query.isPending) {
    body = (
      <div className="flex h-full items-center justify-center">
        <Spinner className="size-5 text-secondary" />
      </div>
    )
  } else if (query.isError) {
    const error = query.error
    const message =
      error instanceof ApiError && error.status === 400
        ? error.message.includes("UTF-8")
          ? t.editor.notText
          : error.message.includes("limit")
            ? t.editor.tooLarge
            : error.message
        : errorMessage(error)
    body = (
      <div className="flex flex-col items-start gap-3 p-3">
        <Alert variant="destructive">
          <CircleAlertIcon />
          <AlertDescription>{message}</AlertDescription>
        </Alert>
        <Button variant="outline" asChild>
          <a href={downloadUrl(subscriptionId, [path])} download>
            <DownloadIcon />
            {t.menu.download}
          </a>
        </Button>
      </div>
    )
  } else {
    body = (
      <LazyCodeEditor
        key={path}
        fileName={name}
        initialText={query.data.text}
        onChange={handleChange}
        onSave={handleSave}
      />
    )
  }

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex min-h-11 shrink-0 flex-wrap items-center gap-2 border-b border-gray-alpha-100 px-3 py-2">
        <div className="flex min-w-0 flex-1 items-center gap-2">
          {title(name)}
          {dirty ? (
            <Badge variant="warning" size="sm">
              {t.editor.unsaved}
            </Badge>
          ) : null}
        </div>
        <span className="hidden text-xm text-subtle xl:inline">
          {t.editor.shortcut}
        </span>
        <Button
          size="sm"
          onClick={handleSave}
          disabled={!query.data || isPending || !dirty}
        >
          {isPending ? <Spinner /> : <SaveIcon />}
          {isPending ? t.editor.saving : t.editor.save}
        </Button>
        {actions}
      </div>
      <div className="min-h-0 flex-1">{body}</div>
    </div>
  )
}
