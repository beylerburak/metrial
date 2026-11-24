import {
  CalendarClockIcon,
  DatabaseIcon,
  GlobeIcon,
  LayoutGridIcon,
  ShieldCheckIcon,
  UserRoundIcon,
} from "lucide-react"

import {
  DashboardStat,
  DashboardStatRow,
  DashboardTile,
} from "@/components/shared/dashboard-tile"
import { Badge } from "@/components/ui/badge"
import { useIsAdmin } from "@/features/auth"
import { INTL_LOCALES, useLocale, useLocalizedPath, useMessages } from "@/i18n"

import { dashboardMessages } from "../messages"
import type { Overview } from "../types"

/** The key figures, a stat row in a solid tile; `overview` undefined while loading. */
export function KpiTiles({ overview: o }: { overview: Overview | undefined }) {
  const t = useMessages(dashboardMessages).kpi
  const localize = useLocalizedPath()
  const isAdmin = useIsAdmin()
  const locale = INTL_LOCALES[useLocale()]
  const s = o?.subscriptions
  const c = o?.certificates
  const n = (value: number | undefined) => value?.toLocaleString(locale)

  return (
    <section aria-label={t.label}>
      <DashboardTile>
        <DashboardStatRow>
          <DashboardStat
            label={t.active}
            value={n(s?.active)}
            hint={s ? t.activeHint(s.suspended, s.expired) : undefined}
            icon={LayoutGridIcon}
            to={localize("/subscriptions")}
          />
          <DashboardStat
            label={t.expiring}
            value={n(s?.expiring)}
            hint={s ? t.expiringHint : undefined}
            icon={CalendarClockIcon}
            to={localize("/subscriptions")}
            status={
              s && s.expiring > 0 ? (
                <Badge variant="warning" size="xs">
                  {t.needsAction}
                </Badge>
              ) : undefined
            }
          />
          <DashboardStat
            label={t.customers}
            value={n(o?.customers)}
            hint={o ? t.customersHint(o.plans) : undefined}
            icon={UserRoundIcon}
            to={localize("/customers")}
          />
          <DashboardStat
            label={t.domains}
            value={n(o?.domains)}
            hint={s ? t.domainsHint(s.total) : undefined}
            icon={GlobeIcon}
            to={localize("/subscriptions")}
          />
          <DashboardStat
            label={t.certificates}
            value={n(c?.expiring)}
            hint={c ? t.certificatesHint(c.total) : undefined}
            icon={ShieldCheckIcon}
            to={localize("/subscriptions")}
            status={
              c && c.failing > 0 ? (
                <Badge variant="destructive" size="xs">
                  {t.failing(c.failing)}
                </Badge>
              ) : c && c.expiring > 0 ? (
                <Badge variant="warning" size="xs">
                  {t.needsAction}
                </Badge>
              ) : undefined
            }
          />
          <DashboardStat
            label={t.databases}
            value={n(o?.databases)}
            hint={o ? t.databasesHint : undefined}
            icon={DatabaseIcon}
            // The database servers page is for full admins only.
            to={isAdmin ? localize("/settings/database-servers") : undefined}
          />
        </DashboardStatRow>
      </DashboardTile>
    </section>
  )
}
