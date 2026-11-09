import { ChevronDownIcon } from "lucide-react"
import { useState } from "react"

import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible"
import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { importMessages } from "../messages"
import type { RunStep } from "../types"
import { StepIcon } from "./run-status-badge"

function StepRow({ step }: { step: RunStep }) {
  const t = useMessages(importMessages)
  const hasLog = step.log.trim() !== ""
  const [open, setOpen] = useState(step.status === "failed")

  return (
    <li className="px-4 py-3">
      <Collapsible open={open} onOpenChange={setOpen}>
        <div className="flex items-center gap-3">
          <StepIcon status={step.status} />
          <span
            className={cn(
              "min-w-0 flex-1 text-sm",
              step.status === "pending" || step.status === "skipped"
                ? "text-secondary"
                : "font-medium text-foreground"
            )}
          >
            {t.steps[step.key] ?? step.label}
          </span>
          <span className="text-xs text-secondary">
            {t.run.stepStatus[step.status]}
          </span>
          {hasLog ? (
            <CollapsibleTrigger asChild>
              <button
                type="button"
                className="inline-flex items-center gap-1 rounded-xs text-xs font-medium text-secondary focus-ring outline-none hover:text-foreground"
              >
                {open ? t.run.hideLog : t.run.showLog}
                <ChevronDownIcon
                  className={cn(
                    "size-3.5 transition-transform",
                    open && "rotate-180"
                  )}
                  strokeWidth={1.5}
                />
              </button>
            </CollapsibleTrigger>
          ) : null}
        </div>
        {step.error ? (
          <p className="mt-2 pl-8 text-sm break-words text-error">
            {step.error}
          </p>
        ) : null}
        {hasLog ? (
          <CollapsibleContent>
            <pre className="mt-2 ml-8 max-h-80 overflow-auto rounded-lg bg-gray-alpha-50 p-3 font-mono text-xs leading-5 whitespace-pre-wrap text-foreground">
              {step.log}
            </pre>
          </CollapsibleContent>
        ) : null}
      </Collapsible>
    </li>
  )
}

export function StepList({ steps }: { steps: RunStep[] }) {
  return (
    <ul className="m-0 list-none divide-y divide-gray-alpha-150 rounded-xl border border-gray-alpha-150 p-0">
      {[...steps]
        .sort((a, b) => a.position - b.position)
        .map((step) => (
          <StepRow key={step.key} step={step} />
        ))}
    </ul>
  )
}
