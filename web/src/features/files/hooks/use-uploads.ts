import { useQueryClient } from "@tanstack/react-query"
import { useCallback, useEffect, useRef, useState } from "react"
import { toast } from "sonner"

import { actionsQueryKey } from "@/features/activity"
import { useMessages } from "@/i18n"
import { ApiError } from "@/lib/api-client"

import {
  beginUpload,
  cancelUpload,
  createDir,
  filesQueryKey,
  finishUpload,
  uploadChunk,
  uploadStatus,
} from "../api"
import type { QueuedFile } from "../lib/drop"
import { joinPath } from "../lib/paths"
import { filesMessages } from "../messages"
import { useFileErrorMessage } from "./use-file-action"

/** Resume granularity: a failed upload continues after the last finished chunk. */
const CHUNK = 8 * 1024 * 1024
const PARALLEL = 2
const RETRIES = 3

export type UploadStatus =
  "waiting" | "uploading" | "done" | "failed" | "cancelled"

export type UploadItem = {
  key: string
  name: string
  /** Destination relative to the home. */
  path: string
  size: number
  sent: number
  status: UploadStatus
  error?: string
}

type Job = { file: File; uploadId?: string; controller?: AbortController }

/** Upload queue with per-file progress, resumable chunks, retry and cancel. */
export function useUploads(subscriptionId: number) {
  const [items, setItems] = useState<UploadItem[]>([])
  const jobs = useRef(new Map<string, Job>())
  const running = useRef(0)
  /** Keys handed to `run` and not yet settled (guards against double starts). */
  const started = useRef(new Set<string>())
  const queryClient = useQueryClient()
  const errorMessage = useFileErrorMessage()
  const t = useMessages(filesMessages)
  const finishedBatch = useRef(0)

  const patch = useCallback((key: string, change: Partial<UploadItem>) => {
    setItems((list) =>
      list.map((item) => (item.key === key ? { ...item, ...change } : item))
    )
  }, [])

  const refresh = useCallback(() => {
    void queryClient.invalidateQueries({
      queryKey: filesQueryKey(subscriptionId),
      predicate: (query) => query.queryKey[2] !== "text",
    })
    void queryClient.invalidateQueries({ queryKey: actionsQueryKey })
  }, [queryClient, subscriptionId])

  const run = useCallback(
    async (item: UploadItem) => {
      const job = jobs.current.get(item.key)
      if (!job) {
        patch(item.key, { status: "cancelled" })
        return
      }
      const controller = new AbortController()
      job.controller = controller
      patch(item.key, { status: "uploading", error: undefined })
      try {
        let offset = 0
        if (job.uploadId) {
          offset = (await uploadStatus(subscriptionId, job.uploadId)).received
        } else {
          job.uploadId = (
            await beginUpload(subscriptionId, item.path, item.size)
          ).id
        }
        const id = job.uploadId
        let failures = 0
        while (offset < item.size) {
          const chunk = job.file.slice(offset, offset + CHUNK)
          const start = offset
          try {
            offset = (
              await uploadChunk(
                subscriptionId,
                id,
                start,
                chunk,
                (sent) => patch(item.key, { sent: start + sent }),
                controller.signal
              )
            ).received
            failures = 0
          } catch (error) {
            if (controller.signal.aborted || ++failures > RETRIES) throw error
            if (
              error instanceof ApiError &&
              error.status < 500 &&
              error.status !== 409
            ) {
              throw error
            }
            // Network hiccup or offset drift: ask the server where to continue.
            await new Promise((r) => setTimeout(r, 500 * failures))
            offset = (await uploadStatus(subscriptionId, id)).received
          }
          patch(item.key, { sent: offset })
        }
        await finishUpload(subscriptionId, id)
        jobs.current.delete(item.key)
        patch(item.key, { status: "done", sent: item.size })
        finishedBatch.current++
      } catch (error) {
        if (controller.signal.aborted) {
          patch(item.key, { status: "cancelled" })
        } else {
          patch(item.key, { status: "failed", error: errorMessage(error) })
        }
      }
    },
    [errorMessage, patch, subscriptionId]
  )

  // Starts waiting items while fewer than PARALLEL run.
  useEffect(() => {
    const waiting = items.filter((i) => i.status === "waiting")
    for (const item of waiting) {
      if (running.current >= PARALLEL) break
      if (started.current.has(item.key)) continue
      started.current.add(item.key)
      running.current++
      patch(item.key, { status: "uploading" })
      void run(item).finally(() => {
        started.current.delete(item.key)
        running.current--
        refresh()
        setItems((list) => [...list])
      })
    }
    const busy = items.some(
      (i) => i.status === "waiting" || i.status === "uploading"
    )
    if (!busy && finishedBatch.current > 0) {
      toast.success(t.uploads.uploaded(finishedBatch.current))
      finishedBatch.current = 0
    }
  }, [items, patch, refresh, run, t.uploads])

  const add = useCallback((files: QueuedFile[], folder: string) => {
    const added = files.map(({ file, path }) => {
      const key = `${Date.now()}-${Math.random().toString(36).slice(2)}`
      jobs.current.set(key, { file })
      return {
        key,
        name: path,
        path: joinPath(folder, path),
        size: file.size,
        sent: 0,
        status: "waiting" as const,
      }
    })
    setItems((list) => [...list, ...added])
  }, [])

  /** Creates dropped folders (parents first), empty ones included; existing ones are kept. */
  const createFolders = useCallback(
    async (folders: string[], folder: string) => {
      for (const name of folders) {
        try {
          await createDir(subscriptionId, joinPath(folder, name))
        } catch (error) {
          if (error instanceof ApiError && error.status === 409) continue
          toast.error(`${name}: ${errorMessage(error)}`)
          break
        }
      }
      if (folders.length > 0) refresh()
    },
    [errorMessage, refresh, subscriptionId]
  )

  const cancel = useCallback(
    (key: string) => {
      const job = jobs.current.get(key)
      job?.controller?.abort()
      if (job?.uploadId) {
        void cancelUpload(subscriptionId, job.uploadId).catch(() => undefined)
      }
      jobs.current.delete(key)
      patch(key, { status: "cancelled" })
    },
    [patch, subscriptionId]
  )

  const retry = useCallback(
    (key: string) => patch(key, { status: "waiting", error: undefined }),
    [patch]
  )

  const clearFinished = useCallback(() => {
    setItems((list) =>
      list.filter((i) => i.status === "waiting" || i.status === "uploading")
    )
  }, [])

  // A batch that finished without failures clears itself after a moment.
  const settled =
    items.length > 0 &&
    items.every((i) => i.status === "done" || i.status === "cancelled")
  useEffect(() => {
    if (!settled) return
    const timer = setTimeout(clearFinished, 5000)
    return () => clearTimeout(timer)
  }, [settled, clearFinished])

  // Leaving the page aborts running chunks; the server keeps the staging file for a resume
  // and expires it after a day.
  useEffect(() => {
    const all = jobs.current
    return () => all.forEach((job) => job.controller?.abort())
  }, [])

  return { items, add, createFolders, cancel, retry, clearFinished }
}
