import {
  ArrowLeftRightIcon,
  CalendarPlusIcon,
  CirclePauseIcon,
  CirclePlayIcon,
  MoreHorizontalIcon,
  PencilIcon,
  Trash2Icon,
} from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Spinner } from "@/components/ui/spinner"
import { useIsAdmin } from "@/features/auth"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useSubscriptionStatus } from "../hooks/use-change-subscription-status"
import { displayStatus } from "../lib/status"
import { subscriptionsMessages } from "../messages"
import type { SubscriptionDetail } from "../types"
import { DeleteSubscriptionDialog } from "./delete-subscription-dialog"

/**
 * Detail page header: edit, suspend/resume (an expired subscription offers "Extend term"
 * instead, which opens the edit peek) and the "more" menu (change owner, which also opens the
 * edit peek, and delete). In the own view a project has no owner, plan or term to edit; the menu
 * can still give it to a customer.
 */
export function SubscriptionActions({
  subscription,
  onEdit,
}: {
  subscription: SubscriptionDetail
  /** Opens the edit peek (owned by the page, which also opens it from the overview rows). */
  onEdit: () => void
}) {
  const { detail } = useMessages(subscriptionsMessages)
  const [deleteOpen, setDeleteOpen] = useState(false)
  const isAdmin = useIsAdmin()
  // An own project has no owner, plan or term to edit.
  const plain = subscription.customer_id === null
  const status = useSubscriptionStatus()
  const errorMessage = useErrorMessage()

  const shown = displayStatus(subscription)
  const action = shown === "active" ? "suspend" : "resume"
  const Icon = shown === "active" ? CirclePauseIcon : CirclePlayIcon

  return (
    <>
      {plain ? null : (
        <Button variant="outline" onClick={() => onEdit()}>
          <PencilIcon />
          {detail.edit}
        </Button>
      )}
      {shown === "expired" ? (
        <Button onClick={() => onEdit()}>
          <CalendarPlusIcon />
          {detail.renew}
        </Button>
      ) : (
        <Button
          variant="outline"
          disabled={status.isPending}
          onClick={() =>
            status.mutate(
              { id: subscription.id, action },
              { onError: (error) => toast.error(errorMessage(error)) }
            )
          }
        >
          {status.isPending ? <Spinner /> : <Icon />}
          {action === "resume" ? detail.resume : detail.suspend}
        </Button>
      )}
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={detail.moreActions}
          >
            <MoreHorizontalIcon className="size-[18px]" strokeWidth={1.5} />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          {plain ? (
            <DropdownMenuItem onSelect={() => onEdit()}>
              <PencilIcon />
              {detail.edit}
            </DropdownMenuItem>
          ) : null}
          <DropdownMenuItem onSelect={() => onEdit()}>
            <ArrowLeftRightIcon />
            {plain ? detail.giveToCustomer : detail.changeOwner}
          </DropdownMenuItem>
          {/* Deleting is for full admins only. */}
          {isAdmin ? (
            <>
              <DropdownMenuSeparator />
              <DropdownMenuItem
                variant="destructive"
                onSelect={() => setDeleteOpen(true)}
              >
                <Trash2Icon />
                {detail.delete}
              </DropdownMenuItem>
            </>
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
      {isAdmin ? (
        <DeleteSubscriptionDialog
          subscription={subscription}
          open={deleteOpen}
          onOpenChange={setDeleteOpen}
        />
      ) : null}
    </>
  )
}
