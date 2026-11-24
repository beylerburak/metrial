import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { CopyButton } from "@/components/shared/copy-button"
import { useMessages } from "@/i18n"
import { useFormatters } from "@/lib/use-formatters"

import { customersMessages } from "../messages"
import type { LoginInvite } from "../types"

/** Shows a one-time invite or reset link to copy (and whether it was emailed). Closed while null. */
export function LoginLinkDialog({
  invite,
  reset = false,
  email,
  onClose,
}: {
  invite: LoginInvite | null
  reset?: boolean
  email?: string
  onClose: () => void
}) {
  const t = useMessages(customersMessages).logins.link
  const { formatDateTime } = useFormatters()
  const url = invite ? `${window.location.origin}${invite.path}` : ""

  return (
    <Dialog open={invite !== null} onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{reset ? t.resetTitle : t.title}</DialogTitle>
          <DialogDescription>{t.description}</DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-2">
          <div className="flex items-center justify-between gap-2 rounded-[10px] bg-gray-alpha-100 px-3 py-2">
            <code className="min-w-0 font-sans text-sm break-all">{url}</code>
            <CopyButton value={url} label={t.copy} copiedLabel={t.copied} />
          </div>
          {invite?.emailed && email ? (
            <p className="text-sm">{t.emailed(email)}</p>
          ) : null}
          {invite?.emailed === false && !invite.email_error ? (
            <p className="text-sm text-secondary">{t.notEmailed}</p>
          ) : null}
          {invite?.email_error ? (
            <p className="text-sm text-error">
              {t.emailFailed(invite.email_error)}
            </p>
          ) : null}
          {invite ? (
            <p className="text-xs text-secondary">
              {t.expires(formatDateTime(invite.expires_at))}
            </p>
          ) : null}
        </div>
        <DialogFooter>
          <Button type="button" onClick={onClose}>
            {t.done}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
