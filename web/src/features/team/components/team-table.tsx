import type { UseQueryResult } from "@tanstack/react-query"
import {
  BanIcon,
  CirclePlayIcon,
  KeyRoundIcon,
  PlusIcon,
  ShieldOffIcon,
  Trash2Icon,
  UserIcon,
  UsersIcon,
} from "lucide-react"
import { useState } from "react"
import { toast } from "sonner"

import {
  DataView,
  DateCell,
  PrimaryCell,
  type DataViewColumn,
  type DataViewFilter,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { useCurrentUser } from "@/features/auth"
import {
  DeleteLoginDialog,
  LoginLinkDialog,
  ResetPasswordDialog,
  ResetTotpDialog,
  type LoginInvite,
} from "@/features/customers"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { teamQueryKey } from "../api"
import { useSetMemberDisabled } from "../hooks/use-team"
import { teamMessages } from "../messages"
import type { TeamMember } from "../types"

function memberState(member: TeamMember): "disabled" | "invited" | "active" {
  return member.disabled
    ? "disabled"
    : member.has_password
      ? "active"
      : "invited"
}

/** Team list: member, role, 2FA, status, last sign-in, and the row menu (reuses the login dialogs). */
export function TeamTable({
  query,
  onInvite,
}: {
  query: UseQueryResult<TeamMember[]>
  onInvite: () => void
}) {
  const t = useMessages(teamMessages)
  const errorMessage = useErrorMessage()
  const me = useCurrentUser()
  const toggle = useSetMemberDisabled()
  const [link, setLink] = useState<{
    invite: LoginInvite
    email: string
  } | null>(null)
  const [resetting, setResetting] = useState<TeamMember | null>(null)
  const [resettingTotp, setResettingTotp] = useState<TeamMember | null>(null)
  const [deleting, setDeleting] = useState<TeamMember | null>(null)

  function setDisabled(member: TeamMember, disabled: boolean) {
    toggle.mutate(
      { id: member.id, disabled },
      {
        onSuccess: () =>
          toast.success(
            disabled ? t.disabledDone(member.name) : t.enabledDone(member.name)
          ),
        onError: (error) => toast.error(errorMessage(error)),
      }
    )
  }

  const columns: DataViewColumn<TeamMember>[] = [
    {
      id: "member",
      header: t.columns.member,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (member) => (
        <PrimaryCell
          icon={UserIcon}
          title={
            <span className="inline-flex items-center gap-2">
              {member.name}
              {member.id === me.id ? (
                <Badge variant="secondary" size="xs">
                  {t.badges.you}
                </Badge>
              ) : null}
            </span>
          }
          subtitle={member.email}
        />
      ),
      sortValue: (member) => member.name,
    },
    {
      id: "role",
      header: t.columns.role,
      width: "max-content",
      cell: (member) => (
        <Badge variant={member.role === "admin" ? "purple" : "info"} size="sm">
          {t.roles[member.role]}
        </Badge>
      ),
      sortValue: (member) => member.role,
    },
    {
      id: "twoFactor",
      header: t.columns.twoFactor,
      width: "max-content",
      hideBelow: "md",
      cell: (member) =>
        member.totp_enabled ? (
          <Badge variant="success" size="sm">
            {t.badges.twoFactorOn}
          </Badge>
        ) : (
          <Badge variant="outline" size="sm">
            {t.badges.twoFactorOff}
          </Badge>
        ),
      sortValue: (member) => member.totp_enabled,
    },
    {
      id: "status",
      header: t.columns.status,
      width: "max-content",
      cell: (member) =>
        member.disabled ? (
          <Badge variant="secondary" size="sm">
            {t.badges.disabled}
          </Badge>
        ) : member.has_password ? (
          <Badge variant="success" size="sm">
            {t.badges.active}
          </Badge>
        ) : (
          <Badge variant="warning" size="sm">
            {t.badges.invited}
          </Badge>
        ),
      sortValue: (member) => memberState(member),
    },
    {
      id: "last_login",
      header: t.columns.lastLogin,
      width: "max-content",
      align: "right",
      hideBelow: "sm",
      cell: (member) => (
        <DateCell
          value={member.last_login_at}
          relative
          empty={t.neverLoggedIn}
        />
      ),
      sortValue: (member) => member.last_login_at,
    },
  ]

  const filters: DataViewFilter<TeamMember>[] = [
    {
      id: "role",
      label: t.filter.role,
      pinned: true,
      options: [
        { value: "admin", label: t.roles.admin },
        { value: "staff", label: t.roles.staff },
      ],
      value: (member) => member.role,
    },
    {
      id: "status",
      label: t.filter.status,
      pinned: true,
      options: [
        { value: "active", label: t.badges.active },
        { value: "invited", label: t.badges.invited },
        { value: "disabled", label: t.badges.disabled },
      ],
      value: (member) => memberState(member),
    },
    {
      id: "twoFactor",
      label: t.filter.twoFactor,
      options: [
        { value: "on", label: t.badges.twoFactorOn },
        { value: "off", label: t.badges.twoFactorOff },
      ],
      value: (member) => (member.totp_enabled ? "on" : "off"),
    },
  ]

  return (
    <>
      <DataView
        id="team"
        query={query}
        columns={columns}
        filters={filters}
        getRowId={(member) => member.id}
        rowLabel={(member) => member.name}
        search={(member) => `${member.name} ${member.email}`}
        searchPlaceholder={t.search}
        defaultSort={{ id: "member", desc: false }}
        pageSize={0}
        empty={{
          icon: <UsersIcon />,
          title: t.empty.title,
          description: t.empty.description,
          action: (
            <Button onClick={onInvite}>
              <PlusIcon />
              {t.invite}
            </Button>
          ),
        }}
        rowActions={(member) => (
          <RowActionsMenu
            label={t.actionsFor(member.name)}
            actions={[
              {
                label: t.actions.resetPassword,
                icon: KeyRoundIcon,
                onSelect: () => setResetting(member),
              },
              ...(member.totp_enabled
                ? [
                    {
                      label: t.actions.resetTotp,
                      icon: ShieldOffIcon,
                      onSelect: () => setResettingTotp(member),
                    },
                  ]
                : []),
              // Nobody locks themselves out or deletes their own account here.
              ...(member.id === me.id
                ? []
                : [
                    member.disabled
                      ? {
                          label: t.actions.enable,
                          icon: CirclePlayIcon,
                          onSelect: () => setDisabled(member, false),
                        }
                      : {
                          label: t.actions.disable,
                          icon: BanIcon,
                          onSelect: () => setDisabled(member, true),
                        },
                    {
                      label: t.actions.remove,
                      icon: Trash2Icon,
                      destructive: true,
                      onSelect: () => setDeleting(member),
                    },
                  ]),
            ]}
          />
        )}
      />
      <ResetPasswordDialog
        listKey={teamQueryKey}
        login={resetting}
        onClose={() => setResetting(null)}
        onInvite={(invite, email) => setLink({ invite, email })}
      />
      <ResetTotpDialog
        listKey={teamQueryKey}
        login={resettingTotp}
        onClose={() => setResettingTotp(null)}
      />
      <DeleteLoginDialog
        listKey={teamQueryKey}
        login={deleting}
        onClose={() => setDeleting(null)}
      />
      <LoginLinkDialog
        invite={link?.invite ?? null}
        reset
        email={link?.email}
        onClose={() => setLink(null)}
      />
    </>
  )
}
