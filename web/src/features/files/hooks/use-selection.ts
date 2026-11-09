import { useCallback, useMemo, useRef, useState } from "react"

type Modifiers = { shiftKey: boolean; metaKey: boolean; ctrlKey: boolean }

/**
 * File-explorer selection over an ordered list of names: click selects one, ⌘/Ctrl-click
 * toggles, Shift-click selects the range from the last clicked row. Checkboxes toggle.
 */
export function useSelection(names: string[]) {
  const [picked, setPicked] = useState<Set<string>>(new Set())
  const anchor = useRef<number | null>(null)
  // Names that disappeared (deleted, renamed, other folder) drop out on their own.
  const selected = useMemo(
    () => new Set(names.filter((n) => picked.has(n))),
    [names, picked]
  )

  const range = useCallback(
    (to: number, base: Set<string>) => {
      const from = anchor.current ?? to
      const [a, b] = from < to ? [from, to] : [to, from]
      const next = new Set(base)
      names.slice(a, b + 1).forEach((n) => next.add(n))
      return next
    },
    [names]
  )

  const click = useCallback(
    (index: number, mods: Modifiers) => {
      const name = names[index]
      if (mods.shiftKey) {
        setPicked(
          range(index, mods.metaKey || mods.ctrlKey ? selected : new Set())
        )
        return
      }
      anchor.current = index
      if (mods.metaKey || mods.ctrlKey) {
        const next = new Set(selected)
        if (next.has(name)) next.delete(name)
        else next.add(name)
        setPicked(next)
      } else {
        setPicked(new Set([name]))
      }
    },
    [names, range, selected]
  )

  const toggle = useCallback(
    (index: number, shift: boolean) => {
      const name = names[index]
      if (shift && anchor.current !== null) {
        setPicked(range(index, selected))
        return
      }
      anchor.current = index
      const next = new Set(selected)
      if (next.has(name)) next.delete(name)
      else next.add(name)
      setPicked(next)
    },
    [names, range, selected]
  )

  /** Right-click: keep a selection that contains the row, otherwise select just it. */
  const focus = useCallback(
    (index: number) => {
      const name = names[index]
      if (!selected.has(name)) {
        anchor.current = index
        setPicked(new Set([name]))
      }
    },
    [names, selected]
  )

  const selectAll = useCallback(() => setPicked(new Set(names)), [names])
  const clear = useCallback(() => {
    anchor.current = null
    setPicked(new Set())
  }, [])

  return { selected, click, toggle, focus, selectAll, clear }
}

export type Selection = ReturnType<typeof useSelection>
