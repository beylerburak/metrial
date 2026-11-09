import { RefreshCwIcon } from "lucide-react"

import { QueryBoundary } from "@/components/shared/query-boundary"
import { SectionCard, SectionHeader } from "@/components/shared/section-card"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { DoctorReport, useDoctor } from "@/features/doctor"
import { useMessages } from "@/i18n"

import { setupMessages } from "../messages"
import type { SetupStep, StepKey, StepStatus } from "../types"
import { StepMarker } from "./step-marker"

const VARIANT: Record<StepStatus, "success" | "secondary" | "warning"> = {
  done: "success",
  todo: "warning",
  skipped: "secondary",
  unavailable: "secondary",
}

/** The step list with each status (click to open a step) and the doctor's checks. */
export function SummaryStep({
  steps,
  onOpen,
}: {
  steps: SetupStep[]
  onOpen: (key: StepKey) => void
}) {
  const t = useMessages(setupMessages)
  const s = t.summary
  const doctor = useDoctor()
  const open = steps.filter((x) => x.status === "todo" && !x.optional).length

  return (
    <>
      <SectionCard
        title={s.steps}
        description={open > 0 ? s.remaining(open) : s.allDone}
        as="ul"
      >
        {steps.map((step, i) => (
          <li key={step.key}>
            <button
              type="button"
              onClick={() => onOpen(step.key)}
              className="flex w-full items-center gap-3 px-4 py-3 text-left focus-ring transition-colors duration-75 hover:bg-gray-alpha-50"
            >
              <StepMarker status={step.status} index={i + 1} />
              <span className="min-w-0 flex-1 truncate text-sm font-medium text-foreground">
                {t.steps[step.key].title}
                {step.optional ? (
                  <span className="font-normal text-secondary">
                    {" "}
                    · {t.optional}
                  </span>
                ) : null}
              </span>
              <Badge
                size="sm"
                variant={
                  step.optional && step.status === "todo"
                    ? "secondary"
                    : VARIANT[step.status]
                }
              >
                {t.status[step.status]}
              </Badge>
            </button>
          </li>
        ))}
      </SectionCard>

      <section className="flex flex-col gap-3">
        <SectionHeader
          title={s.diagnostics}
          description={s.diagnosticsDescription}
          actions={
            <Button
              variant="outline"
              loading={doctor.isFetching}
              onClick={() => void doctor.refetch()}
            >
              <RefreshCwIcon />
              {s.rerun}
            </Button>
          }
        />
        <QueryBoundary query={doctor} skeleton="table">
          {(report) => <DoctorReport report={report} />}
        </QueryBoundary>
      </section>
    </>
  )
}
