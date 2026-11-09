/** A file to upload and where it goes below the current folder (`photos/2024/a.jpg`). */
export type QueuedFile = { file: File; path: string }

/** Plain files, e.g. from the file picker: they go straight into the current folder. */
export function queueFiles(files: File[]): QueuedFile[] {
  return files.map((file) => ({ file, path: file.name }))
}

function readBatch(reader: FileSystemDirectoryReader) {
  return new Promise<FileSystemEntry[]>((resolve, reject) =>
    reader.readEntries(resolve, reject)
  )
}

async function walk(
  entry: FileSystemEntry,
  prefix: string,
  out: QueuedFile[],
  folders: string[]
): Promise<void> {
  if (entry.isFile) {
    const file = await new Promise<File>((resolve, reject) =>
      (entry as FileSystemFileEntry).file(resolve, reject)
    )
    out.push({ file, path: prefix + entry.name })
    return
  }
  if (!entry.isDirectory) return
  // Parents come before their children, so the folders can be created in order.
  folders.push(prefix + entry.name)
  const reader = (entry as FileSystemDirectoryEntry).createReader()
  // readEntries returns at most ~100 entries per call: read until it is empty.
  for (;;) {
    const batch = await readBatch(reader)
    if (batch.length === 0) break
    for (const child of batch)
      await walk(child, `${prefix}${entry.name}/`, out, folders)
  }
}

/** A drop: its files and every folder (empty ones too) as paths below the current folder. */
export type Dropped = { files: QueuedFile[]; folders: string[] }

/**
 * Files and folders of a drop, with their structure. The entries must be taken from the
 * event before the first `await`, so this reads them synchronously and walks afterwards.
 * Folders are listed parents first so empty ones can be created too.
 */
export async function droppedFiles(
  items: DataTransferItemList
): Promise<Dropped> {
  const entries: FileSystemEntry[] = []
  const fallback: File[] = []
  for (const item of items) {
    if (item.kind !== "file") continue
    const entry = item.webkitGetAsEntry?.() ?? null
    if (entry) {
      entries.push(entry)
    } else {
      const file = item.getAsFile()
      if (file) fallback.push(file)
    }
  }
  const files: QueuedFile[] = queueFiles(fallback)
  const folders: string[] = []
  for (const entry of entries) await walk(entry, "", files, folders)
  return { files, folders }
}
