import { useTheme } from "@/app/theme-provider"
import { Toaster as Sonner, type ToasterProps } from "sonner"
import {
  CircleCheckIcon,
  InfoIcon,
  Loader2Icon,
  OctagonAlertIcon,
  TriangleAlertIcon,
} from "lucide-react"

/**
 * "Glass" toast: a dark frosted card in both themes with a status icon in the status colour, 13px
 * medium title, 12.5px description and a quiet × (styles in src/styles/toast.css, keyed on
 * the `glass-toast` class). Call sites keep using `toast.success(...)` etc.
 */
const Toaster = ({ ...props }: ToasterProps) => {
  const { theme = "system" } = useTheme()

  return (
    <Sonner
      theme={theme as ToasterProps["theme"]}
      className="toaster group"
      closeButton
      icons={{
        success: (
          <CircleCheckIcon
            className="size-4 text-status-good"
            strokeWidth={1.5}
            aria-hidden
          />
        ),
        info: (
          <InfoIcon
            className="size-4 text-(--toast-icon-info)"
            strokeWidth={1.5}
            aria-hidden
          />
        ),
        warning: (
          <TriangleAlertIcon
            className="size-4 text-status-warning"
            strokeWidth={1.5}
            aria-hidden
          />
        ),
        error: (
          <OctagonAlertIcon
            className="size-4 text-error"
            strokeWidth={1.5}
            aria-hidden
          />
        ),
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
