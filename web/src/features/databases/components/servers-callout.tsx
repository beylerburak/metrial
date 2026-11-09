import { DatabaseIcon } from "lucide-react"
import { Link } from "react-router"

import { Callout } from "@/components/shared/callout"
import { Button } from "@/components/ui/button"
import { useIsAdmin } from "@/features/auth"
import { useLocalizedPath, useMessages } from "@/i18n"

import { databasesMessages } from "../messages"

export const DATABASE_SERVERS_PATH = "/settings/database-servers"

/**
 * "Database servers are not set up" notice. Admins get a button to the page that fixes it;
 * customers get a plain sentence. `missing` (engine names) is the partly-set-up variant,
 * which customers do not see.
 */
export function DatabaseServersCallout({ missing }: { missing?: string[] }) {
  const t = useMessages(databasesMessages)
  const isAdmin = useIsAdmin()
  const localize = useLocalizedPath()

  if (!isAdmin) {
    return missing ? null : (
      <Callout icon={DatabaseIcon} lead={t.notConfigured.customer} />
    )
  }
  const text = missing ? t.enginesOff : t.notConfigured
  return (
    <Callout
      icon={DatabaseIcon}
      lead={missing ? t.enginesOff.lead : t.notConfigured.lead}
      action={
        <Button variant="outline" size="sm" asChild>
          <Link to={localize(DATABASE_SERVERS_PATH)}>{text.action}</Link>
        </Button>
      }
    >
      {missing
        ? t.enginesOff.description(missing)
        : t.notConfigured.description}
    </Callout>
  )
}
