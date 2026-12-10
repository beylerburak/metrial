/** The search box's tokens (`site:`, `status:`, `kind:`, `method:`): what the user is typing. */
export type TokenKey = "site" | "status" | "kind" | "method"

export const TOKEN_KEYS: TokenKey[] = ["site", "status", "kind", "method"]

export const STATUS_SUGGESTIONS = ["5xx", "4xx", "404", "500", "502", "503"]
export const KIND_SUGGESTIONS = ["access", "error"]
export const METHOD_SUGGESTIONS = ["GET", "POST", "PUT", "DELETE", "HEAD"]

export type TypingToken = { key: TokenKey; value: string; start: number }

/**
 * The token being typed at the end of `text` when it is `key:value` of a known key (an open
 * quote makes it free text: nothing to suggest). `start` is where the token begins.
 */
export function typingToken(text: string): TypingToken | null {
  const start = text.search(/\S*$/)
  const token = text.slice(start)
  const colon = token.indexOf(":")
  if (colon < 1 || token.includes('"')) return null
  const key = token.slice(0, colon).toLowerCase()
  if (!TOKEN_KEYS.includes(key as TokenKey)) return null
  return { key: key as TokenKey, value: token.slice(colon + 1), start }
}

/** `text` with the token being typed replaced by `key:value ` (ready for the next word). */
export function applySuggestion(
  text: string,
  token: TypingToken,
  value: string
): string {
  return `${text.slice(0, token.start)}${token.key}:${value} `
}

/** Suggestions for a token: the candidates that start with what is typed (case-insensitive). */
export function suggestionsFor(token: TypingToken, sites: string[]): string[] {
  const pool =
    token.key === "site"
      ? sites
      : token.key === "status"
        ? STATUS_SUGGESTIONS
        : token.key === "kind"
          ? KIND_SUGGESTIONS
          : METHOD_SUGGESTIONS
  const typed = token.value.toLowerCase()
  return pool
    .filter(
      (v) => v.toLowerCase().startsWith(typed) && v.toLowerCase() !== typed
    )
    .slice(0, 8)
}
