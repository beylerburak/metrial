import { Page } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { SettingsRows } from "@/components/shared/settings-rows"
import { TailscaleStatus } from "@/features/domains"
import { useMessages } from "@/i18n"

import {
  EditableSettingsRow,
  useSettingValue,
} from "../components/setting-rows"
import { useSettings } from "../hooks/use-settings"
import { PublicAddressRows } from "../components/network-rows"
import { settingsMessages } from "../messages"

const KEYS = ["public_url", "acme_email"]

/**
 * General, one row per setting with its saved value and a
 * "Change" button.
 */
export function GeneralSettingsPage() {
  const t = useMessages(settingsMessages)
  const query = useSettings()
  const valueOf = useSettingValue()

  return (
    <Page title={t.general.title} description={t.general.description}>
      <QueryBoundary query={query} skeleton="section">
        {({ settings }) => (
          <>
            <SettingsRows>
              {KEYS.map((key) => {
                const setting = settings.find((s) => s.key === key)
                if (!setting) return null
                return (
                  <EditableSettingsRow
                    key={key}
                    title={t.fields[key].label}
                    value={valueOf(setting)}
                    settings={[setting]}
                    dialogDescription={t.fields[key].description}
                  />
                )
              })}
            </SettingsRows>
            <PublicAddressRows settings={settings} />
            <TailscaleStatus />
          </>
        )}
      </QueryBoundary>
    </Page>
  )
}
