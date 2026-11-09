import { MailWarningIcon } from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { Page } from "@/components/shared/page"
import { QueryBoundary } from "@/components/shared/query-boundary"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { useMessages } from "@/i18n"

import {
  EditableSettingsRow,
  useSettingValue,
} from "../components/setting-rows"
import { SmtpTestButton } from "../components/smtp-test-dialog"
import { useSettings } from "../hooks/use-settings"
import { settingsMessages } from "../messages"
import type { Setting } from "../types"

const SERVER = ["smtp_host", "smtp_port", "smtp_tls"]
const LOGIN = ["smtp_user", "smtp_password"]

/**
 * Outgoing email, SMTP server, sign-in and sender as rows
 * with "Change" dialogs, then the test email row.
 */
export function EmailSettingsPage() {
  const t = useMessages(settingsMessages)
  const query = useSettings()
  const valueOf = useSettingValue()

  return (
    <Page title={t.email.title} description={t.email.description}>
      <QueryBoundary query={query} skeleton="section">
        {({ settings }) => {
          const get = (key: string) => settings.find((s) => s.key === key)
          const pick = (keys: string[]) =>
            keys.map(get).filter((s): s is Setting => s !== undefined)
          const effective = (key: string) => get(key)?.value ?? ""
          const ready = ["smtp_host", "smtp_from"].every(effective)
          const host = effective("smtp_host")
          const user = effective("smtp_user")
          const tls = effective("smtp_tls")
          return (
            <div className="flex flex-col">
              {!ready ? (
                <Callout
                  icon={MailWarningIcon}
                  lead={t.smtpMissing.lead}
                  className="mb-4"
                >
                  {t.smtpMissing.text}
                </Callout>
              ) : null}
              <SettingsRows>
                <EditableSettingsRow
                  title={t.rows.server}
                  value={
                    host
                      ? t.rows.serverValue(
                          host,
                          effective("smtp_port") || "587",
                          t.options[tls] ?? tls
                        )
                      : t.rows.notSet
                  }
                  settings={pick(SERVER)}
                />
                <EditableSettingsRow
                  title={t.rows.login}
                  value={
                    user
                      ? t.rows.loginValue(user, valueOf(get("smtp_password")))
                      : t.rows.noLogin
                  }
                  settings={pick(LOGIN)}
                />
                <EditableSettingsRow
                  title={t.fields.smtp_from.label}
                  value={valueOf(get("smtp_from"))}
                  settings={pick(["smtp_from"])}
                  dialogDescription={t.fields.smtp_from.description}
                />
                <SettingsRow
                  title={t.rows.test}
                  description={t.rows.testText}
                  action={<SmtpTestButton disabled={!ready} />}
                />
              </SettingsRows>
            </div>
          )
        }}
      </QueryBoundary>
    </Page>
  )
}
