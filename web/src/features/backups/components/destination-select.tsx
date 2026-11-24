import { useIsOperator } from "@/features/auth"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { useMessages } from "@/i18n"

import { useDestinations } from "../hooks/use-destinations"
import { backupsMessages } from "../messages"

const LOCAL = "local"

/**
 * Destination picker: `null` is the built-in Local storage. The list is already scoped to the
 * actor by the server; admins only pick admin destinations (plus one that is already selected,
 * e.g. a customer's), destinations that need a reconnect are shown but disabled.
 */
export function DestinationSelect({
  value,
  onChange,
  id,
  name,
}: {
  value: number | null
  onChange: (value: number | null) => void
  id?: string
  name?: string
}) {
  const t = useMessages(backupsMessages)
  const isOperator = useIsOperator()
  const destinations = useDestinations()
  const options = (destinations.data ?? []).filter(
    (d) =>
      !d.builtin && (!isOperator || d.customer_id === null || d.id === value)
  )
  return (
    <Select
      name={name}
      value={value === null ? LOCAL : String(value)}
      onValueChange={(next) => onChange(next === LOCAL ? null : Number(next))}
    >
      <SelectTrigger id={id}>
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        <SelectItem value={LOCAL}>{t.localStorage}</SelectItem>
        {options.map((d) => (
          <SelectItem
            key={d.id}
            value={String(d.id)}
            disabled={d.status === "needs_reconnect"}
          >
            {d.name}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}
