import { createContext } from "react"

/** Id of the hovered node, so its edges can light up and the others dim. */
export const FlowHoverContext = createContext<{
  hovered: string | null
  setHovered: (id: string | null) => void
}>({ hovered: null, setHovered: () => {} })
