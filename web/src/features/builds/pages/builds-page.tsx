import { Page } from "@/components/shared/page"
import { SettingsRows } from "@/components/shared/settings-rows"
import {
  EditableSettingsRow,
  useSettingValue,
  useSettings,
} from "@/features/settings"
import { useMessages } from "@/i18n"

import { BuildQueueCard } from "../components/build-queue-card"
import { useBuilds } from "../hooks/use-builds"
import { buildsMessages } from "../messages"
import type { BuildLimits } from "../types"

const AUTOMATIC: Record<string, keyof BuildLimits> = {
  build_concurrency: "global",
  build_concurrency_subscription: "per_subscription",
  build_memory_reserve_mb: "reserve_mb",
  build_memory_default_mb: "default_memory_mb",
}

/** Tools & Settings › Builds: concurrency and memory settings, and the live build queue. */
export function BuildsSettingsPage() {
  const { page: t } = useMessages(buildsMessages)
  const settings = useSettings()
  const builds = useBuilds()
  const valueOf = useSettingValue()
  const limits = builds.data?.limits

  return (
    <Page title={t.title} description={t.description}>
      <SettingsRows>
        {Object.keys(AUTOMATIC).map((key) => {
          const setting = settings.data?.settings.find((s) => s.key === key)
          if (!setting) return null
          const unset = !setting.value
          const auto = limits?.[AUTOMATIC[key]]
          return (
            <EditableSettingsRow
              key={key}
              title={t.fields[key].label}
              value={
                unset && auto !== undefined
                  ? t.automatic(String(auto))
                  : valueOf(setting)
              }
              settings={[setting]}
              dialogDescription={t.fields[key].description}
            />
          )
        })}
      </SettingsRows>
      <BuildQueueCard />
    </Page>
  )
}
