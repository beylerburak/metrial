import type { Locale } from "./locales"
import { useLocale } from "./locale-context"
import {
  RECORD_WORDS,
  useRecordTerm,
  type RecordTerm,
  type RecordWords,
} from "./record-term"

/** Per-feature dictionaries: English is the source shape, every locale must match it. */
export type Messages<T> = Record<Locale, T>

type Source<T> = { en: T } & Record<Exclude<Locale, "en">, T>

export function defineMessages<T>(messages: Source<T>): Messages<T> {
  return messages
}

/** The subscription wording of the dictionaries made by `defineRecordMessages`. */
const subscriptionWording = new WeakMap<object, unknown>()

/**
 * Texts about a project or subscription. Written once with the words as `w.project`,
 * `w.projeyi`…; `useMessages` returns them in the term of the open view.
 */
export function defineRecordMessages<T, Other extends T = T>(
  build: (w: RecordWords) => { en: T } & Record<Exclude<Locale, "en">, Other>
): Messages<T> {
  const messages: Messages<T> = build(RECORD_WORDS.project)
  subscriptionWording.set(messages, build(RECORD_WORDS.subscription))
  return messages
}

/** `term` overrides the open view's, for a text about one known record. */
export function useMessages<T>(messages: Messages<T>, term?: RecordTerm): T {
  const locale = useLocale()
  const open = useRecordTerm()
  const wording =
    (term ?? open) === "subscription"
      ? (subscriptionWording.get(messages) as Messages<T> | undefined)
      : undefined
  return (wording ?? messages)[locale]
}
