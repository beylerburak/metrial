import { useLayoutEffect, useRef, useState } from "react"

/**
 * How many leading items of a row fit its width, with `active` always among them. `row` is the
 * element that gives the width; `ruler` holds one element per item, in order, then the "more"
 * control, each as wide as it renders in the row. Measured again when either changes size.
 */
export function useFittingItems<T>(items: T[], active: T, gap: number) {
  const row = useRef<HTMLDivElement>(null)
  const ruler = useRef<HTMLDivElement>(null)
  const [size, setSize] = useState<{ row: number; items: number[] }>()

  useLayoutEffect(() => {
    if (!row.current || !ruler.current) return
    const [rowEl, rulerEl] = [row.current, ruler.current]
    const measure = () => {
      const next = {
        row: rowEl.clientWidth,
        items: Array.from(
          rulerEl.children,
          (el) => el.getBoundingClientRect().width
        ),
      }
      setSize((old) =>
        old && old.row === next.row && String(old.items) === String(next.items)
          ? old
          : next
      )
    }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(rowEl)
    observer.observe(rulerEl)
    return () => observer.disconnect()
  }, [items.length])

  if (!size) return { row, ruler, shown: items, hidden: [] }
  const width = (i: number) => (size.items[i] ?? 0) + gap
  const total = items.reduce((sum, _, i) => sum + width(i), -gap)
  if (total <= size.row) return { row, ruler, shown: items, hidden: [] }

  // The leading items that fit beside the "more" control and the active item.
  const at = items.indexOf(active)
  const room = size.row - width(items.length) - (at < 0 ? 0 : width(at))
  const used = (end: number) =>
    items
      .slice(0, end)
      .reduce((sum, _, i) => sum + (i === at ? 0 : width(i)), 0)
  const isShown = (i: number) => i === at || used(i + 1) <= room
  return {
    row,
    ruler,
    shown: items.filter((_, i) => isShown(i)),
    hidden: items.filter((_, i) => !isShown(i)),
  }
}
