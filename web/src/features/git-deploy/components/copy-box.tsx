import { CopyButton } from "@/components/shared/copy-button"
import { useMessages } from "@/i18n"

import { gitDeployMessages } from "../messages"

/** Selectable monospace block with a copy button, for keys and URLs. */
export function CopyBox({ value }: { value: string }) {
  const t = useMessages(gitDeployMessages)

  return (
    <div className="mt-2 flex items-start gap-1 rounded-[10px] border border-gray-alpha-200 bg-gray-alpha-50 py-1.5 pr-1.5 pl-3">
      <code className="min-w-0 flex-1 font-mono text-xs leading-5 break-all text-gray-alpha-700 select-all">
        {value}
      </code>
      <CopyButton
        value={value}
        label={t.copy}
        copiedLabel={t.copied}
        size="icon-xs"
      />
    </div>
  )
}
