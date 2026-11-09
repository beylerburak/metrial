import { CircleAlertIcon } from "lucide-react"

import { SectionHeader } from "@/components/shared/section-card"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { TierNeedBadge } from "@/features/container-tiers"
import { useMessages } from "@/i18n"

import { stacksMessages } from "../messages"
import type { StackCheck } from "../types"
import { ServicesTable } from "./services-table"

export function WarningList({ warnings }: { warnings: string[] }) {
  const t = useMessages(stacksMessages)
  if (warnings.length === 0) return null
  return (
    <Alert variant="warning">
      <CircleAlertIcon />
      <AlertDescription>
        <p className="font-medium">{t.warnings}</p>
        <ul className="mt-1 list-disc pl-4 font-normal">
          {warnings.map((w) => (
            <li key={w}>{w}</li>
          ))}
        </ul>
      </AlertDescription>
    </Alert>
  )
}

/** What a compose file would run: services and the warnings of the check. */
export function CheckResult({ result }: { result: StackCheck }) {
  const t = useMessages(stacksMessages)
  return (
    <section className="flex flex-col gap-3">
      <SectionHeader
        as="h3"
        title={t.check.title}
        description={t.check.description(result.services.length)}
        actions={
          <TierNeedBadge need={result.tier} ceiling={result.container_tier} />
        }
      />
      <ServicesTable id="chk" services={result.services} />
      <WarningList warnings={result.warnings} />
    </section>
  )
}
