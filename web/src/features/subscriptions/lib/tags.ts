export const MAX_TAGS = 20

const TAG_PATTERN = /^[a-z0-9._-]{1,40}$/

/** Lowercased and trimmed, as the server stores it. */
export function normalizeTag(raw: string): string {
  return raw.trim().toLowerCase()
}

export function isValidTag(tag: string): boolean {
  return TAG_PATTERN.test(tag)
}
