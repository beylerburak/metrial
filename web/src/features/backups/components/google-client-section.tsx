import { useEffect } from "react"
import { useQueryClient } from "@tanstack/react-query"

import { SectionCard } from "@/components/shared/section-card"
import { SettingsRow } from "@/components/shared/settings-rows"
import { CopyButton } from "@/components/shared/copy-button"
import { Badge } from "@/components/ui/badge"
import {
  EditableSettingsRow,
  useSettings,
  useSettingValue,
} from "@/features/settings"
import { useMessages } from "@/i18n"

import {
  destinationsQueryKey,
  useGoogleStatus,
} from "../hooks/use-destinations"
import { backupsMessages } from "../messages"

const KEYS = [
  "google_client_id",
  "google_client_secret",
  "google_picker_api_key",
  "google_app_id",
] as const

/**
 * Admin: the Google OAuth client used by Google Drive destinations, the Google Picker key and
 * app ID used to choose a Drive folder (panel settings in the `backups` group) and the redirect
 * URI to register with the client.
 */
export function GoogleClientSection() {
  const t = useMessages(backupsMessages)
  const p = t.google
  const settings = useSettings()
  const google = useGoogleStatus()
  const valueOf = useSettingValue()
  const client = useQueryClient()
  // "Configured" and the folder picker follow these settings as soon as one is saved.
  const savedAt = settings.dataUpdatedAt
  useEffect(() => {
    void client.invalidateQueries({
      queryKey: [...destinationsQueryKey, "google"],
    })
  }, [client, savedAt])
  const titles = [p.clientId, p.clientSecret, p.pickerApiKey, p.appId]
  const rows = KEYS.map((key) =>
    settings.data?.settings.find((s) => s.key === key)
  )

  return (
    <SectionCard
      as="div"
      variant="flat"
      title={p.title}
      description={p.description}
    >
      {google.data ? (
        <SettingsRow
          title={p.redirectUri}
          description={p.redirectHint}
          action={
            <Badge
              size="sm"
              variant={google.data.configured ? "success" : "default"}
            >
              {google.data.configured ? p.configured : p.notConfigured}
            </Badge>
          }
        >
          <div className="mt-2 flex items-center gap-1">
            <code className="min-w-0 truncate rounded-lg bg-gray-alpha-100 px-2 py-1 font-mono text-[13px] text-gray-alpha-700">
              {google.data.redirect_uri}
            </code>
            <CopyButton
              value={google.data.redirect_uri}
              label={t.recoveryKey.copy}
              copiedLabel={t.recoveryKey.copied}
              size="icon-xs"
            />
          </div>
        </SettingsRow>
      ) : null}
      {rows.map((setting, i) =>
        setting ? (
          <EditableSettingsRow
            key={KEYS[i]}
            title={titles[i]}
            value={valueOf(setting)}
            settings={[setting]}
          />
        ) : null
      )}
    </SectionCard>
  )
}
