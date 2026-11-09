import { BackLink } from "@/components/shared/back-link"
import { commonMessages, useLocalizedPath, useMessages } from "@/i18n"

/** "← Tools & Settings" above the title of every sub-page of the settings hub. */
export function SettingsBackLink() {
  const t = useMessages(commonMessages)
  const localize = useLocalizedPath()
  return <BackLink to={localize("/settings")}>{t.toolsAndSettings}</BackLink>
}
