import { useMessages } from "@/i18n"

import { setupMessages } from "../messages"
import type { NameCheck } from "../types"

/** One line on what a name resolves to and what to do about it. */
export function DnsDetail({ check }: { check: NameCheck }) {
  const t = useMessages(setupMessages).dns
  const ips = check.resolves_to.join(", ")
  switch (check.state) {
    case "points_here":
      return <>{t.points_here(ips)}</>
    case "elsewhere":
      return <>{t.elsewhere(ips)}</>
    case "missing":
      return <>{t.missing}</>
    case "unknown":
      return <>{t.unknown(ips)}</>
  }
}
