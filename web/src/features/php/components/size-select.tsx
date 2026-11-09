import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"

type SizeSelectProps = {
  id: string
  value: string
  options: string[]
  invalid?: boolean
  className?: string
  onChange: (value: string) => void
}

/** Select of PHP sizes (`128M`, `1G`); a stored custom value stays selectable. */
export function SizeSelect({
  id,
  value,
  options,
  invalid,
  className,
  onChange,
}: SizeSelectProps) {
  const all = options.includes(value) ? options : [value, ...options]
  return (
    <Select value={value} onValueChange={onChange}>
      <SelectTrigger
        id={id}
        className={className}
        aria-invalid={invalid || undefined}
      >
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {all.map((size) => (
          <SelectItem key={size} value={size}>
            {size.replace(/([KMG])$/, " $1B")}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}
