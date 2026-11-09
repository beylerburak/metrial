import type { Locale } from "./locales"
import { useLocale } from "./locale-context"

/** Per-feature dictionaries: English is the source shape, every locale must match it. */
export type Messages<T> = Record<Locale, T>

export function defineMessages<T>(
  messages: { en: T } & Record<Exclude<Locale, "en">, T>
): Messages<T> {
  return messages
}

export function useMessages<T>(messages: Messages<T>): T {
  return messages[useLocale()]
}
