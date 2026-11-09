import { LinkRow } from "@/components/shared/link-row"
import { Page } from "@/components/shared/page"
import { useLocalizedPath, useMessages } from "@/i18n"

import { hubGroups } from "../config/hub"
import { settingsMessages } from "../messages"

/**
 * Tools & Settings hub, a settings landing: groups of link rows (icon tile, title,
 * one-line description, chevron), no forms (docs/ui.md).
 */
export function SettingsPage() {
  const t = useMessages(settingsMessages).hub
  const localize = useLocalizedPath()

  return (
    <Page title={t.title} description={t.description}>
      {hubGroups.map((group) => (
        <section
          key={group.key}
          aria-labelledby={`hub-${group.key}`}
          className="flex flex-col gap-2"
        >
          <h2
            id={`hub-${group.key}`}
            className="text-sm font-medium text-secondary"
          >
            {t.groups[group.key]}
          </h2>
          <ul className="m-0 grid list-none grid-cols-1 gap-x-8 gap-y-1 p-0 lg:grid-cols-2">
            {group.entries.map((entry) => {
              const text = t.entries[entry.key]
              return (
                <li key={entry.key}>
                  <LinkRow
                    to={localize(entry.path)}
                    icon={entry.icon}
                    title={text.title}
                    description={text.description}
                  />
                </li>
              )
            })}
          </ul>
        </section>
      ))}
    </Page>
  )
}
