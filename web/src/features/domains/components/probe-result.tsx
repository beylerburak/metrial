import { CircleAlertIcon, CircleCheckIcon } from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { useMessages } from "@/i18n"

import { domainsMessages } from "../messages"
import type { ProbeResult } from "../types"

/** Outcome of the Let's Encrypt reachability test, with the Cloudflare setting to change. */
export function ProbeResultCallout({ result }: { result: ProbeResult }) {
  const s = useMessages(domainsMessages).ssl
  if (result.reachable) {
    return (
      <Callout icon={CircleCheckIcon} lead={s.probeOk}>
        {s.probeOkNote(result.checks.map((c) => c.name).join(", "))}
      </Callout>
    )
  }
  const failing = result.checks.find((c) => !c.ok)
  const status = failing
    ? failing.status !== null
      ? `HTTP ${failing.status}`
      : (failing.error ?? "")
    : ""
  return (
    <Callout icon={CircleAlertIcon} variant="warning" lead={s.probeFailed}>
      {result.hint ? s.probeHints[result.hint] : result.message}
      {failing ? ` (${s.probeAt(failing.name, status)})` : null}
    </Callout>
  )
}
