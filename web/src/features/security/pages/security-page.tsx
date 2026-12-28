import { useQuery } from "@tanstack/react-query"
import { Link } from "react-router"
import { LockKeyholeIcon, SmartphoneIcon } from "lucide-react"
import { useState } from "react"
import { TotpDialog } from "@/features/auth"
import { Button } from "@/components/ui/button"
import { Page } from "@/components/shared/page"
import { Callout } from "@/components/shared/callout"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { Badge } from "@/components/ui/badge"
import { useRecordListPath } from "@/features/panel-view"
import { useMessages, useLocalizedPath } from "@/i18n"
import { getOverview } from "../api"
import { securityMessages } from "../messages"

/** The server returns its own fix links; this one moved with this layout. */
const FIREWALL_PATH = "/settings/firewall"

/** Security check: the score, what to fix and the admin's two-factor sign-in. */
export function SecurityPage() {
  const t = useMessages(securityMessages),
    path = useLocalizedPath()
  const listPath = useRecordListPath()
  const [totp, setTotp] = useState(false)
  const overview = useQuery({
    queryKey: ["security", "overview"],
    queryFn: getOverview,
    refetchInterval: 5000,
  })
  const passed = (key: string) =>
    overview.data?.checks.find((c) => c.key === key)?.passed === true
  const twoFactorOk = passed("admin_2fa"),
    tlsOk = passed("panel_tls")
  return (
    <Page title={t.title} description={t.pageDescription}>
      <TotpDialog open={totp} onOpenChange={setTotp} />
      {overview.isError && (
        <p role="alert" className="text-error">
          {t.error}
        </p>
      )}
      {overview.data && !twoFactorOk && (
        <div id="admin_2fa">
          <Callout
            icon={SmartphoneIcon}
            lead={t.twoFactorLead}
            action={
              <Button variant="outline" size="sm" onClick={() => setTotp(true)}>
                {t.setup2fa}
              </Button>
            }
          >
            {t.twoFactorText}
          </Callout>
        </div>
      )}
      {overview.data && !tlsOk && (
        <div id="panel_tls">
          <Callout icon={LockKeyholeIcon} lead={t.tlsLead}>
            {t.tlsHelp}
          </Callout>
        </div>
      )}
      {!overview.data ? (
        <p className="text-sm text-secondary">{t.loading}</p>
      ) : (
        <SettingsRows>
          <SettingsRow
            title={t.score}
            description={t.scoreDescription}
            action={
              <Badge
                size="md"
                variant={
                  overview.data.score >= 80
                    ? "success"
                    : overview.data.score >= 50
                      ? "warning"
                      : "destructive"
                }
              >
                {overview.data.score}/100
              </Badge>
            }
          />
          {overview.data.checks.map((c) => (
            <SettingsRow
              key={c.key}
              title={t.checks[c.key as keyof typeof t.checks]}
              action={
                <>
                  <Badge size="sm" variant={c.passed ? "success" : "warning"}>
                    {c.passed ? t.passed : `${t.attention} (${c.count})`}
                  </Badge>
                  {!c.passed && (
                    <Button asChild variant="outline">
                      <Link
                        to={path(
                          c.key === "firewall"
                            ? FIREWALL_PATH
                            : c.key === "https"
                              ? listPath
                              : c.fix
                        )}
                      >
                        {t.fix}
                      </Link>
                    </Button>
                  )}
                </>
              }
            />
          ))}
        </SettingsRows>
      )}
    </Page>
  )
}
