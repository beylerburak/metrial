import { ExternalLinkIcon, FolderOpenIcon } from "lucide-react"
import { Link } from "react-router"

import { CopyButton } from "@/components/shared/copy-button"
import { MetadataSection } from "@/components/shared/metadata-grid"
import { inlineLinkClass } from "@/components/shared/page"
import { filesMessages } from "@/features/files"
import { useRecordPath } from "../hooks/use-record-path"
import { useLocalizedPath, useMessages } from "@/i18n"

import { useFormatters } from "@/lib/use-formatters"

import { useSiteUrl } from "../hooks/use-site-url"
import { subscriptionsMessages } from "../messages"
import type { SubscriptionDetail } from "../types"

/** Overview group: where the site is served, where its files live, the file manager, the term. */
export function SubscriptionHosting({
  subscription,
}: {
  subscription: SubscriptionDetail
}) {
  const { detail, own } = useMessages(subscriptionsMessages)
  const { hosting, summary } = detail
  const { formatDate, formatDay } = useFormatters()
  const files = useMessages(filesMessages)
  const localize = useLocalizedPath()
  const recordPath = useRecordPath()
  const url = useSiteUrl(subscription.id, subscription.address)

  return (
    <MetadataSection
      title={hosting.title}
      items={[
        {
          label: hosting.webAddress,
          value: url ? (
            <a
              href={url}
              target="_blank"
              rel="noopener noreferrer"
              className={`${inlineLinkClass} inline-flex items-center gap-1 break-all`}
            >
              {url}
              <ExternalLinkIcon
                strokeWidth={1.5}
                className="size-3.5 shrink-0"
              />
            </a>
          ) : (
            own.noDomain
          ),
        },
        {
          label: hosting.docroot,
          value: (
            <span className="inline-flex max-w-full items-center gap-1">
              <span className="break-all tabular-nums">
                {subscription.docroot}
              </span>
              <CopyButton
                value={subscription.docroot}
                label={hosting.copy}
                copiedLabel={hosting.copied}
                size="icon-2xs"
              />
            </span>
          ),
        },
        {
          label: files.title,
          value: (
            <Link
              to={localize(
                `${recordPath(subscription.id)}/files?path=httpdocs`
              )}
              className={`${inlineLinkClass} inline-flex items-center gap-1`}
            >
              <FolderOpenIcon strokeWidth={1.5} className="size-3.5" />
              {files.card.open}
            </Link>
          ),
        },
        // Own projects without an end run on no term.
        ...(subscription.customer_id !== null || subscription.ends_at
          ? [
              {
                label: summary.started,
                value: formatDay(subscription.starts_at),
              },
            ]
          : []),
        { label: summary.opened, value: formatDate(subscription.created_at) },
      ]}
    />
  )
}
