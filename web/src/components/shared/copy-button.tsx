import { CheckIcon, CopyIcon } from "lucide-react"
import { useEffect, useState } from "react"

import { Button } from "@/components/ui/button"

type CopyButtonProps = {
  value: string
  label: string
  copiedLabel: string
  /** Button size; `icon-3xs` (20px) inside a CommandChip, `icon-xs` (28px, outline) over code. */
  size?: "icon-3xs" | "icon-2xs" | "icon-xs" | "icon-sm"
  variant?: "ghost" | "outline"
  className?: string
}

/** Icon button that copies `value` and shows a check for a moment. */
export function CopyButton({
  value,
  label,
  copiedLabel,
  size = "icon-2xs",
  variant = "ghost",
  className,
}: CopyButtonProps) {
  const [copied, setCopied] = useState(false)

  useEffect(() => {
    if (!copied) {
      return
    }
    const timer = window.setTimeout(() => setCopied(false), 1500)
    return () => window.clearTimeout(timer)
  }, [copied])

  async function copy() {
    try {
      await navigator.clipboard.writeText(value)
      setCopied(true)
    } catch {
      // Clipboard access can be denied; the path stays selectable.
    }
  }

  return (
    <Button
      type="button"
      variant={variant}
      size={size}
      className={className}
      aria-label={copied ? copiedLabel : label}
      title={copied ? copiedLabel : label}
      onClick={() => void copy()}
    >
      {copied ? <CheckIcon /> : <CopyIcon />}
    </Button>
  )
}
