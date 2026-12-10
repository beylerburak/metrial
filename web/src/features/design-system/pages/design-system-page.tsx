import { Page } from "@/components/shared/page"

import { ControlsSection } from "../sections/controls-section"
import { DashboardSection } from "../sections/dashboard-section"
import { DataViewSection } from "../sections/data-view-section"
import { FlowMapSection } from "../sections/flow-map-section"
import { OverlaysSection } from "../sections/overlays-section"
import { PatternsSection } from "../sections/patterns-section"
import { ToolPatternsSection } from "../sections/tool-patterns-section"

/**
 * Developer-facing gallery of every primitive and shared pattern (docs/ui.md). Not linked from
 * the sidebar; open /design-system. Screenshot scripts shoot each `#ds-*` block in both themes.
 * Not translated on purpose: it is a reference sheet for developers, not a product page.
 */
export function DesignSystemPage() {
  return (
    <Page
      title="Design system"
      description="Every primitive and shared pattern. See docs/ui.md."
    >
      <div className="divide-y divide-gray-alpha-150">
        <ControlsSection />
        <OverlaysSection />
        <PatternsSection />
        <DashboardSection />
        <DataViewSection />
        <ToolPatternsSection />
        <FlowMapSection />
      </div>
    </Page>
  )
}
