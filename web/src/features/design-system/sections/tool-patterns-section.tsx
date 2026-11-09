import { useState } from "react"
import { ClockIcon, PlusIcon } from "lucide-react"

import { CheckboxOption } from "@/components/shared/checkbox-option"
import { CopyButton } from "@/components/shared/copy-button"
import {
  DashboardBackdrop,
  DashboardTile,
  TileToggle,
} from "@/components/shared/dashboard-tile"
import { EmptyState } from "@/components/shared/empty-state"
import {
  CommandChip,
  PaneBar,
  PaneBody,
  PaneEmpty,
  PaneFooter,
  PaneGroup,
  PaneRow,
  ToolPanes,
} from "@/components/shared/tool-panes"
import { Button } from "@/components/ui/button"

import { GallerySection } from "./gallery-section"

/** Patterns added for the subscription tabs (empty hero, dashboard tiles, playground panes). */
export function ToolPatternsSection() {
  const [scale, setScale] = useState<"linear" | "log">("linear")
  const [checked, setChecked] = useState(true)
  return (
    <GallerySection id="tool-patterns" title="Tool patterns">
      <div id="ds-empty-state-actions">
        <EmptyState
          icon={<ClockIcon />}
          title="No cron jobs yet"
          description="Create and manage scheduled tasks that run as the site user."
          action={
            <>
              <Button size="sm">
                <PlusIcon />
                Add cron job
              </Button>
              <Button size="sm" variant="outline">
                Learn more
              </Button>
            </>
          }
        />
      </div>
      <div id="ds-dashboard-tiles">
        <DashboardBackdrop className="grid gap-2 md:grid-cols-3">
          <DashboardTile
            label="Total requests"
            value="123"
            actions={
              <TileToggle
                label="Scale"
                value={scale}
                onChange={setScale}
                options={[
                  { value: "linear", label: "Linear" },
                  { value: "log", label: "Log" },
                ]}
              />
            }
          />
          <DashboardTile label="Success rate" value="96.7%" />
          <DashboardTile label="Average latency" value="5.8" hint="ms" />
        </DashboardBackdrop>
      </div>
      <div id="ds-checkbox-option" className="flex max-w-lg flex-col gap-4">
        <CheckboxOption
          checked={checked}
          onCheckedChange={setChecked}
          title="Push"
          description="Occurs when commits are pushed to the deploy branch."
        />
        <CheckboxOption
          checked={false}
          onCheckedChange={() => undefined}
          disabled
          title="Tag"
          description="Disabled option."
        />
      </div>
      <div id="ds-tool-panes">
        <ToolPanes
          height="h-[420px]"
          left={
            <>
              <PaneBar title="Request" />
              <PaneBody className="px-3 py-2">
                <PaneRow label="voice_id">abc</PaneRow>
                <PaneRow label="language_code" muted>
                  <span className="text-xm text-subtle">string</span>
                </PaneRow>
                <PaneGroup title="Settings">
                  <PaneRow label="stability" muted />
                </PaneGroup>
              </PaneBody>
              <PaneFooter>
                <Button size="sm">Run request</Button>
              </PaneFooter>
            </>
          }
        >
          <PaneBar title="Request code">
            <CommandChip
              className="w-72"
              action={
                <CopyButton
                  value="metrial subscription list"
                  label="Copy"
                  copiedLabel="Copied"
                  size="icon-3xs"
                />
              }
            >
              metrial subscription list
            </CommandChip>
          </PaneBar>
          <PaneEmpty>Run the request to see the response here.</PaneEmpty>
        </ToolPanes>
      </div>
    </GallerySection>
  )
}
