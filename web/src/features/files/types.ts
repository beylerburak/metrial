export type EntryKind = "file" | "directory" | "symlink" | "other"

export type FileEntry = {
  name: string
  kind: EntryKind
  size: number
  modified_unix: number | null
  /** Permission bits, e.g. 0o644 = 420. */
  mode: number
  symlink_target: string | null
}

export type Listing = {
  /** Relative to the subscription home; "" is the home itself. */
  path: string
  entries: FileEntry[]
}

export type TextFile = {
  path: string
  text: string
  size: number
  modified_unix: number | null
}

export type DiskUsage = {
  bytes: number
  entries: number
  quota_bytes: number | null
  upload_limit_bytes: number
}

export type UploadState = {
  id: string
  path: string
  size: number
  received: number
}

export type Usage = { bytes: number; entries: number }

export type Extracted = { destination: string; bytes: number; entries: number }
