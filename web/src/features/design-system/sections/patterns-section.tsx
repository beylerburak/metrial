import {
  CodeXmlIcon,
  DatabaseIcon,
  BellRingIcon,
  KeyRoundIcon,
  SendIcon,
  SlidersHorizontalIcon,
  PlusIcon,
  TriangleAlertIcon,
} from "lucide-react"

import { Callout } from "@/components/shared/callout"
import { EmptyState } from "@/components/shared/empty-state"
import { FilterChip } from "@/components/shared/data-view"
import { LinkRow } from "@/components/shared/link-row"
import { InfoRow } from "@/components/shared/info-section"
import { PageFootnote, inlineLinkClass } from "@/components/shared/page"
import { SectionCard } from "@/components/shared/section-card"
import { SettingsRow, SettingsRows } from "@/components/shared/settings-rows"
import { SummaryStrip } from "@/components/shared/summary-strip"
import { Button } from "@/components/ui/button"
import { Switch } from "@/components/ui/switch"

import { GallerySection } from "./gallery-section"

export function PatternsSection() {
  return (
    <GallerySection id="patterns" title="Page patterns">
      <div id="ds-callout" className="stack gap-3">
        <Callout
          icon={CodeXmlIcon}
          lead="Let your coding agent set this up."
          action={
            <Button variant="outline" size="sm">
              Copy prompt
            </Button>
          }
        >
          One prompt signs you in, creates a key, and adds the SDK to your
          project.
        </Callout>
        <Callout
          icon={TriangleAlertIcon}
          variant="caution"
          lead="Certificate expires in 5 days."
        >
          Renewal failed twice; check the DNS records.
        </Callout>
        <Callout
          icon={TriangleAlertIcon}
          variant="warning"
          lead="Backup failed."
        >
          The storage target is unreachable.
        </Callout>
        <Callout icon={KeyRoundIcon} size="xs" lead="Small callout.">
          For dense places (inside dialogs or peeks).
        </Callout>
      </div>

      <div id="ds-empty-state-action">
        <EmptyState
          icon={<BellRingIcon />}
          title="No channels yet"
          description="Send panel alerts to email, webhooks or Telegram."
          action={
            <Button size="sm">
              <PlusIcon />
              Add channel
            </Button>
          }
        />
      </div>

      <div id="ds-link-row" className="grid gap-x-8 gap-y-1 lg:grid-cols-2">
        <LinkRow
          to="/design-system#ds-link-row"
          icon={SlidersHorizontalIcon}
          title="General"
          description="Public URL and Let's Encrypt contact"
        />
        <LinkRow
          to="/design-system#ds-link-row"
          icon={SendIcon}
          title="Outgoing email"
          description="SMTP account for invites and notifications"
        />
      </div>

      <div id="ds-filter-chip" className="flex flex-wrap gap-2">
        <FilterChip label="Subscription" onClear={() => {}} clearLabel="Clear">
          {() => <p className="p-2 text-sm">Options…</p>}
        </FilterChip>
        <FilterChip
          label="Action"
          value="Created token"
          onClear={() => {}}
          clearLabel="Clear"
        >
          {() => <p className="p-2 text-sm">Options…</p>}
        </FilterChip>
      </div>

      <div id="ds-settings-rows">
        <SettingsRows>
          <SettingsRow title="E-Mail Address" description="admin@example.com" />
          <SettingsRow
            title="Given Name"
            description="Jane Doe"
            action={<Button variant="outline">Update Given Name</Button>}
          />
          <SettingsRow
            title="Share to Explore"
            description="Opt-in to allow certain creations to be shared publicly."
            action={<Button variant="outline">Manage Sharing</Button>}
          />
          <SettingsRow
            title="Two-factor authentication"
            description="Disabled"
            action={<Switch aria-label="Two-factor authentication" />}
          />
          <SettingsRow
            title="Delete account"
            description="Removes the account and everything in it."
            action={<Button variant="destructive">Delete Account</Button>}
          />
        </SettingsRows>
      </div>

      <div id="ds-sections" className="stack gap-8">
        <SectionCard
          title="Connection details"
          description="Replace <TOKEN> with the token shown once when you create one."
        >
          <InfoRow label="Endpoint">
            <code className="font-mono text-sm">
              https://panel.example.com/mcp
            </code>
          </InfoRow>
          <InfoRow label="System user">m42</InfoRow>
        </SectionCard>
        <SummaryStrip
          items={[
            { label: "Customer", value: "Ayşe Yılmaz" },
            { label: "Plan", value: "Starter" },
            { label: "PHP", value: "8.3" },
            { label: "Disk", value: "1.2 GB of 5 GB" },
          ]}
        />
        <EmptyState
          icon={DatabaseIcon}
          title="No databases yet."
          description="Create one to get a user and password for your app."
          action={
            <Button variant="outline" size="sm">
              New database
            </Button>
          }
        />
        <PageFootnote>
          User API keys are assigned to your <strong>user account</strong>.
          Please head to the{" "}
          <a href="#ds-patterns" className={inlineLinkClass}>
            Service Accounts settings
          </a>{" "}
          to manage them.
        </PageFootnote>
      </div>
    </GallerySection>
  )
}
