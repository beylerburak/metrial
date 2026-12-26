import {
  ArchiveIcon,
  DownloadIcon,
  FilePlusIcon,
  FolderPlusIcon,
  PackageOpenIcon,
  RefreshCwIcon,
  Trash2Icon,
  UploadIcon,
  XIcon,
} from "lucide-react"
import {
  useMemo,
  useRef,
  useState,
  type DragEvent,
  type KeyboardEvent,
} from "react"
import { toast } from "sonner"

import { EmptyState } from "@/components/shared/empty-state"
import { PaneBody, PaneFooter } from "@/components/shared/tool-panes"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { INTL_LOCALES, useLocale, useMessages } from "@/i18n"

import { downloadUrl } from "../api"
import { useFileErrorMessage } from "../hooks/use-file-action"
import { useFileOperations } from "../hooks/use-file-operations"
import { useDiskUsage, useListing } from "../hooks/use-files-queries"
import { useSelection } from "../hooks/use-selection"
import { useUploads } from "../hooks/use-uploads"
import { isTextFile, MAX_TEXT_BYTES } from "../lib/file-types"
import { formatBytes } from "../lib/format"
import {
  archiveStem,
  baseName,
  freeName,
  isArchive,
  joinPath,
  parentPath,
} from "../lib/paths"
import { filesMessages } from "../messages"
import type { FileEntry } from "../types"
import { ChmodDialog } from "./dialogs/chmod-dialog"
import { DeleteDialog } from "./dialogs/delete-dialog"
import { FormDialog } from "@/components/shared/form-dialog"
import { MoveDialog } from "./dialogs/move-dialog"
import { NameDialog } from "./dialogs/name-dialog"
import { DiskUsageMeter } from "./disk-usage-meter"
import type { EntryAction } from "./entry-menu"
import { FilesBreadcrumb } from "./files-breadcrumb"
import { FilesTable } from "./files-table"
import { droppedFiles, queueFiles, type QueuedFile } from "../lib/drop"
import { UploadPanel } from "./upload-panel"

type DialogState =
  | { type: "newFile" | "newFolder" }
  | { type: "rename" | "chmod" | "extract"; entry: FileEntry }
  | { type: "move" | "copy" | "delete" | "archive"; targets: FileEntry[] }
  | { type: "overwrite"; files: QueuedFile[]; names: string[] }
  | null

type FilesBrowserProps = {
  subscriptionId: number
  path: string
  onNavigate: (path: string) => void
  onEdit: (path: string) => void
  /** Narrow pane next to the editor: icon-only toolbar, fewer columns. */
  compact?: boolean
  /** Path of the file open in the editor (highlighted when it is in this folder). */
  activeFile?: string | null
  /** No writing and no downloading: the listing only. */
  readOnly?: boolean
}

/**
 * The file list pane (left pane of the two-pane tool): a toolbar bar, the breadcrumb bar,
 * the table with selection and menus, a footer with the disk usage; drag & drop uploads.
 */
export function FilesBrowser({
  subscriptionId,
  path,
  onNavigate,
  onEdit,
  compact = false,
  activeFile = null,
  readOnly = false,
}: FilesBrowserProps) {
  const t = useMessages(filesMessages)
  const locale = INTL_LOCALES[useLocale()]
  const listing = useListing(subscriptionId, path)
  const usage = useDiskUsage(subscriptionId)
  const entries = useMemo(
    () => (listing.data?.path === path ? listing.data.entries : []),
    [listing.data, path]
  )
  const names = useMemo(() => entries.map((e) => e.name), [entries])
  const selection = useSelection(names)
  const ops = useFileOperations(subscriptionId)
  const uploads = useUploads(subscriptionId)
  const errorMessage = useFileErrorMessage()
  const [dialog, setDialog] = useState<DialogState>(null)
  const [dragging, setDragging] = useState(false)
  const dragDepth = useRef(0)
  const fileInput = useRef<HTMLInputElement>(null)

  const selectedEntries = entries.filter((e) => selection.selected.has(e.name))
  const taken = new Set(names)
  const pathOf = (entry: FileEntry) => joinPath(path, entry.name)
  const folderLabel = path ? `/${path}` : t.home

  function navigate(next: string) {
    selection.clear()
    onNavigate(next)
  }

  function download(targets: FileEntry[]) {
    const a = document.createElement("a")
    a.href = downloadUrl(subscriptionId, targets.map(pathOf))
    a.download = ""
    document.body.append(a)
    a.click()
    a.remove()
  }

  function open(entry: FileEntry) {
    if (entry.kind === "directory") {
      navigate(pathOf(entry))
    } else if (
      entry.kind === "file" &&
      isTextFile(entry.name) &&
      entry.size <= MAX_TEXT_BYTES
    ) {
      onEdit(pathOf(entry))
    } else if (entry.kind === "file") {
      download([entry])
    }
  }

  function act(action: EntryAction, targets: FileEntry[]) {
    const [first] = targets
    switch (action) {
      case "open":
      case "edit":
        return open(first)
      case "download":
        return download(targets)
      case "rename":
      case "chmod":
      case "extract":
        return openDialog({ type: action, entry: first })
      case "move":
      case "copy":
      case "delete":
      case "archive":
        return openDialog({ type: action, targets })
    }
  }

  const allOps = Object.values(ops)
  function openDialog(next: DialogState) {
    allOps.forEach((op) => op.reset())
    setDialog(next)
  }
  const close = () => setDialog(null)
  const done = { onSuccess: close }

  function queueUploads(files: QueuedFile[]) {
    const limit = usage.data?.upload_limit_bytes
    const fitting = files.filter(({ file }) => {
      if (limit !== undefined && file.size > limit) {
        toast.error(
          `${file.name}: ${t.uploads.tooLarge(formatBytes(limit, locale))}`
        )
        return false
      }
      return true
    })
    if (fitting.length === 0) return
    // Only files that land directly in this folder can overwrite something shown here.
    const clashes = fitting.map((f) => f.path).filter((n) => taken.has(n))
    if (clashes.length > 0) {
      openDialog({ type: "overwrite", files: fitting, names: clashes })
    } else {
      uploads.add(fitting, path)
    }
  }

  function onDrop(event: DragEvent) {
    event.preventDefault()
    dragDepth.current = 0
    setDragging(false)
    if (readOnly) return
    // Folders keep their structure; the items are read before the first await.
    void droppedFiles(event.dataTransfer.items).then(
      async ({ files, folders }) => {
        await uploads.createFolders(folders, path)
        queueUploads(files)
      }
    )
  }

  function onKeyDown(event: KeyboardEvent) {
    if ((event.target as HTMLElement).closest("input, textarea, [role=menu]"))
      return
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "a") {
      event.preventDefault()
      selection.selectAll()
    } else if (event.key === "Escape") {
      selection.clear()
    } else if (
      !readOnly &&
      (event.key === "Delete" || event.key === "Backspace") &&
      selectedEntries.length
    ) {
      event.preventDefault()
      openDialog({ type: "delete", targets: selectedEntries })
    } else if (event.key === "Enter" && selectedEntries.length === 1) {
      open(selectedEntries[0])
    }
  }

  const single = selectedEntries.length === 1 ? selectedEntries[0] : null
  const canExtract = single?.kind === "file" && isArchive(single.name)
  const archiveName = (targets: FileEntry[]) =>
    freeName(
      `${targets.length === 1 ? targets[0].name : baseName(path) || "archive"}.zip`,
      taken
    )
  const dialogError = (op: { error: unknown }) =>
    op.error ? errorMessage(op.error) : null

  return (
    <div
      className="relative flex h-full min-h-0 flex-1 flex-col outline-none"
      tabIndex={-1}
      onKeyDown={onKeyDown}
      onDragEnter={(event) => {
        if (![...event.dataTransfer.types].includes("Files")) return
        dragDepth.current++
        setDragging(true)
      }}
      onDragOver={(event) => {
        if ([...event.dataTransfer.types].includes("Files"))
          event.preventDefault()
      }}
      onDragLeave={() => {
        dragDepth.current = Math.max(0, dragDepth.current - 1)
        if (dragDepth.current === 0) setDragging(false)
      }}
      onDrop={onDrop}
      data-testid="files-browser"
    >
      <div className="flex min-h-11 shrink-0 flex-wrap items-center gap-2 border-b border-gray-alpha-100 px-3 py-2">
        {selectedEntries.length > 0 ? (
          <>
            <Button
              variant="ghost"
              size="icon-xs"
              onClick={selection.clear}
              aria-label={t.toolbar.clearSelection}
              title={t.toolbar.clearSelection}
            >
              <XIcon />
            </Button>
            <span className="mr-1 text-sm font-medium tabular-nums">
              {t.toolbar.selected(selectedEntries.length)}
            </span>
            {readOnly ? null : (
              <>
                <Button
                  aria-label={t.toolbar.download}
                  title={compact ? t.toolbar.download : undefined}
                  variant="outline"
                  size={compact ? "icon-xs" : "xs"}
                  onClick={() => download(selectedEntries)}
                >
                  <DownloadIcon />
                  {compact ? null : t.toolbar.download}
                </Button>
                <Button
                  aria-label={t.toolbar.archive}
                  title={compact ? t.toolbar.archive : undefined}
                  variant="outline"
                  size={compact ? "icon-xs" : "xs"}
                  onClick={() =>
                    openDialog({ type: "archive", targets: selectedEntries })
                  }
                >
                  <ArchiveIcon />
                  {compact ? null : t.toolbar.archive}
                </Button>
                {canExtract && single ? (
                  <Button
                    aria-label={t.toolbar.extract}
                    title={compact ? t.toolbar.extract : undefined}
                    variant="outline"
                    size={compact ? "icon-xs" : "xs"}
                    onClick={() =>
                      openDialog({ type: "extract", entry: single })
                    }
                  >
                    <PackageOpenIcon />
                    {compact ? null : t.toolbar.extract}
                  </Button>
                ) : null}
                <Button
                  aria-label={t.toolbar.delete}
                  title={compact ? t.toolbar.delete : undefined}
                  variant="destructive"
                  size={compact ? "icon-xs" : "xs"}
                  onClick={() =>
                    openDialog({ type: "delete", targets: selectedEntries })
                  }
                >
                  <Trash2Icon />
                  {compact ? null : t.toolbar.delete}
                </Button>
              </>
            )}
          </>
        ) : readOnly ? null : (
          <>
            <Button
              aria-label={t.toolbar.upload}
              title={compact ? t.toolbar.upload : undefined}
              size={compact ? "icon-xs" : "xs"}
              onClick={() => fileInput.current?.click()}
            >
              <UploadIcon />
              {compact ? null : t.toolbar.upload}
            </Button>
            <Button
              aria-label={t.toolbar.newFile}
              title={compact ? t.toolbar.newFile : undefined}
              variant="outline"
              size={compact ? "icon-xs" : "xs"}
              onClick={() => openDialog({ type: "newFile" })}
            >
              <FilePlusIcon />
              {compact ? null : t.toolbar.newFile}
            </Button>
            <Button
              aria-label={t.toolbar.newFolder}
              title={compact ? t.toolbar.newFolder : undefined}
              variant="outline"
              size={compact ? "icon-xs" : "xs"}
              onClick={() => openDialog({ type: "newFolder" })}
            >
              <FolderPlusIcon />
              {compact ? null : t.toolbar.newFolder}
            </Button>
          </>
        )}
        <div className="ml-auto flex items-center gap-3">
          <Button
            variant="ghost"
            size="icon-xs"
            onClick={() => {
              void listing.refetch()
              void usage.refetch()
            }}
            aria-label={t.toolbar.refresh}
            title={t.toolbar.refresh}
          >
            {listing.isFetching ? <Spinner /> : <RefreshCwIcon />}
          </Button>
        </div>
        <input
          ref={fileInput}
          type="file"
          multiple
          className="hidden"
          data-testid="upload-input"
          onChange={(event) => {
            queueUploads(queueFiles([...(event.target.files ?? [])]))
            event.target.value = ""
          }}
        />
      </div>

      <div className="flex min-h-9 shrink-0 items-center border-b border-gray-alpha-100 px-2 py-1">
        <FilesBreadcrumb path={path} onNavigate={navigate} />
      </div>

      <PaneBody>
        <QueryBoundary query={listing}>
          {() =>
            entries.length === 0 ? (
              <>
                {path ? (
                  <FilesTable
                    entries={[]}
                    selection={selection}
                    onParent={() => navigate(parentPath(path))}
                    onOpen={open}
                    onAction={act}
                    readOnly={readOnly}
                  />
                ) : null}
                <EmptyState
                  className="m-3"
                  icon={UploadIcon}
                  title={t.empty.title}
                  description={t.empty.description}
                  action={
                    readOnly ? undefined : (
                      <Button onClick={() => fileInput.current?.click()}>
                        <UploadIcon />
                        {t.toolbar.upload}
                      </Button>
                    )
                  }
                />
              </>
            ) : (
              <FilesTable
                entries={entries}
                selection={selection}
                onParent={path ? () => navigate(parentPath(path)) : undefined}
                onOpen={open}
                onAction={act}
                readOnly={readOnly}
                compact={compact}
                active={
                  activeFile && parentPath(activeFile) === path
                    ? baseName(activeFile)
                    : null
                }
              />
            )
          }
        </QueryBoundary>
      </PaneBody>

      <PaneFooter className="justify-between">
        <DiskUsageMeter subscriptionId={subscriptionId} />
        {entries.length ? (
          <span className="text-xm text-subtle tabular-nums">
            {t.toolbar.items(entries.length)}
          </span>
        ) : null}
      </PaneFooter>

      {dragging ? (
        <div className="pointer-events-none absolute inset-2 z-20 flex flex-col items-center justify-center gap-1 rounded-xl border-2 border-dashed border-gray-alpha-400 bg-background/85 text-center backdrop-blur-[2px]">
          <div className="mb-3 center size-15 rounded-xl border border-border bg-background">
            <UploadIcon strokeWidth={1.5} className="size-6 text-foreground" />
          </div>
          <p className="text-md font-medium">{t.drop.title}</p>
          <p className="text-sm text-secondary">
            {t.drop.description(folderLabel)}
          </p>
        </div>
      ) : null}

      <UploadPanel {...uploads} />

      <NameDialog
        open={dialog?.type === "newFile"}
        onOpenChange={close}
        title={t.dialogs.newFile.title}
        label={t.dialogs.newFile.label}
        submitLabel={t.dialogs.newFile.submit}
        initialName={freeName("untitled.txt", taken)}
        isPending={ops.createFile.isPending}
        error={dialogError(ops.createFile)}
        onSubmit={(name) =>
          ops.createFile.mutate(joinPath(path, name), {
            onSuccess: (entry) => {
              close()
              if (isTextFile(entry.name)) onEdit(joinPath(path, entry.name))
            },
          })
        }
      />
      <NameDialog
        open={dialog?.type === "newFolder"}
        onOpenChange={close}
        title={t.dialogs.newFolder.title}
        label={t.dialogs.newFolder.label}
        submitLabel={t.dialogs.newFolder.submit}
        initialName={freeName("new-folder", taken)}
        isPending={ops.createDir.isPending}
        error={dialogError(ops.createDir)}
        onSubmit={(name) => ops.createDir.mutate(joinPath(path, name), done)}
      />
      {dialog?.type === "rename" ? (
        <NameDialog
          open
          onOpenChange={close}
          title={t.dialogs.rename.title}
          label={t.dialogs.rename.label}
          submitLabel={t.dialogs.rename.submit}
          initialName={dialog.entry.name}
          isPending={ops.rename.isPending}
          error={dialogError(ops.rename)}
          onSubmit={(name) =>
            ops.rename.mutate(
              { from: pathOf(dialog.entry), to: joinPath(path, name) },
              done
            )
          }
        />
      ) : null}
      {dialog?.type === "archive" ? (
        <NameDialog
          open
          onOpenChange={close}
          title={t.dialogs.archive.title}
          description={t.dialogs.archive.description(dialog.targets.length)}
          label={t.dialogs.archive.label}
          submitLabel={t.dialogs.archive.submit}
          initialName={archiveName(dialog.targets)}
          isPending={ops.zip.isPending}
          error={dialogError(ops.zip)}
          onSubmit={(name) =>
            ops.zip.mutate(
              {
                paths: dialog.targets.map(pathOf),
                destination: joinPath(
                  path,
                  /\.zip$/i.test(name) ? name : `${name}.zip`
                ),
              },
              {
                onSuccess: () => {
                  close()
                  selection.clear()
                },
              }
            )
          }
        />
      ) : null}
      {dialog?.type === "extract" ? (
        <NameDialog
          open
          onOpenChange={close}
          title={t.dialogs.extract.title}
          description={t.dialogs.extract.description}
          label={t.dialogs.extract.label}
          submitLabel={t.dialogs.extract.submit}
          initialName={freeName(archiveStem(dialog.entry.name), taken)}
          isPending={ops.extract.isPending}
          error={dialogError(ops.extract)}
          onSubmit={(name) =>
            ops.extract.mutate(
              { path: pathOf(dialog.entry), destination: joinPath(path, name) },
              done
            )
          }
        />
      ) : null}
      {dialog && (dialog.type === "move" || dialog.type === "copy") ? (
        <MoveDialog
          open
          onOpenChange={close}
          mode={dialog.type}
          count={dialog.targets.length}
          initialFolder={path}
          isPending={ops.transfer.isPending}
          error={dialogError(ops.transfer)}
          onSubmit={(folder, mode) =>
            ops.transfer.mutate(
              { paths: dialog.targets.map(pathOf), folder, mode },
              {
                onSuccess: () => {
                  close()
                  selection.clear()
                },
              }
            )
          }
        />
      ) : null}
      {dialog?.type === "chmod" ? (
        <ChmodDialog
          open
          onOpenChange={close}
          name={dialog.entry.name}
          mode={dialog.entry.mode}
          isPending={ops.chmod.isPending}
          error={dialogError(ops.chmod)}
          onSubmit={(mode) =>
            ops.chmod.mutate({ path: pathOf(dialog.entry), mode }, done)
          }
        />
      ) : null}
      <DeleteDialog
        open={dialog?.type === "delete"}
        onOpenChange={close}
        names={
          dialog?.type === "delete" ? dialog.targets.map((e) => e.name) : []
        }
        isPending={ops.remove.isPending}
        error={dialogError(ops.remove)}
        onConfirm={() =>
          dialog?.type === "delete" &&
          ops.remove.mutate(dialog.targets.map(pathOf), {
            onSuccess: () => {
              close()
              selection.clear()
            },
          })
        }
      />
      <FormDialog
        open={dialog?.type === "overwrite"}
        onOpenChange={close}
        title={t.toolbar.upload}
        description={
          dialog?.type === "overwrite"
            ? t.uploads.overwrite(dialog.names.join(", "))
            : undefined
        }
        submitLabel={t.toolbar.upload}
        isPending={false}
        onSubmit={() => {
          if (dialog?.type === "overwrite") uploads.add(dialog.files, path)
          close()
        }}
      />
    </div>
  )
}
