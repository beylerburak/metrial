import { ConfirmDeleteDialog } from "@/components/shared/confirm-delete-dialog"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { useDisconnectSiteGit } from "../hooks/use-site-git-mutations"
import { gitDeployMessages } from "../messages"

type DisconnectRepositoryDialogProps = {
  domainId: number
  domain: string
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Typing the domain name confirms: the working copy and the kept releases are deleted. */
export function DisconnectRepositoryDialog({
  domainId,
  domain,
  open,
  onOpenChange,
}: DisconnectRepositoryDialogProps) {
  const { disconnectDialog: d } = useMessages(gitDeployMessages)
  const mutation = useDisconnectSiteGit(domainId, domain)
  const errorMessage = useErrorMessage()

  return (
    <ConfirmDeleteDialog
      open={open}
      onOpenChange={(next) => {
        onOpenChange(next)
        if (!next) {
          mutation.reset()
        }
      }}
      title={d.title}
      description={d.description}
      consequences={d.consequences}
      confirmValue={domain}
      confirmLabel={d.confirm(domain)}
      submitLabel={d.submit}
      isPending={mutation.isPending}
      error={mutation.isError ? errorMessage(mutation.error) : null}
      onConfirm={() =>
        mutation.mutate(undefined, { onSuccess: () => onOpenChange(false) })
      }
    />
  )
}
