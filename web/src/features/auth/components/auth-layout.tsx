import { EyeIcon, EyeOffIcon } from "lucide-react"
import { useState, type ReactNode } from "react"

import { LogoMark } from "@/components/brand"
import { Callout } from "@/components/shared/callout"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { authMessages } from "../messages"
import { CircleAlertIcon } from "lucide-react"

/** Field label above a control: sign-in label (`mt-2.5 mb-1.5`). */
export const authLabelClass =
  "mt-2.5 mb-1.5 cursor-pointer text-sm font-medium text-gray-900 dark:text-gray-alpha-900"

/** Control height of the auth screens: 46px, `rounded-xl` (sign-in). */
export const authControlClass = "h-[46px] rounded-xl px-4"

/**
 * Sign-in frame: wordmark on top, a 360px column centred in the viewport, centred
 * semibold title, the form, then a footer line.
 */
export function AuthLayout({
  title,
  description,
  children,
  footer,
}: {
  title: string
  description?: string
  children: ReactNode
  footer?: ReactNode
}) {
  return (
    <div className="relative flex min-h-svh w-full flex-col items-center justify-center bg-background p-5">
      <div className="stack w-full max-w-[360px] items-stretch py-16 md:py-24">
        <div className="mb-8 flex items-center justify-center gap-2.5 text-lg font-semibold tracking-[-0.01em] text-foreground">
          <LogoMark className="size-6" />
          Metrial
        </div>
        <header className="stack gap-1.5 xl:gap-2.5">
          <h1 className="text-center text-2xl font-semibold text-foreground">
            {title}
          </h1>
          {description ? (
            <p className="text-center text-sm text-secondary">{description}</p>
          ) : null}
        </header>
        <div className="mt-7 stack">{children}</div>
        {footer ? (
          <footer className="mt-4 flex items-center justify-center gap-1 text-center text-sm text-gray-800 dark:text-gray-alpha-800">
            {footer}
          </footer>
        ) : null}
      </div>
    </div>
  )
}

export function AuthError({ children }: { children: string }) {
  return (
    <Callout
      variant="warning"
      size="xs"
      icon={CircleAlertIcon}
      lead={children}
      className="mb-2"
    />
  )
}

/** Password input with a show/hide eye on the right. */
export function PasswordInput(props: React.ComponentProps<typeof Input>) {
  const t = useMessages(authMessages)
  const [shown, setShown] = useState(false)
  const Icon = shown ? EyeOffIcon : EyeIcon
  return (
    <div className="relative">
      <Input
        {...props}
        type={shown ? "text" : "password"}
        className={cn(authControlClass, "pr-10", props.className)}
      />
      <button
        type="button"
        aria-label={shown ? t.hidePassword : t.showPassword}
        aria-pressed={shown}
        onClick={() => setShown(!shown)}
        className="absolute inset-y-0 right-0 flex items-center rounded-r-lg px-4 text-secondary hover:text-foreground focus-visible:outline-foreground"
      >
        <Icon className="size-4" strokeWidth={1.5} />
      </button>
    </div>
  )
}
