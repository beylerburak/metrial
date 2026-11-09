import { useMessages } from "@/i18n"

import {
  chmodEntry,
  copyEntry,
  createDir,
  createFile,
  deleteEntries,
  extractArchive,
  moveEntry,
  zipEntries,
} from "../api"
import { baseName, cleanPath, joinPath } from "../lib/paths"
import { filesMessages } from "../messages"
import { useFileAction } from "./use-file-action"

/** Every write of the browser, each refreshing listings and the activity log. */
export function useFileOperations(subscriptionId: number) {
  const t = useMessages(filesMessages).toasts
  const id = subscriptionId
  const quiet = { toastErrors: false }

  return {
    createFile: useFileAction(
      id,
      (path: string) => createFile(id, path),
      (e) => t.created(e.name),
      quiet
    ),
    createDir: useFileAction(
      id,
      (path: string) => createDir(id, path),
      (e) => t.created(e.name),
      quiet
    ),
    rename: useFileAction(
      id,
      ({ from, to }: { from: string; to: string }) => moveEntry(id, from, to),
      (e) => t.renamed(e.name),
      quiet
    ),
    /** Moves or copies every path into `folder`, keeping the names. */
    transfer: useFileAction(
      id,
      async ({
        paths,
        folder,
        mode,
      }: {
        paths: string[]
        folder: string
        mode: "move" | "copy"
      }) => {
        const dest = cleanPath(folder)
        for (const path of paths) {
          const to = joinPath(dest, baseName(path))
          if (mode === "move") {
            await moveEntry(id, path, to)
          } else {
            await copyEntry(id, path, to)
          }
        }
      },
      (_, v) =>
        v.mode === "move" ? t.moved(v.paths.length) : t.copied(v.paths.length),
      quiet
    ),
    remove: useFileAction(
      id,
      (paths: string[]) => deleteEntries(id, paths),
      (d) => t.deleted(d.deleted.length),
      quiet
    ),
    chmod: useFileAction(
      id,
      ({ path, mode }: { path: string; mode: string }) =>
        chmodEntry(id, path, mode),
      (_, v) => t.chmod(v.mode),
      quiet
    ),
    zip: useFileAction(
      id,
      ({ paths, destination }: { paths: string[]; destination: string }) =>
        zipEntries(id, paths, destination),
      (_, v) => t.archived(baseName(v.destination)),
      quiet
    ),
    extract: useFileAction(
      id,
      ({ path, destination }: { path: string; destination: string }) =>
        extractArchive(id, path, destination),
      (d) => t.extracted(baseName(d.destination)),
      quiet
    ),
  }
}

export type FileOperations = ReturnType<typeof useFileOperations>
