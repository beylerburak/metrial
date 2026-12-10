import { AppLogsPeek, RuntimePeeks, useApps } from "@/features/apps"
import { StackPeek, useStacks } from "@/features/stacks"

import type { InspectorPanel } from "./node-actions"

export type PeekState = {
  panel: InspectorPanel
  open: boolean
  /** Bumped on every open: remounts the runtime form from the saved values. */
  generation: number
}

type Props = {
  subscriptionId: number
  home: string
  state: PeekState
  onClose: () => void
}

function AppPanel({ subscriptionId, home, state, onClose }: Props) {
  const apps = useApps(subscriptionId)
  const { panel, open, generation } = state
  if (panel.kind === "stack") return null
  const app = apps.data?.find((a) => a.domain_id === panel.domainId)
  if (!app) return null
  if (panel.kind === "process-logs") {
    return (
      <AppLogsPeek
        app={app}
        process={panel.name}
        open={open}
        onOpenChange={(next) => (next ? null : onClose())}
      />
    )
  }
  return (
    <RuntimePeeks
      app={app}
      home={home}
      generation={generation}
      panel={open ? panel.kind : null}
      onClose={onClose}
    />
  )
}

function StackPanel({ subscriptionId, state, onClose }: Props) {
  const stacks = useStacks(subscriptionId)
  const { panel, open } = state
  if (panel.kind !== "stack") return null
  const stack = stacks.data?.find((s) => s.id === panel.id)
  if (!stack) return null
  return (
    <StackPeek
      stack={stack}
      open={open}
      onOpenChange={(next) => (next ? null : onClose())}
    />
  )
}

/**
 * The peeks the inspector's actions open (runtime, logs, stack). They live next to the map,
 * not inside the inspector, so they survive the inspector moving between the peek and the
 * full-screen aside; Radix stacks them above whichever is open.
 */
export function InspectorPeeks(props: Props) {
  return props.state.panel.kind === "stack" ? (
    <StackPanel {...props} />
  ) : (
    <AppPanel {...props} />
  )
}
