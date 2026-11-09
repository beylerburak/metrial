import { CheckIcon, MinusIcon } from "lucide-react"

import { cn } from "@/lib/utils"

import type { StepStatus } from "../types"

/** 20px round marker: filled check when done, dashed when skipped, a dash when unavailable. */
export function StepMarker({
  status,
  index,
}: {
  status: StepStatus | "summary"
  index: number
}) {
  return (
    <span
      aria-hidden
      className={cn(
        "flex size-5 shrink-0 items-center justify-center rounded-full border text-2xs font-medium tabular-nums",
        status === "done" && "border-foreground bg-foreground text-background",
        status === "todo" && "border-gray-alpha-300 text-secondary",
        status === "summary" && "border-gray-alpha-300 text-secondary",
        status === "skipped" &&
          "border-dashed border-gray-alpha-400 text-subtle",
        status === "unavailable" && "border-gray-alpha-200 text-subtle"
      )}
    >
      {status === "done" ? (
        <CheckIcon strokeWidth={2} className="size-3" />
      ) : status === "unavailable" || status === "skipped" ? (
        <MinusIcon strokeWidth={2} className="size-3" />
      ) : (
        index
      )}
    </span>
  )
}
