import { Page } from "@/components/shared/page"
import { useMessages } from "@/i18n"

import { CloudflareSection } from "../components/cloudflare-section"
import { cloudflareMessages } from "../messages"

export function CloudflarePage() {
  const t = useMessages(cloudflareMessages)
  return (
    <Page title={t.title} description={t.intro}>
      <CloudflareSection />
    </Page>
  )
}
