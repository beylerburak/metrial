import { cn } from "@/lib/utils"

import { useLogoVariant, type LogoVariant } from "./logo-variant"

/**
 * The Metrial mark: an M built from the ticks of a ruler. Two full-height strokes and three
 * short ticks stepping down between them. Drawn on a 24-unit grid in `currentColor`.
 */
const MARKS: Record<LogoVariant, React.ReactNode> = {
  ticks: (
    <path d="M1 2h3.4v20H1zM5.65 2h3.4v10h-3.4zM10.3 8h3.4v10h-3.4zM14.95 2h3.4v10h-3.4zM19.6 2H23v20h-3.4z" />
  ),
  scale: (
    <path d="M1 2h2.5v20H1zM4.25 2h2.5v8h-2.5zM7.5 6H10v8H7.5zM10.75 10h2.5v8h-2.5zM14 6h2.5v8H14zM17.25 2h2.5v8h-2.5zM20.5 2H23v20h-2.5z" />
  ),
  ruler: <path d="M1 4h22v16h-4v-6h-2.5v6h-3V10h-3v10h-3v-6H5v6H1z" />,
}

export function LogoMark({ className, ...props }: React.ComponentProps<"svg">) {
  const variant = useLogoVariant()
  return (
    <svg
      viewBox="0 0 24 24"
      fill="currentColor"
      aria-hidden
      className={cn("size-5 shrink-0", className)}
      {...props}
    >
      {MARKS[variant]}
    </svg>
  )
}
