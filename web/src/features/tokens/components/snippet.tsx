import { CopyButton } from "@/components/shared/copy-button"
import { cn } from "@/lib/utils"

/** A (labelled) command or config with a copy button. */
export function Snippet({
  label,
  value,
  multiline = false,
  copyLabel,
  copiedLabel,
}: {
  label?: string
  value: string
  /** Keep line breaks (config files, prompts). */
  multiline?: boolean
  copyLabel: string
  copiedLabel: string
}) {
  return (
    <div className="flex flex-col gap-1.5">
      {label ? (
        <span className="text-sm font-medium text-foreground">{label}</span>
      ) : null}
      <div className="flex items-start justify-between gap-2 rounded-[10px] border border-gray-alpha-150 bg-gray-alpha-50 py-2 pr-2 pl-3">
        <code
          className={cn(
            "min-w-0 py-0.5 font-mono text-xs break-all text-gray-alpha-700",
            multiline &&
              "max-h-56 overflow-y-auto break-words whitespace-pre-wrap"
          )}
        >
          {value}
        </code>
        <CopyButton value={value} label={copyLabel} copiedLabel={copiedLabel} />
      </div>
    </div>
  )
}
