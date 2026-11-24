import { useState } from "react"

import { SettingsRow } from "@/components/shared/settings-rows"
import { Button } from "@/components/ui/button"
import { useIsOperator } from "@/features/auth"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { useSiteBuild } from "../hooks/use-builds"
import { buildsMessages } from "../messages"
import { BuildMemoryDialog } from "./build-memory-dialog"

/** "Build memory" row of a site's git section; admins can change it. */
export function BuildMemoryRow({ domainId }: { domainId: number }) {
  const { memory: t } = useMessages(buildsMessages)
  const { formatMegabytes } = useFormatters()
  const isOperator = useIsOperator()
  const query = useSiteBuild(domainId)
  const [open, setOpen] = useState(false)
  const build = query.data

  if (!build) return null

  return (
    <SettingsRow
      title={t.label}
      description={
        <span className="tabular-nums">
          {formatMegabytes(build.effective_mb)} (
          {build.memory_mb === null ? t.defaultSetting : t.ownSetting}
          {" · "}
          {build.learned_peak_mb !== null
            ? t.peak(formatMegabytes(build.learned_peak_mb))
            : t.noPeak}
          )
        </span>
      }
      action={
        isOperator ? (
          <>
            <Button variant="outline" onClick={() => setOpen(true)}>
              {t.change}
            </Button>
            <BuildMemoryDialog
              build={build}
              open={open}
              onOpenChange={setOpen}
            />
          </>
        ) : null
      }
    />
  )
}
