import { Button } from "@/components/ui/button"
import { useMessages } from "@/i18n"

import { gitDeployMessages } from "../messages"
import type { BuildDetection } from "../types"

type BuildDetectionBoxProps = {
  detection: BuildDetection
  disabled: boolean
  onApply: () => void
}

/** The suggestion from the repository, with notes and a button to prefill the form. */
export function BuildDetectionBox({
  detection,
  disabled,
  onApply,
}: BuildDetectionBoxProps) {
  const { build: t } = useMessages(gitDeployMessages)

  return (
    <div className="flex flex-col gap-3 rounded-xl border bg-gray-alpha-50 p-4 text-sm">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex min-w-0 flex-col gap-1">
          <span className="font-medium">
            {t.detected(
              detection.framework === "static" ? t.staticFiles : detection.label
            )}
          </span>
          <span className="font-mono text-xs break-all text-secondary">
            {detection.build_command ?? t.noBuild}
            {" → "}
            {detection.publish_dir}
          </span>
        </div>
        <Button
          type="button"
          size="sm"
          variant="outline"
          disabled={disabled}
          onClick={onApply}
        >
          {t.apply}
        </Button>
      </div>
      {detection.notes.length > 0 ? (
        <ul className="flex list-disc flex-col gap-1 pl-5 text-secondary">
          {detection.notes.map((note) => (
            <li key={note.code}>{t.notes[note.code] ?? note.text}</li>
          ))}
        </ul>
      ) : null}
    </div>
  )
}
