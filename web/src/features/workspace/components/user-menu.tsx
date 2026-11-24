import {
  CheckIcon,
  KeyRoundIcon,
  LogOutIcon,
  MonitorIcon,
  ShieldCheckIcon,
} from "lucide-react"
import { useState, type ReactNode } from "react"

import { useTheme } from "@/app/theme-provider"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { SidebarNavRow, sidebarNavLinkClass } from "@/components/ui/sidebar"
import {
  PasswordDialog,
  SessionsDialog,
  TotpDialog,
  useCurrentUser,
  useIsOperator,
  useLogout,
} from "@/features/auth"
import { AccountTokensDialog } from "@/features/tokens"
import { LOCALE_LABELS, LOCALES, useLocale, useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { useSwitchLocale } from "../hooks/use-switch-locale"
import { workspaceMessages } from "../messages"

const THEMES = ["light", "dark", "system"] as const

/** 32px rows with a 16px text inset, matching the account menu. */
const itemClassName = "h-8 rounded-lg px-3 text-sm"

function initials(name: string) {
  return name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((part) => part[0]?.toLocaleUpperCase())
    .join("")
}

function ChoiceItem({
  selected,
  onSelect,
  children,
}: {
  selected: boolean
  onSelect: () => void
  children: ReactNode
}) {
  return (
    <DropdownMenuItem className={itemClassName} onSelect={onSelect}>
      {children}
      {selected ? (
        <CheckIcon className="ml-auto text-muted-foreground" />
      ) : null}
    </DropdownMenuItem>
  )
}

/** Account menu as the sidebar's bottom row (the account slot). */
export function UserMenu() {
  const user = useCurrentUser()
  const logoutMutation = useLogout()
  // Own API tokens are for admins and staff (a customer, or an admin acting as one, has none).
  const isOperator = useIsOperator()
  const { theme, setTheme } = useTheme()
  const locale = useLocale()
  const switchLocale = useSwitchLocale()
  const { account } = useMessages(workspaceMessages)
  const [dialog, setDialog] = useState<
    "password" | "totp" | "sessions" | "tokens" | null
  >(null)

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger
          aria-label={account.menu}
          className={cn(
            sidebarNavLinkClass,
            "group/navitem rounded-[10px] text-left hover:bg-gray-alpha-100 data-[state=open]:bg-gray-alpha-100"
          )}
        >
          <SidebarNavRow
            icon={
              <span
                aria-hidden
                className="center size-5 rounded-full border border-gray-alpha-200 bg-background text-[0.5625rem] leading-none font-semibold text-foreground"
              >
                {initials(user.name)}
              </span>
            }
            label={user.name}
          />
        </DropdownMenuTrigger>
        <DropdownMenuContent
          side="top"
          align="start"
          sideOffset={6}
          className="w-64 rounded-xl p-1"
        >
          <div className="flex flex-col gap-0.5 rounded-item bg-gray-alpha-100 px-3 py-2.5">
            <span className="text-caption text-muted-foreground">
              {account.label}
            </span>
            <span className="truncate text-sm font-medium">{user.name}</span>
            <span className="truncate text-caption text-muted-foreground">
              {user.email}
            </span>
          </div>
          <DropdownMenuSeparator className="-mx-1 my-1" />
          <DropdownMenuSub>
            <DropdownMenuSubTrigger className={itemClassName}>
              {account.theme}
            </DropdownMenuSubTrigger>
            <DropdownMenuSubContent className="w-40 rounded-xl p-1">
              {THEMES.map((value) => (
                <ChoiceItem
                  key={value}
                  selected={theme === value}
                  onSelect={() => setTheme(value)}
                >
                  {account.themes[value]}
                </ChoiceItem>
              ))}
            </DropdownMenuSubContent>
          </DropdownMenuSub>
          <DropdownMenuSub>
            <DropdownMenuSubTrigger className={itemClassName}>
              {account.language}
            </DropdownMenuSubTrigger>
            <DropdownMenuSubContent className="w-40 rounded-xl p-1">
              {LOCALES.map((value) => (
                <ChoiceItem
                  key={value}
                  selected={locale === value}
                  onSelect={() => switchLocale(value)}
                >
                  {LOCALE_LABELS[value]}
                </ChoiceItem>
              ))}
            </DropdownMenuSubContent>
          </DropdownMenuSub>
          <DropdownMenuSeparator className="-mx-1 my-1" />
          {/* The admin's own account security is not changed while acting as a customer. */}
          {user?.impersonating ? null : (
            <>
              <DropdownMenuItem
                className={itemClassName}
                onSelect={() => setDialog("password")}
              >
                <KeyRoundIcon />
                {account.password}
              </DropdownMenuItem>
              <DropdownMenuItem
                className={itemClassName}
                onSelect={() => setDialog("totp")}
              >
                <ShieldCheckIcon />
                {account.twoFactor}
              </DropdownMenuItem>
            </>
          )}
          <DropdownMenuItem
            className={itemClassName}
            onSelect={() => setDialog("sessions")}
          >
            <MonitorIcon />
            {account.sessions}
          </DropdownMenuItem>
          {isOperator ? (
            <DropdownMenuItem
              className={itemClassName}
              onSelect={() => setDialog("tokens")}
            >
              <KeyRoundIcon />
              {account.apiTokens}
            </DropdownMenuItem>
          ) : null}
          <DropdownMenuSeparator className="-mx-1 my-1" />
          <DropdownMenuItem
            className={itemClassName}
            disabled={logoutMutation.isPending}
            onSelect={() => logoutMutation.mutate()}
          >
            <LogOutIcon />
            {account.signOut}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <PasswordDialog
        open={dialog === "password"}
        onOpenChange={(open) => !open && setDialog(null)}
      />
      <TotpDialog
        open={dialog === "totp"}
        onOpenChange={(open) => !open && setDialog(null)}
      />
      <SessionsDialog
        open={dialog === "sessions"}
        onOpenChange={(open) => !open && setDialog(null)}
      />
      {isOperator ? (
        <AccountTokensDialog
          open={dialog === "tokens"}
          onOpenChange={(open) => !open && setDialog(null)}
        />
      ) : null}
    </>
  )
}
