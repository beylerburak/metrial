import { cn } from "@/lib/utils"

/**
 * The Metrial mark: a ruler whose notches leave an M. Drawn on a 24-unit grid in
 * `currentColor`; `public/favicon.svg` is the same shape on a tile.
 */
export function LogoMark({ className, ...props }: React.ComponentProps<"svg">) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="currentColor"
      aria-hidden
      className={cn("size-5 shrink-0", className)}
      {...props}
    >
      <path d="M1 4h22v16h-4v-6h-2.5v6h-3V10h-3v10h-3v-6H5v6H1z" />
    </svg>
  )
}
