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
import { SectionCard } from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"
import { useErrorMessage } from "@/lib/use-error-message"

import { customerLoginsQueryKey } from "../api"
import { useCustomerLogins, useSetLoginDisabled } from "../hooks/use-logins"
import { customersMessages } from "../messages"
import type { CustomerLogin, LoginInvite } from "../types"
import { AddLoginDialog } from "./add-login-dialog"
import {
  DeleteLoginDialog,
  ResetPasswordDialog,
  ResetTotpDialog,
} from "./login-dialogs"
import { LoginLinkDialog } from "./login-link-dialog"

function loginState(login: CustomerLogin): "disabled" | "invited" | "active" {
  return login.disabled ? "disabled" : login.has_password ? "active" : "invited"
}

/** Customer detail card: the logins of this customer and their admin actions. */
export function LoginsSection({ customerId }: { customerId: number }) {
  const t = useMessages(customersMessages).logins
  const errorMessage = useErrorMessage()
  const query = useCustomerLogins(customerId)
  const listKey = customerLoginsQueryKey(customerId)
  const toggle = useSetLoginDisabled(listKey)
  const [adding, setAdding] = useState(false)
  const [link, setLink] = useState<{
    invite: LoginInvite
    reset: boolean
    email: string
  } | null>(null)
  const [resetting, setResetting] = useState<CustomerLogin | null>(null)
  const [resettingTotp, setResettingTotp] = useState<CustomerLogin | null>(null)
  const [deleting, setDeleting] = useState<CustomerLogin | null>(null)

  function setDisabled(login: CustomerLogin, disabled: boolean) {
    toggle.mutate(
      { id: login.id, disabled },
      {
        onSuccess: () =>
          toast.success(
            disabled ? t.disabledDone(login.name) : t.enabled(login.name)
          ),
        onError: (error) => toast.error(errorMessage(error)),
      }
    )
  }

  const columns: DataViewColumn<CustomerLogin>[] = [
    {
      id: "login",
      header: t.columns.login,
      width: "minmax(12rem,2fr)",
      hideable: false,
      cell: (login) => (
        <PrimaryCell
          icon={UserIcon}
          title={login.name}
          subtitle={login.email}
        />
      ),
      sortValue: (login) => login.name,
    },
    {
      id: "status",
      header: t.columns.status,
      width: "max-content",
      cell: (login) => (
        <span className="flex flex-wrap items-center gap-1.5">
          {login.disabled ? (
            <Badge variant="secondary" size="sm">
              {t.badges.disabled}
            </Badge>
          ) : login.has_password ? (
            <Badge variant="success" size="sm">
              {t.badges.active}
            </Badge>
          ) : null}
          {login.totp_enabled ? (
            <Badge variant="outline" size="sm">
              {t.badges.totp}
            </Badge>
          ) : null}
          {login.has_password ? null : (
            <Badge variant="warning" size="sm">
              {t.badges.invited}
            </Badge>
          )}
        </span>
      ),
      sortValue: (login) => loginState(login),
    },
    {
      id: "last_login",
      header: t.columns.lastLogin,
      width: "max-content",
      align: "right",
      hideBelow: "sm",
      cell: (login) => (
        <DateCell
          value={login.last_login_at}
          relative
          empty={t.neverLoggedIn}
        />
      ),
      sortValue: (login) => login.last_login_at,
    },
  ]

  const filters: DataViewFilter<CustomerLogin>[] = [
    {
      id: "status",
      label: t.columns.status,
      pinned: true,
      options: [
        { value: "active", label: t.badges.active },
        { value: "invited", label: t.badges.invited },
        { value: "disabled", label: t.badges.disabled },
      ],
      value: (login) => loginState(login),
    },
    {
      id: "totp",
      label: t.badges.totp,
      options: [
        { value: "on", label: t.filter.totpOn },
        { value: "off", label: t.filter.totpOff },
      ],
      value: (login) => (login.totp_enabled ? "on" : "off"),
    },
  ]

  return (
    <>
      <SectionCard
        as="div"
        variant="bare"
        title={t.title}
        description={t.description}
        actions={
          (query.data?.length ?? 0) > 0 ? (
            <Button variant="outline" onClick={() => setAdding(true)}>
              <PlusIcon />
              {t.add}
            </Button>
          ) : null
        }
      >
        <DataView
          id="customer-logins"
          urlPrefix="lg"
          query={query}
          columns={columns}
          filters={filters}
          getRowId={(login) => login.id}
          rowLabel={(login) => login.name}
          search={(login) => `${login.name} ${login.email}`}
          searchPlaceholder={t.search}
          defaultSort={{ id: "login", desc: false }}
          pageSize={0}
          empty={{
            icon: <UsersIcon />,
            title: t.emptyTitle,
            description: t.empty,
            action: (
              <Button onClick={() => setAdding(true)}>
                <PlusIcon />
                {t.add}
              </Button>
            ),
          }}
          rowActions={(login) => (
            <RowActionsMenu
              label={t.actionsFor(login.name)}
              actions={[
                {
                  label: t.actions.resetPassword,
                  icon: KeyRoundIcon,
                  onSelect: () => setResetting(login),
                },
                ...(login.totp_enabled
                  ? [
                      {
                        label: t.actions.resetTotp,
                        icon: ShieldOffIcon,
                        onSelect: () => setResettingTotp(login),
                      },
                    ]
                  : []),
                login.disabled
                  ? {
                      label: t.actions.enable,
                      icon: CirclePlayIcon,
                      onSelect: () => setDisabled(login, false),
                    }
                  : {
                      label: t.actions.disable,
                      icon: BanIcon,
                      onSelect: () => setDisabled(login, true),
                    },
                {
                  label: t.actions.remove,
                  icon: Trash2Icon,
                  destructive: true,
                  onSelect: () => setDeleting(login),
                },
              ]}
            />
          )}
        />
      </SectionCard>
      <AddLoginDialog
        customerId={customerId}
        open={adding}
        onOpenChange={setAdding}
        onInvite={(invite, email) => setLink({ invite, reset: false, email })}
      />
      <ResetPasswordDialog
        listKey={listKey}
        login={resetting}
        onClose={() => setResetting(null)}
        onInvite={(invite, email) => setLink({ invite, reset: true, email })}
      />
      <ResetTotpDialog
        listKey={listKey}
        login={resettingTotp}
        onClose={() => setResettingTotp(null)}
      />
      <DeleteLoginDialog
        listKey={listKey}
        login={deleting}
        onClose={() => setDeleting(null)}
      />
      <LoginLinkDialog
        invite={link?.invite ?? null}
        reset={link?.reset}
        email={link?.email}
        onClose={() => setLink(null)}
      />
    </>
  )
}
