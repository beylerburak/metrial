import { ApiError, apiRequest, type ApiErrorBody } from "@/lib/api-client"

import type {
  DiskUsage,
  Extracted,
  FileEntry,
  Listing,
  TextFile,
  UploadState,
  Usage,
} from "./types"

export const filesQueryKey = (subscriptionId: number) =>
  ["files", subscriptionId] as const

export const listingQueryKey = (subscriptionId: number, path: string) =>
  ["files", subscriptionId, "list", path] as const

export const usageQueryKey = (subscriptionId: number) =>
  ["files", subscriptionId, "usage"] as const

export const textFileQueryKey = (subscriptionId: number, path: string) =>
  ["files", subscriptionId, "text", path] as const

/** The bits of the subscription the file manager pages show. */
export type SubscriptionHeader = {
  id: number
  domain: string
  status: string
  container_tier_effective: string
}

export const subscriptionHeaderQueryKey = (subscriptionId: number) =>
  ["files", subscriptionId, "subscription"] as const

export function fetchSubscriptionHeader(
  id: number
): Promise<SubscriptionHeader> {
  return apiRequest<SubscriptionHeader>(`/subscriptions/${id}`)
}

const base = (id: number) => `/subscriptions/${id}/files`
const q = (path: string) => `?path=${encodeURIComponent(path)}`

export function fetchListing(id: number, path: string): Promise<Listing> {
  return apiRequest<Listing>(`${base(id)}${q(path)}`)
}

export function fetchUsage(id: number): Promise<DiskUsage> {
  return apiRequest<DiskUsage>(`${base(id)}/usage`)
}

export function fetchTextFile(id: number, path: string): Promise<TextFile> {
  return apiRequest<TextFile>(`${base(id)}/text${q(path)}`)
}

export function saveTextFile(
  id: number,
  path: string,
  text: string
): Promise<FileEntry> {
  return apiRequest<FileEntry>(`${base(id)}/text`, {
    method: "PUT",
    body: { path, text },
  })
}

export function createFile(id: number, path: string): Promise<FileEntry> {
  return apiRequest(`${base(id)}/file`, { method: "POST", body: { path } })
}

export function createDir(id: number, path: string): Promise<FileEntry> {
  return apiRequest(`${base(id)}/dir`, { method: "POST", body: { path } })
}

export function moveEntry(
  id: number,
  from: string,
  to: string
): Promise<FileEntry> {
  return apiRequest(`${base(id)}/move`, { method: "POST", body: { from, to } })
}

export function copyEntry(
  id: number,
  from: string,
  to: string
): Promise<Usage> {
  return apiRequest(`${base(id)}/copy`, { method: "POST", body: { from, to } })
}

export function deleteEntries(
  id: number,
  paths: string[]
): Promise<{ deleted: string[] }> {
  return apiRequest(`${base(id)}/delete`, {
    method: "POST",
    body: { paths, confirm: true },
  })
}

export function chmodEntry(
  id: number,
  path: string,
  mode: string
): Promise<FileEntry> {
  return apiRequest(`${base(id)}/chmod`, {
    method: "POST",
    body: { path, mode },
  })
}

export function zipEntries(
  id: number,
  paths: string[],
  destination: string
): Promise<Usage> {
  return apiRequest(`${base(id)}/zip`, {
    method: "POST",
    body: { paths, destination },
  })
}

export function extractArchive(
  id: number,
  path: string,
  destination: string
): Promise<Extracted> {
  return apiRequest(`${base(id)}/extract`, {
    method: "POST",
    body: { path, destination },
  })
}

/** A URL the browser downloads directly (streamed, folders and selections as .zip). */
export function downloadUrl(id: number, paths: string[]): string {
  const query =
    paths.length === 1
      ? q(paths[0])
      : `?paths=${encodeURIComponent(JSON.stringify(paths))}`
  return `/api${base(id)}/download${query}`
}

export function beginUpload(
  id: number,
  path: string,
  size: number
): Promise<UploadState> {
  return apiRequest(`${base(id)}/uploads`, {
    method: "POST",
    body: { path, size },
  })
}

export function uploadStatus(id: number, upload: string): Promise<UploadState> {
  return apiRequest(`${base(id)}/uploads/${encodeURIComponent(upload)}`)
}

export function finishUpload(id: number, upload: string): Promise<FileEntry> {
  return apiRequest(
    `${base(id)}/uploads/${encodeURIComponent(upload)}/finish`,
    {
      method: "POST",
    }
  )
}

export function cancelUpload(id: number, upload: string): Promise<void> {
  return apiRequest(`${base(id)}/uploads/${encodeURIComponent(upload)}`, {
    method: "DELETE",
  })
}

/**
 * Sends one chunk with XHR (fetch has no upload progress). `onProgress` gets the bytes of
 * this chunk sent so far.
 */
export function uploadChunk(
  id: number,
  upload: string,
  offset: number,
  chunk: Blob,
  onProgress: (sent: number) => void,
  signal: AbortSignal
): Promise<UploadState> {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest()
    xhr.open(
      "PUT",
      `/api${base(id)}/uploads/${encodeURIComponent(upload)}?offset=${offset}`
    )
    xhr.withCredentials = true
    xhr.setRequestHeader("Content-Type", "application/octet-stream")
    xhr.upload.onprogress = (event) => onProgress(event.loaded)
    xhr.onload = () => {
      if (xhr.status >= 200 && xhr.status < 300) {
        resolve(JSON.parse(xhr.responseText) as UploadState)
        return
      }
      let body: ApiErrorBody = {}
      try {
        body = JSON.parse(xhr.responseText) as ApiErrorBody
      } catch {
        // Not JSON: keep the status text.
      }
      reject(new ApiError(xhr.status, body.error ?? xhr.statusText, body))
    }
    xhr.onerror = () => reject(new TypeError("network error"))
    xhr.onabort = () => reject(new DOMException("aborted", "AbortError"))
    signal.addEventListener("abort", () => xhr.abort(), { once: true })
    xhr.send(chunk)
  })
}
