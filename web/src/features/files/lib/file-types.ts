import {
  FileArchiveIcon,
  FileCodeIcon,
  FileIcon,
  FileImageIcon,
  FileTextIcon,
  FolderIcon,
  LinkIcon,
  type LucideIcon,
} from "lucide-react"

import type { FileEntry } from "../types"

const CODE = new Set([
  "js",
  "mjs",
  "cjs",
  "jsx",
  "ts",
  "tsx",
  "php",
  "phtml",
  "html",
  "htm",
  "css",
  "scss",
  "less",
  "json",
  "xml",
  "svg",
  "yml",
  "yaml",
  "py",
  "rb",
  "sh",
  "bash",
  "sql",
  "conf",
  "ini",
  "toml",
  "vue",
  "go",
  "rs",
  "java",
  "c",
  "h",
  "cpp",
])
const TEXT = new Set([
  "txt",
  "md",
  "markdown",
  "log",
  "csv",
  "env",
  "htaccess",
  "gitignore",
  "editorconfig",
  "lock",
  "map",
  "tpl",
  "twig",
  "blade",
  "mustache",
])
const TEXT_NAMES = new Set([
  ".htaccess",
  ".htpasswd",
  ".env",
  ".gitignore",
  ".user.ini",
  "dockerfile",
  "makefile",
  "readme",
  "license",
  "robots.txt",
  "composer.lock",
])
const IMAGES = new Set([
  "png",
  "jpg",
  "jpeg",
  "gif",
  "webp",
  "avif",
  "ico",
  "bmp",
])

export function extension(name: string): string {
  const lower = name.toLowerCase()
  const i = lower.lastIndexOf(".")
  return i <= 0
    ? lower.startsWith(".")
      ? lower.slice(1)
      : ""
    : lower.slice(i + 1)
}

/** Files the editor opens directly; others may still be text (the server checks UTF-8). */
export function isTextFile(name: string): boolean {
  const ext = extension(name)
  return (
    CODE.has(ext) ||
    TEXT.has(ext) ||
    TEXT_NAMES.has(name.toLowerCase()) ||
    (!name.includes(".") && name.length > 0)
  )
}

/** The editor refuses bigger files (same limit as the server). */
export const MAX_TEXT_BYTES = 2 * 1024 * 1024

export function entryIcon(entry: FileEntry): LucideIcon {
  if (entry.kind === "directory") return FolderIcon
  if (entry.kind === "symlink") return LinkIcon
  const ext = extension(entry.name)
  if (/\.(zip|tar\.gz|tgz|gz|rar|7z)$/i.test(entry.name)) return FileArchiveIcon
  if (IMAGES.has(ext)) return FileImageIcon
  if (CODE.has(ext)) return FileCodeIcon
  if (isTextFile(entry.name)) return FileTextIcon
  return FileIcon
}
