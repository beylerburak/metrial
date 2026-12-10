import { createContext } from "react"

/**
 * Id of the hovered node (its edges light up and the others dim) and of the selected
 * node (its edges stay lit; nothing dims for a selection).
 */
export const FlowHoverContext = createContext<{
  hovered: string | null
  setHovered: (id: string | null) => void
  selected: string | null
}>({ hovered: null, setHovered: () => {}, selected: null })
