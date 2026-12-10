import {
  createContext,
  useContext,
  useMemo,
  useState,
  type ReactNode,
} from "react"

import { usePlainHotkey } from "@/hooks/use-plain-hotkey"

import { ShortcutsDialog } from "../components/shortcuts-dialog"

type ShortcutsControls = { open: () => void }

const ShortcutsContext = createContext<ShortcutsControls | null>(null)

/** Focuses the page's list search (`data-hotkey-search`); false when there is none. */
function focusSearch(): boolean {
  const field = document.querySelector<HTMLElement>("[data-hotkey-search]")
  if (!field) return false
  field.focus()
  return true
}

/** Owns the shortcuts dialog and the global `/` and `?` keys, mounted once in the app shell. */
export function ShortcutsProvider({ children }: { children: ReactNode }) {
  const [isOpen, setOpen] = useState(false)
  usePlainHotkey("?", () => setOpen(true))
  usePlainHotkey("/", () => (focusSearch() ? undefined : false))
  const controls = useMemo(() => ({ open: () => setOpen(true) }), [])

  return (
    <ShortcutsContext.Provider value={controls}>
      {children}
      <ShortcutsDialog open={isOpen} onOpenChange={setOpen} />
    </ShortcutsContext.Provider>
  )
}

export function useShortcutsDialog(): ShortcutsControls {
  const controls = useContext(ShortcutsContext)
  if (!controls) {
    throw new Error("useShortcutsDialog must be used inside ShortcutsProvider")
  }
  return controls
}
