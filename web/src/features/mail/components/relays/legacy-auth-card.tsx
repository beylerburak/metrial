import { toast } from "sonner"

import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionCard } from "@/components/shared/section-card"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { Switch } from "@/components/ui/switch"
import { useSettings, useUpdateSettings } from "@/features/settings"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { relayMessages } from "../../relay-messages"

const KEY = "mail_legacy_auth"

/** Panel setting `mail_legacy_auth`: CRAM-MD5/DIGEST-MD5 for old clients; saves at once. */
export function LegacyAuthCard() {
  const t = useMessages(relayMessages).logins
  const errorMessage = useErrorMessage()
  const query = useSettings()
  const update = useUpdateSettings()
  return (
    <SectionCard
      as="div"
      variant="bare"
      title={t.title}
      description={t.description}
    >
      <QueryBoundary query={query} skeleton="section">
        {(view) => {
          const setting = view.settings.find((s) => s.key === KEY)
          const pending = update.isPending ? update.variables?.[KEY] : null
          const value = pending ?? setting?.value ?? "off"
          return (
            <SettingsRows>
              <SettingsRow
                title={t.legacyTitle}
                description={t.legacyHint}
                action={
                  <Switch
                    aria-label={t.legacyTitle}
                    checked={value === "on"}
                    disabled={!setting || update.isPending}
                    onCheckedChange={(checked) =>
                      update.mutate(
                        { [KEY]: checked ? "on" : "off" },
                        {
                          onSuccess: () =>
                            toast.success(checked ? t.on : t.off),
                          onError: (e) => toast.error(errorMessage(e)),
                        }
                      )
                    }
                  />
                }
              />
            </SettingsRows>
          )
        }}
      </QueryBoundary>
    </SectionCard>
  )
}
