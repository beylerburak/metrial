import { Kbd } from "@/components/ui/kbd"

/** Right-aligned row of key caps, e.g. `<Shortcut keys={["⌘", "K"]} />`. */
export function Shortcut({ keys }: { keys: string[] }) {
  return (
    <span className="ml-auto flex gap-0.5">
      {keys.map((key) => (
        <Kbd key={key}>{key}</Kbd>
      ))}
    </span>
  )
}
