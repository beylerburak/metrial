import { CircleAlertIcon, PencilIcon, TagIcon } from "lucide-react"
import { useState } from "react"

import { Alert, AlertDescription } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Spinner } from "@/components/ui/spinner"
import { useIsOperator } from "@/features/auth"
import { commonMessages, useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useUpdateTags } from "../hooks/use-update-tags"
import { subscriptionsMessages } from "../messages"
import type { Subscription } from "../types"
import { TagsInput } from "./tags-input"

/** Tag badges of a subscription; admins get a button that opens the editor. */
export function SubscriptionTags({
  subscription,
}: {
  subscription: Subscription
}) {
  const { tags: t } = useMessages(subscriptionsMessages)
  const isOperator = useIsOperator()
  const [editing, setEditing] = useState(false)

  if (!isOperator && subscription.tags.length === 0) {
    return null
  }

  return (
    <>
      {subscription.tags.map((tag) => (
        <Badge key={tag} variant="secondary" size="sm">
          {tag}
        </Badge>
      ))}
      {isOperator ? (
        <Button
          variant="ghost"
          size="2xs"
          aria-label={t.edit}
          onClick={() => setEditing(true)}
        >
          {subscription.tags.length === 0 ? (
            <>
              <TagIcon strokeWidth={1.5} />
              {t.add}
            </>
          ) : (
            <PencilIcon strokeWidth={1.5} />
          )}
        </Button>
      ) : null}
      {isOperator ? (
        <Dialog open={editing} onOpenChange={setEditing}>
          {editing ? (
            <TagsForm
              subscription={subscription}
              onClose={() => setEditing(false)}
            />
          ) : null}
        </Dialog>
      ) : null}
    </>
  )
}

function TagsForm({
  subscription,
  onClose,
}: {
  subscription: Subscription
  onClose: () => void
}) {
  const { tags: t } = useMessages(subscriptionsMessages)
  const common = useMessages(commonMessages)
  const errorMessage = useErrorMessage()
  const mutation = useUpdateTags()
  const [tags, setTags] = useState(subscription.tags)
  const [rejected, setRejected] = useState<string | null>(null)
  const error =
    rejected ?? (mutation.isError ? errorMessage(mutation.error) : null)

  return (
    <DialogContent className="sm:max-w-md">
      <form
        className="flex flex-col gap-5"
        onSubmit={(event) => {
          event.preventDefault()
          mutation.mutate({ id: subscription.id, tags }, { onSuccess: onClose })
        }}
      >
        <DialogHeader>
          <DialogTitle>{t.title}</DialogTitle>
          <DialogDescription>{t.description}</DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-2">
          <TagsInput
            tags={tags}
            onChange={setTags}
            onReject={setRejected}
            disabled={mutation.isPending}
          />
          <p className="text-[13px] leading-[18px] text-secondary">{t.hint}</p>
          {error ? (
            <Alert variant="destructive">
              <CircleAlertIcon />
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          ) : null}
        </div>
        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            disabled={mutation.isPending}
            onClick={onClose}
          >
            {common.cancel}
          </Button>
          <Button type="submit" disabled={mutation.isPending}>
            {mutation.isPending ? <Spinner /> : null}
            {t.submit}
          </Button>
        </DialogFooter>
      </form>
    </DialogContent>
  )
}
