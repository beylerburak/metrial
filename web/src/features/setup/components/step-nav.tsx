import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { setupMessages } from "../messages"
import type { SetupStep } from "../types"
import type { WizardKey } from "../lib/wizard"
import { StepMarker } from "./step-marker"

/** The vertical step list: marker, label, a muted note for optional/skipped/unavailable. */
export function StepNav({
  steps,
  active,
  onSelect,
}: {
  steps: SetupStep[]
  active: WizardKey
  onSelect: (key: WizardKey) => void
}) {
  const t = useMessages(setupMessages)
  const items: {
    key: WizardKey
    title: string
    note?: string
    marker: SetupStep["status"] | "summary"
  }[] = [
    ...steps.map((s) => ({
      key: s.key,
      title: t.steps[s.key].title,
      marker: s.status,
      note:
        s.status === "skipped" || s.status === "unavailable"
          ? t.status[s.status]
          : s.optional && s.status !== "done"
            ? t.optional
            : undefined,
    })),
    { key: "summary", title: t.summary.title, marker: "summary" },
  ]

  return (
    <nav
      aria-label={t.stepsLabel}
      className="lg:sticky lg:top-[calc(var(--app-header-height)+1.25rem)] lg:self-start"
    >
      <ol className="m-0 flex list-none flex-col gap-1 p-0">
        {items.map((item, i) => {
          const current = item.key === active
          return (
            <li key={item.key}>
              <button
                type="button"
                aria-current={current ? "step" : undefined}
                onClick={() => onSelect(item.key)}
                className={cn(
                  "flex h-9 w-full items-center gap-2.5 rounded-[10px] px-2 text-left text-sm font-medium focus-ring transition-colors duration-75",
                  current
                    ? "bg-gray-alpha-100 text-foreground"
                    : "text-secondary hover:bg-gray-alpha-50 hover:text-foreground"
                )}
              >
                <StepMarker status={item.marker} index={i + 1} />
                <span className="min-w-0 flex-1 truncate">{item.title}</span>
                {item.note ? (
                  <span className="shrink-0 text-xs font-normal text-subtle">
                    {item.note}
                  </span>
                ) : null}
              </button>
            </li>
          )
        })}
      </ol>
    </nav>
  )
}
