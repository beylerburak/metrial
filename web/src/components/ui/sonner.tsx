import { useTheme } from "@/app/theme-provider"
import { Toaster as Sonner, type ToasterProps } from "sonner"
import { Loader2Icon } from "lucide-react"

/**
 * "Glass" toast: a dark frosted card in both themes with a coloured status dot, 13px
 * medium title, 12.5px description and a quiet × (styles in src/styles/toast.css, keyed on
 * the `glass-toast` class). Call sites keep using `toast.success(...)` etc.
 */
const dot = <span className="glass-toast-dot" aria-hidden />

const Toaster = ({ ...props }: ToasterProps) => {
  const { theme = "system" } = useTheme()

  return (
    <Sonner
      theme={theme as ToasterProps["theme"]}
      className="toaster group"
      closeButton
      icons={{
        success: dot,
        info: dot,
        warning: dot,
        error: dot,
        loading: (
          <Loader2Icon
            className="size-4 animate-spin text-(--toast-description)"
            aria-hidden
          />
        ),
      }}
      style={{ "--border-radius": "12px" } as React.CSSProperties}
      toastOptions={{
        unstyled: false,
        className: "glass-toast",
      }}
      {...props}
    />
  )
}

export { Toaster }
