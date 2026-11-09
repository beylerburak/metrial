import {
  createContext,
  useCallback,
  useContext,
  useMemo,
  useState,
  type ReactNode,
} from "react"

import { CommandMenu } from "../components/command-menu"
import { useModKeyHotkey } from "../hooks/use-hotkey"

type CommandMenuControls = { open: () => void }

const CommandMenuContext = createContext<CommandMenuControls | null>(null)

/** Owns the ⌘K command menu so the header search, help menu and hotkey share one instance. */
export function CommandMenuProvider({ children }: { children: ReactNode }) {
  const [isOpen, setOpen] = useState(false)
  const toggle = useCallback(() => setOpen((value) => !value), [])
  useModKeyHotkey("k", toggle)
  const controls = useMemo(() => ({ open: () => setOpen(true) }), [])

  return (
    <CommandMenuContext.Provider value={controls}>
      {children}
      <CommandMenu open={isOpen} onOpenChange={setOpen} />
    </CommandMenuContext.Provider>
  )
}

export function useCommandMenu(): CommandMenuControls {
  const controls = useContext(CommandMenuContext)
  if (!controls) {
    throw new Error("useCommandMenu must be used inside CommandMenuProvider")
  }
  return controls
}
