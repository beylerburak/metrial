import { PlusIcon } from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"

import { backupsMessages } from "../messages"
import { CreateBackupPeek } from "./create-backup-peek"

/** The one primary action: opens the create peek (destination, type, contents). */
export function CreateBackupAction({
  subscriptionId,
}: {
  subscriptionId?: number
}) {
  const t = useMessages(backupsMessages)
  const [open, setOpen] = useState(false)

  return (
    <>
      <Button onClick={() => setOpen(true)}>
        <PlusIcon />
        {t.create}
      </Button>
      <CreateBackupPeek
        open={open}
        onOpenChange={setOpen}
        subscriptionId={subscriptionId}
        onCreated={() => toast.success(t.createdToast)}
      />
    </>
  )
}
