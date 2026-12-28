import { CircleAlertIcon } from "lucide-react"
import { useState } from "react"

import { SectionCard } from "@/components/shared/section-card"
import { SettingsRow } from "@/components/shared/settings-rows"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Spinner } from "@/components/ui/spinner"
import { useIsAdmin } from "@/features/auth"
import { commonMessages, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useAdminOnlyLeftovers } from "../hooks/use-admin-only-leftovers"
import { useUpdateAdminOnly } from "../hooks/use-update-admin-only"
import { subscriptionsMessages } from "../messages"
import type { Subscription } from "../types"

/** Overview setting for admins: whether the project exists for staff. */
export function SubscriptionAdminOnly({
  subscription: s,
}: {
  subscription: Subscription
}) {
  const { adminOnly: t } = useMessages(subscriptionsMessages)
  const isAdmin = useIsAdmin()
  const [editing, setEditing] = useState(false)

  // A customer's project cannot be hidden.
  if (!isAdmin || s.customer_id !== null) return null

  return (
    <SectionCard
      title={t.section}
      description={t.sectionDescription}
      as="div"
      variant="flat"
    >
      <SettingsRow
        title={t.title}
        description={s.admin_only ? t.on : t.off}
        action={
          <Button variant="outline" onClick={() => setEditing(true)}>
            {s.admin_only ? t.show : t.hide}
          </Button>
        }
      />
      <Dialog open={editing} onOpenChange={setEditing}>
        {editing ? (
          <AdminOnlyForm subscription={s} onClose={() => setEditing(false)} />
        ) : null}
      </Dialog>
    </SectionCard>
  )
}

function AdminOnlyForm({
  subscription: s,
  onClose,
}: {
  subscription: Subscription
  onClose: () => void
}) {
  const { adminOnly: t, containerTier } = useMessages(subscriptionsMessages)
  const common = useMessages(commonMessages)
  const errorMessage = useErrorMessage()
  const mutation = useUpdateAdminOnly()
  // Fixed while the dialog is open: the record changes under it on success.
  const [enabled] = useState(!s.admin_only)
  // Hiding is confirmed against what stays in place.
  const leftovers = useAdminOnlyLeftovers(s.id, enabled)
  const failure = mutation.error ?? (enabled ? leftovers.error : null)
  const error = failure ? errorMessage(failure) : null

  return (
    <DialogContent className="sm:max-w-lg">
      <form
        className="flex flex-col gap-5"
        onSubmit={(event) => {
          event.preventDefault()
          mutation.mutate(
            { id: s.id, enabled, confirm: enabled },
            { onSuccess: onClose }
          )
        }}
      >
        <DialogHeader>
          <DialogTitle>{enabled ? t.hide : t.show}</DialogTitle>
          <DialogDescription>
            {enabled ? t.hideDescription : t.showDescription}
          </DialogDescription>
        </DialogHeader>
        {enabled && leftovers.data ? (
          <Field>
            <FieldLabel>{containerTier.leftoversTitle}</FieldLabel>
            <FieldDescription>
              {leftovers.data.remaining.length
                ? t.leftoversHint
                : containerTier.leftoversNone}
            </FieldDescription>
            {leftovers.data.remaining.length ? (
              <ul className="max-h-48 space-y-2 overflow-y-auto text-sm">
                {leftovers.data.remaining.map((left) => (
                  <li key={left.kind}>
                    <span className="font-medium">
                      {containerTier.leftoverKinds[left.kind]}
                    </span>
                    <ul className="break-all text-secondary">
                      {left.items.map((item, index) => (
                        <li key={index}>{item}</li>
                      ))}
                    </ul>
                  </li>
                ))}
              </ul>
            ) : null}
          </Field>
        ) : null}
        {error ? (
          <Alert variant="destructive">
            <CircleAlertIcon />
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            disabled={mutation.isPending}
            onClick={onClose}
          >
            {common.cancel}
          </Button>
          <Button
            type="submit"
            disabled={mutation.isPending || (enabled && !leftovers.isSuccess)}
          >
            {mutation.isPending ? <Spinner /> : null}
            {enabled ? t.hide : t.show}
          </Button>
        </DialogFooter>
      </form>
    </DialogContent>
  )
}
