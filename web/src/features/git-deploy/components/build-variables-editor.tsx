import { PlusIcon, Trash2Icon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useMessages } from "@/i18n"

import { newVariableRow, type VariableRow } from "../lib/build"
import { gitDeployMessages } from "../messages"

type BuildVariablesEditorProps = {
  rows: VariableRow[]
  onChange: (rows: VariableRow[]) => void
  disabled: boolean
}

/** Name/value/secret rows; secret values are typed blind and never prefilled. */
export function BuildVariablesEditor({
  rows,
  onChange,
  disabled,
}: BuildVariablesEditorProps) {
  const { build: t } = useMessages(gitDeployMessages)

  function update(id: number, patch: Partial<VariableRow>) {
    onChange(rows.map((row) => (row.id === id ? { ...row, ...patch } : row)))
  }

  return (
    <div className="flex flex-col gap-2">
      {rows.length > 0 ? (
        <div className="hidden grid-cols-[minmax(0,2fr)_6.5rem_minmax(0,3fr)_2.25rem] gap-2 text-xs text-secondary uppercase sm:grid">
          <span>{t.key}</span>
          <span>{t.type}</span>
          <span>{t.value}</span>
          <span />
        </div>
      ) : null}
      {rows.map((row) => (
        <div
          key={row.id}
          className="grid grid-cols-[minmax(0,1fr)_2.25rem] gap-2 sm:grid-cols-[minmax(0,2fr)_6.5rem_minmax(0,3fr)_2.25rem] sm:items-center"
        >
          <Input
            aria-label={t.key}
            value={row.key}
            placeholder="API_URL"
            className="font-mono"
            autoComplete="off"
            autoCapitalize="off"
            spellCheck={false}
            disabled={disabled}
            onChange={(e) => update(row.id, { key: e.target.value })}
          />
          <Select
            value={row.secret ? "secret" : "plain"}
            disabled={disabled}
            onValueChange={(type) =>
              update(row.id, { secret: type === "secret" })
            }
          >
            <SelectTrigger
              aria-label={t.type}
              className="col-start-1 sm:col-start-auto"
            >
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="plain">{t.plain}</SelectItem>
              <SelectItem value="secret">{t.secret}</SelectItem>
            </SelectContent>
          </Select>
          <Input
            aria-label={t.value}
            type={row.secret ? "password" : "text"}
            value={row.value}
            placeholder={row.stored && row.value === "" ? t.secretKept : ""}
            className="col-start-1 font-mono sm:col-start-auto"
            autoComplete={row.secret ? "new-password" : "off"}
            spellCheck={false}
            disabled={disabled}
            onChange={(e) => update(row.id, { value: e.target.value })}
          />
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label={t.remove(row.key)}
            disabled={disabled}
            className="col-start-2 row-start-1 sm:col-start-auto sm:row-start-auto"
            onClick={() => onChange(rows.filter((r) => r.id !== row.id))}
          >
            <Trash2Icon strokeWidth={1.5} />
          </Button>
        </div>
      ))}
      <div>
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={disabled}
          onClick={() => onChange([...rows, newVariableRow()])}
        >
          <PlusIcon strokeWidth={1.5} />
          {t.addVariable}
        </Button>
      </div>
    </div>
  )
}
