import { ChevronRightIcon } from "lucide-react"

import { Badge } from "@/components/ui/badge"
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { updatesMessages } from "../messages"
import type { Release } from "../types"
import { Markdown } from "./markdown"

/** "What's new": newest first; new and installed releases are open, older ones closed. */
export function ReleaseList({ releases }: { releases: Release[] }) {
  const t = useMessages(updatesMessages)
  const { formatDay } = useFormatters()

  return (
    <section aria-labelledby="whats-new" className="flex flex-col gap-2">
      <h2 id="whats-new" className="text-md font-medium">
        {t.whatsNew}
      </h2>
      <div className="flex flex-col divide-y divide-gray-100">
        {releases.map((release) => (
          <Collapsible
            // A new state (after an update) takes its new default.
            key={`${release.version}:${release.state}`}
            defaultOpen={release.state !== "older"}
          >
            <h3>
              <CollapsibleTrigger className="group/release flex w-full cursor-pointer items-center gap-2 rounded-lg py-3 text-left focus-ring">
                <ChevronRightIcon
                  aria-hidden
                  strokeWidth={1.5}
                  className="size-4 shrink-0 text-subtle transition-transform group-data-[state=open]/release:rotate-90"
                />
                <span className="text-sm font-semibold tabular-nums">
                  {release.version}
                </span>
                <span className="text-[13px] font-normal text-secondary">
                  {formatDay(release.date)}
                </span>
                {release.state === "new" ? (
                  <Badge variant="info" size="sm">
                    {t.badgeNew}
                  </Badge>
                ) : null}
                {release.state === "installed" ? (
                  <Badge variant="secondary" size="sm">
                    {t.badgeInstalled}
                  </Badge>
                ) : null}
              </CollapsibleTrigger>
            </h3>
            <CollapsibleContent>
              <div className="max-w-[68ch] pb-4 pl-6">
                <Markdown source={release.notes} />
              </div>
            </CollapsibleContent>
          </Collapsible>
        ))}
      </div>
    </section>
  )
}
