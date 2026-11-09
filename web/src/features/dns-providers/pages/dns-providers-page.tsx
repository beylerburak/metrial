import { PlusIcon } from "lucide-react"
import { useState } from "react"

import { Page } from "@/components/shared/page"
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"

import { DnsProviderDialog } from "../components/dns-provider-dialog"
import { DnsProvidersTable } from "../components/dns-providers-table"
import { useDnsProviders } from "../hooks/use-dns-providers"
import { dnsProvidersMessages } from "../messages"

export function DnsProvidersPage() {
  const t = useMessages(dnsProvidersMessages)
  const query = useDnsProviders()
  const [creating, setCreating] = useState(false)

  return (
    <Page
      title={t.title}
      description={t.intro}
      actions={
        <Button onClick={() => setCreating(true)}>
          <PlusIcon />
          {t.add}
        </Button>
      }
    >
      <DnsProvidersTable query={query} onCreate={() => setCreating(true)} />
      <DnsProviderDialog
        open={creating}
        provider={null}
        onClose={() => setCreating(false)}
      />
    </Page>
  )
}
