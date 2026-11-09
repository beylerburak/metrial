/** Paths are relative to the subscription home, without leading or trailing slashes. */

export function joinPath(dir: string, name: string): string {
  return dir ? `${dir}/${name}` : name
}

export function parentPath(path: string): string {
  const i = path.lastIndexOf("/")
  return i < 0 ? "" : path.slice(0, i)
}

export function baseName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1)
}

export function cleanPath(path: string): string {
  return path
    .split("/")
    .filter((part) => part && part !== ".")
    .join("/")
}

/** `a/b/c` -> `["a", "a/b", "a/b/c"]` with their names, for the breadcrumb. */
export function crumbs(path: string): { name: string; path: string }[] {
  const parts = cleanPath(path).split("/").filter(Boolean)
  return parts.map((name, i) => ({
    name,
    path: parts.slice(0, i + 1).join("/"),
  }))
}

/** A name that does not clash with `taken`: `site.zip`, `site (2).zip`, ... */
export function freeName(name: string, taken: Set<string>): string {
  if (!taken.has(name)) {
    return name
  }
  const match = /^(.*?)((?:\.tar)?\.[^.]+)?$/.exec(name)
  const stem = match?.[1] || name
  const ext = match?.[2] ?? ""
  for (let n = 2; ; n++) {
    const candidate = `${stem} (${n})${ext}`
    if (!taken.has(candidate)) {
      return candidate
    }
  }
}

export function isArchive(name: string): boolean {
  return /\.(zip|tar\.gz|tgz)$/i.test(name)
}

/** `site.tar.gz` -> `site` */
export function archiveStem(name: string): string {
  return name.replace(/\.(zip|tar\.gz|tgz)$/i, "") || "extracted"
}

/** A valid single path component typed by a person. */
export function validName(name: string): boolean {
  const n = name.trim()
  return (
    n.length > 0 &&
    n !== "." &&
    n !== ".." &&
    !n.includes("/") &&
    !n.includes("\\") &&
    !n.startsWith(".metrial-files-")
  )
}
