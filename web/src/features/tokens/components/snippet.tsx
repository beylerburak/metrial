import { CopyButton } from "@/components/shared/copy-button"

/** A labelled one-line command with a copy button. */
export function Snippet({
  label,
  value,
  copyLabel,
  copiedLabel,
}: {
  label: string
  value: string
  copyLabel: string
  copiedLabel: string
}) {
  return (
    <div className="flex flex-col gap-1.5">
      <span className="text-sm font-medium text-foreground">{label}</span>
      <div className="flex items-start justify-between gap-2 rounded-[10px] border border-gray-alpha-150 bg-gray-alpha-50 py-2 pr-2 pl-3">
        <code className="min-w-0 py-0.5 font-mono text-xs break-all text-gray-alpha-700">
          {value}
        </code>
        <CopyButton value={value} label={copyLabel} copiedLabel={copiedLabel} />
      </div>
    </div>
  )
}
