import { useCallback } from "react"

import { INTL_LOCALES, useLocale, useMessages } from "@/i18n"

import { spamMessages } from "../../spam-messages"
import type {
  SpamEffective,
  SpamOverride,
  SpamServerSettings,
} from "../../spam-types"

/** Scores and counters in the page's locale (6, 7,5, 1.234). */
export function useSpamNumber() {
  const locale = useLocale()
  return useCallback(
    (n: number) => n.toLocaleString(INTL_LOCALES[locale]),
    [locale]
  )
}

/** "Junk from 6 · reject from 15", "Mark from 6 · never rejected" or "Off". */
export function useSpamSummary() {
  const t = useMessages(spamMessages)
  const num = useSpamNumber()
  return useCallback(
    (
      e: Pick<
        SpamEffective,
        "enabled" | "action" | "junk_score" | "reject_score"
      >
    ) =>
      !e.enabled
        ? t.off
        : `${e.action === "junk" ? t.junkFrom(num(e.junk_score)) : t.markFrom(num(e.junk_score))} · ${
            e.reject_score === null
              ? t.noReject
              : t.rejectFrom(num(e.reject_score))
          }`,
    [t, num]
  )
}

/** Whether any scalar setting is set here (lists add up and are shown on their own). */
export function hasOwnSettings(o: SpamOverride): boolean {
  return (
    o.enabled !== null ||
    o.action !== null ||
    o.junk_score !== null ||
    o.reject !== null ||
    o.reject_score !== null
  )
}

/** What a mailbox inherits field by field: its domain's own settings over the server's. */
export function mailboxParent(
  server: SpamServerSettings,
  domain: SpamOverride | undefined
): SpamServerSettings {
  if (!domain) return server
  return {
    ...server,
    enabled: server.enabled && (domain.enabled ?? server.enabled),
    action: domain.action ?? server.action,
    junk_score: domain.junk_score ?? server.junk_score,
    reject: domain.reject ?? server.reject,
    reject_score: domain.reject_score ?? server.reject_score,
  }
}
