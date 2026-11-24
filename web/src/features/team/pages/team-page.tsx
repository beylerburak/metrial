import { PlusIcon } from "lucide-react"
import { useState } from "react"

import { Page } from "@/components/shared/page"
import { Button } from "@/components/ui/button"
import { LoginLinkDialog, type LoginInvite } from "@/features/customers"
import { useMessages } from "@/i18n"

import { InviteMemberDialog } from "../components/invite-member-dialog"
import { TeamTable } from "../components/team-table"
import { useTeam } from "../hooks/use-team"
import { teamMessages } from "../messages"

/** Tools & Settings › Team (full admins): the panel's admins and staff. */
export function TeamPage() {
  const t = useMessages(teamMessages)
  const query = useTeam()
  const [inviting, setInviting] = useState(false)
  const [link, setLink] = useState<{
    invite: LoginInvite
    email: string
  } | null>(null)

  return (
    <Page
      title={t.title}
      description={t.description}
      actions={
        <Button onClick={() => setInviting(true)}>
          <PlusIcon />
          {t.invite}
        </Button>
      }
    >
      <TeamTable query={query} onInvite={() => setInviting(true)} />
      <InviteMemberDialog
        open={inviting}
        onOpenChange={setInviting}
        onInvite={(invite, email) => setLink({ invite, email })}
      />
      <LoginLinkDialog
        invite={link?.invite ?? null}
        email={link?.email}
        onClose={() => setLink(null)}
      />
    </Page>
  )
}
