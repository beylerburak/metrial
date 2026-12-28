import type { LucideIcon } from "lucide-react"
import {
  BookOpenIcon,
  GlobeIcon,
  LanguagesIcon,
  LayoutGridIcon,
  MoonIcon,
  SunIcon,
  UserRoundIcon,
} from "lucide-react"
import { useState } from "react"
import { useLocation, useNavigate } from "react-router"

import { useTheme } from "@/app/theme-provider"
import { Command, CommandDialog } from "@/components/ui/command"
import { Spinner } from "@/components/ui/spinner"
import {
  LOCALE_LABELS,
  LOCALES,
  stripLocale,
  useLocale,
  useLocalizedPath,
  useMessages,
  type RecordTerm,
} from "@/i18n"

import { useIsAdmin, useIsOperator, useRole } from "@/features/auth"
import { usePanelView } from "@/features/panel-view"
import { usePlans } from "@/features/plans"
import { useRecordPath, useTermOf } from "@/features/subscriptions"
import { mainNavigationFor } from "../config/navigation"
import { quickActions } from "../config/quick-actions"
import { settingsPages } from "../config/settings-pages"
import { useRecentItems, type RecentItem } from "../hooks/use-recent-items"
import { useSearch } from "../hooks/use-search"
import { useSwitchLocale } from "../hooks/use-switch-locale"
import { workspaceMessages } from "../messages"
import type { SearchHit } from "../types"
import {
  PaletteEmpty,
  PaletteGroup,
  PaletteInput,
  PaletteItem,
  PaletteList,
} from "./command-menu/palette"
import { RecentVisitRecorder } from "./command-menu/recent-visit-recorder"

type CommandMenuProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** One palette row; `value` is cmdk's unique id for it. */
type Entry = {
  value: string
  icon: LucideIcon
  title: string
  subtitle?: string | null
  hint: string
  onSelect: () => void
}

type Section = { key: string; heading: string; entries: Entry[] }

const KIND_ICONS = {
  subscription: LayoutGridIcon,
  customer: UserRoundIcon,
  domain: GlobeIcon,
} as const

function hitPath(
  hit: Pick<SearchHit, "kind" | "id" | "subscription_id">,
  recordPath: (id: number) => string
) {
  switch (hit.kind) {
    case "customer":
      return `/customers/${hit.id}`
    case "domain":
      return hit.subscription_id === null
        ? "/"
        : `${recordPath(hit.subscription_id)}?tab=domains`
    default:
      return recordPath(hit.id)
  }
}

/** List pages whose search box placeholder names what they hold. */
const PLACEHOLDER_PAGES = {
  "/projects": "projects",
  "/subscriptions": "subscriptions",
  "/customers": "customers",
  "/plans": "plans",
} as const

export function CommandMenu({ open, onOpenChange }: CommandMenuProps) {
  const [term, setTerm] = useState("")
  const { search } = useMessages(workspaceMessages)

  function handleOpenChange(next: boolean) {
    onOpenChange(next)
    if (!next) setTerm("")
  }

  return (
    <>
      <RecentVisitRecorder />
      <CommandDialog
        open={open}
        onOpenChange={handleOpenChange}
        title={search.title}
        description={search.description}
      >
        <CommandMenuBody
          term={term}
          onTermChange={setTerm}
          close={() => handleOpenChange(false)}
        />
      </CommandDialog>
    </>
  )
}

function CommandMenuBody({
  term,
  onTermChange,
  close,
}: {
  term: string
  onTermChange: (term: string) => void
  close: () => void
}) {
  const navigate = useNavigate()
  const { pathname } = useLocation()
  const localize = useLocalizedPath()
  const locale = useLocale()
  const switchLocale = useSwitchLocale()
  const { theme, setTheme } = useTheme()
  const { nav, search, quick, quickHints } = useMessages(workspaceMessages)
  const role = useRole()
  const isAdmin = useIsAdmin()
  const isOperator = useIsOperator()
  const { view } = usePanelView()
  const recordPath = useRecordPath()
  const termOf = useTermOf()
  const results = useSearch(term)
  const plans = usePlans({ enabled: isOperator })
  const recentItems = useRecentItems()

  const query = term.trim().toLocaleLowerCase(locale)
  const matches = (...texts: (string | null | undefined)[]) =>
    !query ||
    texts.some((text) => text?.toLocaleLowerCase(locale).includes(query))
  const searching = results.isFetching && query.length > 0

  function run(action: () => void) {
    close()
    action()
  }
  const go = (path: string) => run(() => navigate(localize(path)))

  const pageKey =
    PLACEHOLDER_PAGES[stripLocale(pathname) as keyof typeof PLACEHOLDER_PAGES]
  const placeholder = pageKey
    ? search.placeholders[pageKey]
    : search.placeholder

  const actions: Entry[] = role
    ? quickActions
        .filter(
          (action) =>
            action.roles.includes(role) &&
            (!action.view || action.view === view)
        )
        .map((action) => ({
          value: `action:${action.key}`,
          icon: action.icon,
          title: quick[action.key],
          subtitle: quickHints[action.key],
          hint: search.open,
          onSelect: () => go(action.path),
        }))
    : []

  const recent = recentItems.filter(
    (item) =>
      (isOperator || item.kind !== "customer") &&
      matches(item.label, item.detail)
  )
  const isRecent = (hit: SearchHit) =>
    recent.some((item) => item.kind === hit.kind && item.id === hit.id)
  const hits = query
    ? (results.data ?? []).filter(
        (hit) => (isOperator || hit.kind !== "customer") && !isRecent(hit)
      )
    : []
  const hitEntries = (kind: SearchHit["kind"], term?: RecordTerm): Entry[] =>
    hits
      .filter((hit) => hit.kind === kind && (!term || termOf(hit.id) === term))
      .map((hit) => ({
        value: `${hit.kind}:${hit.id}`,
        icon: KIND_ICONS[kind],
        title: hit.label,
        subtitle: hit.detail,
        hint: search.open,
        onSelect: () => go(hitPath(hit, recordPath)),
      }))

  const planEntries: Entry[] = query
    ? (plans.data ?? [])
        .filter((plan) => matches(plan.name))
        .map((plan) => ({
          value: `plan:${plan.id}`,
          icon: BookOpenIcon,
          title: plan.name,
          subtitle: `PHP ${plan.php_version}`,
          hint: search.open,
          onSelect: () => go("/plans"),
        }))
    : []

  function recentEntry(item: RecentItem): Entry {
    return {
      value: `recent:${item.kind}:${item.id}`,
      icon: KIND_ICONS[item.kind],
      title: item.label,
      subtitle: item.detail,
      hint: search.open,
      onSelect: () =>
        go(hitPath({ ...item, subscription_id: null }, recordPath)),
    }
  }

  const pages: Entry[] = [
    ...mainNavigationFor(role, view).map((item) => ({
      value: `page:${item.path}`,
      icon: item.icon,
      title: nav[item.key],
      subtitle: search.goTo,
      hint: search.goTo,
      onSelect: () => go(item.path),
    })),
    ...(isAdmin ? settingsPages : []).map((page) => ({
      value: `page:${page.path}`,
      icon: page.icon,
      title: search.settingsPages[page.key],
      subtitle: nav.settings,
      hint: search.goTo,
      onSelect: () => go(page.path),
    })),
  ]

  // Theme and language are found by typing; the empty palette stays about the panel's data.
  const preferences: Entry[] = query
    ? [
        {
          value: "preference:theme",
          icon: theme === "dark" ? SunIcon : MoonIcon,
          title: search.toggleTheme,
          subtitle: search.toggleThemeHint,
          hint: search.open,
          onSelect: () =>
            run(() => setTheme(theme === "dark" ? "light" : "dark")),
        },
        ...LOCALES.filter((l) => l !== locale).map((l) => ({
          value: `preference:locale:${l}`,
          icon: LanguagesIcon,
          title: search.switchLanguage(LOCALE_LABELS[l]),
          subtitle: search.switchLanguageHint,
          hint: search.open,
          onSelect: () => run(() => switchLocale(l)),
        })),
      ]
    : []

  const sections: Section[] = [
    {
      key: "actions",
      heading: search.quickActions,
      entries: actions.filter((e) => matches(e.title, e.subtitle)),
    },
    {
      key: "recent",
      heading: search.recent,
      entries: recent.map(recentEntry),
    },
    {
      key: "projects",
      heading: search.kinds.project,
      entries: hitEntries("subscription", "project"),
    },
    {
      key: "subscriptions",
      heading: search.kinds.subscription,
      entries: hitEntries("subscription", "subscription"),
    },
    {
      key: "customers",
      heading: search.kinds.customer,
      entries: hitEntries("customer"),
    },
    {
      key: "domains",
      heading: search.kinds.domain,
      entries: hitEntries("domain"),
    },
    { key: "plans", heading: search.kinds.plan, entries: planEntries },
    {
      key: "pages",
      heading: search.pages,
      entries: pages.filter((e) => matches(e.title)),
    },
    {
      key: "preferences",
      heading: search.preferences,
      entries: preferences.filter((e) => matches(e.title, e.subtitle)),
    },
  ].filter((section) => section.entries.length > 0)

  return (
    // Filtering is ours (substring, locale-aware); server hits arrive already matched.
    <Command
      loop
      shouldFilter={false}
      className="flex min-h-0 flex-col rounded-none bg-transparent text-foreground"
    >
      <PaletteInput
        placeholder={placeholder}
        value={term}
        onValueChange={onTermChange}
        aria-label={placeholder}
      />
      <PaletteList>
        <PaletteEmpty>
          {searching ? (
            <span className="inline-flex items-center gap-2">
              <Spinner /> {search.searching}
            </span>
          ) : (
            search.empty
          )}
        </PaletteEmpty>
        {sections.map((section) => (
          <PaletteGroup key={section.key} heading={section.heading}>
            {section.entries.map(({ value, ...entry }) => (
              <PaletteItem key={value} value={value} {...entry} />
            ))}
          </PaletteGroup>
        ))}
      </PaletteList>
    </Command>
  )
}
