import { Page } from "@/components/shared/page"
import { useMessages } from "@/i18n"

import { DestinationsSection } from "../components/destinations-section"
import { DrillOverviewSection } from "../components/drill-overview-section"
import { GoogleClientSection } from "../components/google-client-section"
import { PlansSection } from "../components/plans-section"
import { backupsMessages } from "../messages"

/**
 * Tools & Settings › Backups (docs/ui.md): server backup plans, destinations and the Google
 * Drive OAuth client. Backups of one site are managed in that subscription's Backups tab.
 */
export function BackupStoragePage() {
  const t = useMessages(backupsMessages)
  const p = t.storagePage

  return (
    <Page title={p.title} description={p.description}>
      <PlansSection />
      <DrillOverviewSection />
      <DestinationsSection />
      <GoogleClientSection />
    </Page>
  )
}
