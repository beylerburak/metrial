import { useState, type ReactNode } from "react"

import { SettingsRow } from "@/components/shared/settings-rows"
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"

import { settingsMessages } from "../messages"
import type { Setting } from "../types"
import { SettingsEditDialog } from "./settings-edit-dialog"

/** The saved value of a setting as a settings row shows it. */
export function useSettingValue() {
  const t = useMessages(settingsMessages)
  return (setting: Setting | undefined): string => {
    if (!setting) return t.rows.notSet
    if (setting.secret) return setting.is_set ? t.secretSet : t.secretNotSet
    const value = setting.value ?? ""
    const shown =
      setting.kind === "select" ? (t.options[value] ?? value) : value
    if (!value) return t.rows.notSet
    if (setting.source === "env") return t.rows.fromEnvValue(shown)
    if (setting.source === "default") return t.rows.defaultValue(shown)
    return shown
  }
}

/**
 * One settings row over panel settings: title, the saved value (muted) and a
 * "Change" button that opens the edit dialog for `settings`.
 */
export function EditableSettingsRow({
  title,
  value,
  settings,
  dialogTitle,
  dialogDescription,
  prefill,
}: {
  title: string
  value: ReactNode
  settings: Setting[]
  dialogTitle?: string
  dialogDescription?: string
  prefill?: Record<string, string>
}) {
  const t = useMessages(settingsMessages)
  const [open, setOpen] = useState(false)
  return (
    <SettingsRow
      title={title}
      description={value}
      action={
        <>
          <Button variant="outline" onClick={() => setOpen(true)}>
            {t.change}
          </Button>
          <SettingsEditDialog
            open={open}
            onClose={() => setOpen(false)}
            title={dialogTitle ?? title}
            description={dialogDescription}
            settings={settings}
            prefill={prefill}
          />
        </>
      }
    />
  )
}
