/** Ends the private name of a project without a domain; it never resolves (`hosting/private_name.rs`). */
const PRIVATE_SUFFIX = ".metrial.internal"

/** What a project or subscription is called: its name, else its domain. */
export function projectName(p: {
  name?: string | null
  domain: string
}): string {
  return p.name ?? siteName(p.domain)
}

/** A site's name to show: the private one of a project without a domain loses its suffix. */
export function siteName(name: string): string {
  return name.endsWith(PRIVATE_SUFFIX)
    ? name.slice(0, -PRIVATE_SUFFIX.length)
    : name
}

/** Whether a site has a public address: private names get no link, DNS or certificate. */
export function hasAddress(name: string): boolean {
  return !name.endsWith(PRIVATE_SUFFIX)
}
