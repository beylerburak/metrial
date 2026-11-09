import { CheckboxOption } from "@/components/shared/checkbox-option"
import { useMessages } from "@/i18n"

import { importMessages } from "../messages"

export type Toggles = { files: boolean; databases: boolean; mail: boolean }

export const DEFAULT_TOGGLES: Toggles = {
  files: true,
  databases: true,
  mail: true,
}

/** Web files / database contents / stored mail, all on by default. */
export function OptionsToggles({
  value,
  onChange,
  withHints = false,
}: {
  value: Toggles
  onChange: (next: Toggles) => void
  withHints?: boolean
}) {
  const t = useMessages(importMessages).plan
  return (
    <div className="flex flex-col gap-4">
      <CheckboxOption
        checked={value.files}
        onCheckedChange={(files) => onChange({ ...value, files })}
        title={t.files}
        description={withHints ? t.filesHint : undefined}
      />
      <CheckboxOption
        checked={value.databases}
        onCheckedChange={(databases) => onChange({ ...value, databases })}
        title={t.databases}
        description={withHints ? t.databasesHint : undefined}
      />
      <CheckboxOption
        checked={value.mail}
        onCheckedChange={(mail) => onChange({ ...value, mail })}
        title={t.mail}
        description={withHints ? t.mailHint : undefined}
      />
    </div>
  )
}
