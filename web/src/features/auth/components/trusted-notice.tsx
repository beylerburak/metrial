import { ShieldAlertIcon } from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { useMessages } from "@/i18n"

import { authMessages } from "../messages"

/** The one line that explains why writing is off for staff on a trusted subscription. */
export function TrustedNotice() {
  const t = useMessages(authMessages)
  return <Callout icon={ShieldAlertIcon} lead={t.trustedReadOnly} />
}
