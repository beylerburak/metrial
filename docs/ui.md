# UI conventions

metrial's web UI (`web/`) is built from one design system: shared tokens, a fixed set of
primitives, one app shell and a handful of page patterns. `web/src/components/ui/` and
`web/src/components/shared/` implement it; features compose those and never style their own
buttons, inputs, menus or tables.

Nothing that distracts: no library credits, "powered by" lines, decorative links or badges in the
UI. Credits that a licence asks for belong in the repository (README, `LICENSE`), not on screen.

Live gallery: **`/design-system`** (admin, not in the sidebar) renders every primitive and pattern
in both themes. Check it before building something new, and add new shared patterns to it.

## Tokens

Defined in `web/src/index.css` (semantic layer, type, radius, shadows, utilities) and
`web/src/styles/scales.css` (colour scales; generated, never edit by hand).

Root font size is **16px** (Tailwind sizes are their usual pixel values). Fonts are self-hosted so the panel works offline (`src/assets/fonts`,
`styles/fonts.css`; Google Fonts' variable builds, latin + latin-ext for Turkish; OFL):

- **Inter** (`font-sans`, wght 100–900, optical size follows the font size): all UI text.
- **Geist Mono** (`font-mono`): only real code: file editor, terminal, logs and `<pre>`
  output, commands, SQL, cron expressions, DNS record values, env/directive editors, keys and
  certificates. No Menlo or system monospace anywhere.
- Short identifiers (system users like `m10`, ports, hosts, IPs, paths, versions, IDs) use the
  UI font with `tabular-nums` (`MutedCell mono`); `MutedCell code` is the code-font variant.

### Colour

| Token | Light | Dark | Use |
|---|---|---|---|
| `background` | white | `hsl(240 3% 6%)` | page, controls |
| `background-alt` | `hsl(0 0% 99%)` | – | alternate surface |
| `foreground` | `hsl(240 3% 6%)` | white | text, primary button, focus ring |
| `secondary` | `darken-500` (#00000087) | `lighten-600` | **muted text** (`text-secondary`); not a surface |
| `subtle` | `darken-450` | `lighten-500` | placeholders, disabled text, chevrons |
| `muted` | `darken-100` | `lighten-100` | faint surface |
| `accent` | `gray-100` | `hsl(215 27.9% 16.9%)` | shadcn-compatible menu highlight |
| `primary` | `gray-900` | `hsl(210 20% 98%)` | rarely used; buttons use `foreground` |
| `popover` | white | `hsl(240 3% 9%)` | menus, selects, pickers, popovers: opaque, one step above the page |
| `menu-highlight` | `darken-100` | `lighten-200` | the current row in every menu, select and picker |
| `border` | `gray-alpha-150` | `gray-alpha-150` | default border colour (`border`) |
| `error` | `#dd4949` | `#dd4949` | error text (`text-error`), destructive button text |
| `destructive` | `hsl(0 84% 60%)` | `hsl(0 63% 31%)` | destructive **surfaces** only; text uses `text-error` |

Scales (all steps 50, 75, 100, 150 … 900, 925, 950):

- `gray-*`: solid neutral scale; **flips in dark** (`gray-50` is the lightest in light, the darkest
  in dark), so `bg-gray-50`, `bg-gray-75`, `text-gray-950` work in both themes.
- `darken-*` / `lighten-*`: black / white alpha overlays.
- `gray-alpha-*`: `darken-*` in light, `lighten-*` in dark. The workhorse for hover/active
  surfaces and borders: `hover:bg-gray-alpha-100`, `border-gray-alpha-200`.
- Hue scales `red`, `amber`, `green`, `blue`, `purple` (and the other Tailwind hues) flip in dark
  too, so pairs like `bg-red-100 text-red-950` stay readable in both themes.

Aliases: `muted-foreground` = `secondary`; `chart-1…5` = chart primary,
success, error, purple, unknown strokes; `status-good|warning|critical`.

Chart tokens: `chart-{primary,success,error,unknown}-{fill,stroke}`. Sidebar tokens:
`sidebar-{background,foreground,primary,accent,border,ring}` (shadcn names; the shell uses
`bg-gray-50`). Toast tokens: `--toast-*` (see Toast).

### Type

| Class | Size / line height | Use |
|---|---|---|
| `text-2xs` | 10 / 16 | tiny badges |
| `text-xs` | 12 / 16 | table headers, tooltips, small badges |
| `text-xm` | 13 / 20 | `xs`/`sm` buttons, small menus; muted second line of two-line rows (13/18) |
| `text-sm` | 14 / 20 | **body**: almost everything |
| `text-md` | 16 / 24 | section and setting titles (`font-medium`) |
| `text-lg` | 18 / 26 | dialog titles (`font-semibold`) |
| `text-2xl` | 24 / 30 | page title (`font-normal`) |

Weights: 400 body, 500 labels/buttons/titles, 600 dialog titles and callout leads.

### Radius

Radii are literal: **10px** (`rounded-[10px]`: md controls, nav items, menus),
**8px** (`rounded-lg`: sm/xs controls, menu items), **6px** (`rounded-md`: 2xs/3xs controls,
checkbox), **12px** (`rounded-xl`: lg controls, callouts, bordered containers), **24px**
(`rounded-3xl`: dialogs) and `rounded-full` (switch, badges, avatar). Concentric rule: a surface
inside another is smaller by the padding between them (a segment in a 10px track with 4px
padding is `rounded-[7px]`). Aliases: `rounded-item` 8px,
`rounded-control` 10px, `rounded-card-inner` 10px, `rounded-card-outer` 12px.

### Shadows

`shadow-natural-xs` (raised tile), `shadow-natural-md` (dialog), `shadow-popover-sm` (menus,
selects, popovers; in dark a hairline draws the edge), `shadow-lg` (switch thumb, sheet), `shadow-xs`.

### Utilities

`stack` (flex column), `hstack` (flex row), `center` (flex column centred), `overlay`
(absolute inset-0, inherits radius), `no-scrollbar`, `scroll-fade-y` (scroll-driven fade: an edge
fades only when there is content beyond it; the sidebar nav uses it), `focus-ring` (keyboard-only ring: 2px background gap + 1.5px foreground ring; every
interactive primitive uses it), `focus-within-ring`.

## Primitives (`web/src/components/ui/`)

Every interactive primitive uses
`focus-ring`. Sizes share one ladder across Button, Input, Select, Menu:

| Size | Height | Padding | Radius | Text |
|---|---|---|---|---|
| `3xs` | 20 | `px-1.5` | `rounded-md` | `text-2xs` |
| `2xs` | 24 | `px-1.5` | `rounded-md` | `text-xs` |
| `xs` | 28 | `px-2` | `rounded-lg` | `text-xm` |
| `sm` | 32 | `px-2.5` | `rounded-lg` (Button: `rounded-[0.6rem]`) | `text-xm` |
| `md` (= `default`) | 36 | `px-3` | `rounded-[10px]` | `text-sm` |
| `lg` | 40 | `px-4` | `rounded-xl` | `text-sm` |

### Button

`variant`:

| Variant | Look | Use |
|---|---|---|
| `primary` (= `default`) | `bg-foreground text-background`, hover `gray-800`, active/open `gray-700`, disabled `gray-400` | the one main action of a view |
| `outline` | `bg-background border-gray-alpha-200`, hover `bg-gray-alpha-50 border-gray-alpha-300` | secondary actions, settings-row actions, header buttons |
| `secondary` | `bg-gray-alpha-100`, hover `gray-alpha-150` | soft action |
| `ghost` | transparent, hover `gray-alpha-100`, open `gray-alpha-200` | icon buttons in rows and toolbars, `…` menus |
| `destructive` | `border-red-500 text-error`, hover `bg-red-500/10` | delete/revoke |
| `link` | text only, no padding | inline actions |
| `overlay` | `bg-black/60 text-white backdrop-blur-xs` | on images/media |

`size`: `3xs` `2xs` `xs` `sm` `md`/`default` `lg` (table above); square icon buttons `icon-3xs`
(20) `icon-2xs` (24) `icon-xs` (28) `icon-sm` (32) `icon` (36) `icon-lg` (40).
Icons: leading SVG children get fixed margins (e.g. `sm`: 18px icon, `ml-[-3px] mr-[5px]`;
`xs`: 14px, `-2px/4px`); mark a trailing icon with `data-icon="inline-end"`. `loading` shows a
spinner over transparent text and blocks clicks. Use lucide icons with `strokeWidth={1.5}`.

Where to use which size: **page-level actions are `md`** (the default; `h-9 px-3 rounded-[10px] text-sm`, 18px icon `-3px/6px`):
page header, section header, empty-state actions, dialog footers, side-peek footers, settings
rows, forms. `sm` (`h-8 px-2.5 rounded-[0.6rem]`, e.g. the top-bar Search/Help buttons) only for callout
actions, inline buttons inside peeks/panes/editors and table bulk actions. Toolbar chips
(Filters, Customize table) stay `h-6 text-xs rounded-lg`; row icon buttons `ghost` `icon`
(`h-9 w-9 rounded-[10px]`). Don't pass `size="xs"`/`sm`/`lg` to page actions.

### Badge

`variant`: `primary` (default; foreground fill), `default` (`bg-gray-100 text-gray-900`),
`secondary` (`bg-gray-alpha-100`), `outline` (`border-gray-alpha-200`), `destructive`
(`bg-red-100 text-red-950`), `success` (green), `warning` (amber), `info` (blue), `purple`.
`size`: `lg` (26) `md` (24, default) `sm` (20) `xs` (16). `interactive` adds hover states.
Status in tables: `sm` badges with a hue variant.

### Switch, Checkbox, RadioGroup

- Switch: `rounded-full`, checked `bg-foreground`, unchecked `bg-gray-alpha-200`, white thumb
  with `shadow-lg` that stretches while pressed. `size` `2xs` `xs` `sm` `md` (default, 20×36)
  `lg`. For settings that apply at once and the "Enabled" column of tables.
- Checkbox: `rounded-md border shadow`, checked `bg-gray-alpha-900 text-background`; `size`
  `md` (20, default) or `sm` (16). Supports `indeterminate`.
- RadioGroup: same visual language as Checkbox.

### Input, InputGroup, Textarea, Select

- Input: `border-gray-alpha-200 bg-transparent`, hover `border-gray-alpha-300`, focus border
  `foreground` + 0.5px ring, placeholder `text-subtle`. `size` `2xs`…`lg`, default `md` (36px).
- InputGroup: input with leading/trailing addons (icons, buttons, kbd) inside one bordered box.
- Textarea: `min-h-[60px] rounded-[10px] px-3 py-2 text-sm`, same borders.
- Select: trigger like an outline button (`variant` `outline`/`ghost`, `size` `2xs`…`lg`,
  chevron 16px at 50%); content `bg-popover shadow-popover-sm p-1
  rounded-[10px]`, items `rounded-lg py-1.5 pl-2 pr-8`, check on the right. The list is as wide as the
  trigger (wider only when an option needs it).
- Combobox (`combobox.tsx`): a Select with a search field, for lists that grow: customers, plans,
  sites, domains, databases, time zones. `options: { value, label, hint? }[]`; the hint (e-mail,
  version) is muted and searched too, never glued to the label with a separator; `pinned` is a
  first option apart from the list ("None", "All"). Search ignores case and accents. Typing on the
  closed control opens it with that letter.
- DatePicker (`date-picker.tsx`) for every date, never `<input type="date">`. Value and form data
  are `YYYY-MM-DD`, shown like dates elsewhere (`formatDay`). Type it (`30.12.2027`, `30.12`, "30
  Dec 2027") or pick it in the Calendar under it; `min`/`max`; Clear shows when it is not
  `required`. Text that is not a date blocks the submit with a message.
- Calendar (`calendar.tsx`): weeks from Monday, the title switches to the months of the year,
  today has a border, the selected day is `bg-foreground`; arrows, Home/End, Page Up/Down.
- A new custom control puts its value in the form with `FormValue` (`form-value.tsx`).
- SegmentedControl (`shared/segmented-control.tsx`): the `muted-pill` look: track
  `bg-gray-75 rounded-[10px] h-9 p-1`, segments `rounded-[7px] px-3`, active `bg-background`
  with a border. `size` `md` or `sm` (32).

### Tabs

A bar wider than its place scrolls sideways (never the page) and opens with the active tab in view.
The project and subscription page never scrolls its tabs: what does not fit is in a **More** menu at the
end of the row, and the open tab is always in the row (`hooks/use-fitting-items.ts`).

`TabsList variant`:

- `underlined` (page tabs, in `Page tabs`): `h-11 gap-1.5`, bottom line; trigger `text-sm
  font-medium text-secondary`, active `text-foreground` with a 1.5px `gray-alpha-800` underline;
  on ≥1024px the active trigger's icon+label sit in an outlined pill (`rounded-[10px] px-2.5
  py-1 border-gray-alpha-200`). 18px icon before the label; every page tab has one. Inactive tabs
  turn `text-foreground` on hover, with a faint `bg-gray-alpha-50` pill on ≥1024px. In `Page
  tabs` the list has no line of its own: the page header's border is the line (a second one
  doubled it).
- `pill` (active `bg-foreground text-background`), `muted-pill` (= SegmentedControl look),
  `secondary-pill` (active `bg-gray-alpha-100`): `h-9 p-1 rounded-[10px]`, triggers
  `rounded-[7px] px-3`. Inactive triggers: `hover:text-foreground hover:bg-gray-alpha-50`.
  Use `muted-pill` (segmented) where tabs sit above content inside a page; an optional count pill
  inside a trigger is `rounded-full bg-gray-alpha-100 px-1.5 text-2xs h-5`.
Aliases: `line` = `underlined`, `default` = `muted-pill`.

### Table

There is no `<table>` primitive: every list renders through `DataView` (see "DataView"
under Page patterns).

### Menus (DropdownMenu, ContextMenu)

Content `bg-popover shadow-popover-sm`; `size` on the Content (`2xs` …
`lg`, default `md`: `p-1 rounded-[10px] min-w-32`), items `px-2 py-1.5 text-sm rounded-lg`
highlighted `bg-menu-highlight`, icons 18px at `md`/`lg` (16px smaller) 8px before the label;
label `text-xm font-medium text-secondary`; separator `h-px bg-gray-75 -mx-1 my-1`; checkbox/radio indicators on the left; `variant="destructive"` items use
`text-error`; shortcuts `text-subtle`. Shared styles in `menu-styles.ts`.

### Dialog

Overlay `bg-gray-150/30 backdrop-blur-[2.5px]`; content `max-w-lg p-5 gap-5 sm:rounded-3xl
shadow-natural-md bg-background`; close × top-right (`right-5 top-5`, 70% opacity). Header
`space-y-1.5`, title `text-lg font-semibold leading-6 tracking-tight`, description `text-sm
text-secondary`; footer `flex-col-reverse sm:flex-row sm:justify-end gap-2.5` (Cancel outline,
then primary). `DialogFootnote`: grey band at the bottom (`bg-gray-50 border-t -m-5 p-5`).

### Sheet (side peek)

Same overlay and close button as Dialog; panel `bg-background shadow-lg border-l` from the
right, 600px wide for side peeks (`SidePeek`), 512px with `width="sm"`. Header (`px-6 pt-6`): a 44px bordered icon tile and the title (`text-lg font-medium`);
scrolling body `px-7 pt-4` (their `p-6` + `gap-4` + body `px-1`); footer on a top border
(`border-t p-4`, buttons top-aligned) with Cancel (outline md) and the primary action (`lg`). In the body, put a name field first (label, input `mt-1`), then
label-left / control-right rows (`flex justify-between`, select `w-[180px]`).

### Popover, Tooltip, Toast, Command

- Popover: `bg-popover shadow-popover-sm rounded-xl p-4`.
- Tooltip: `rounded-lg bg-foreground text-background text-xs font-medium px-[0.625em]
  py-[0.375em] max-w-xs`, 8px offset, 11×5 arrow, zoom-in 75% over 200ms.
- Toast (sonner): a glass toast: dark frosted surface (`--toast-surface`), 13px
  medium title, 12.5px description, a 16px status icon in the status colour (1.5 stroke;
  success check-circle green, info blue, warning triangle amber, error octagon red; never
  a dot), close × on hover, footer action buttons. Call `toast.success()`, `toast.error()`,
  `toast()` as before. Bottom-right; moves left while a side peek is open.
- Command (⌘K): borderless `h-11` search row, menu-style items and group headings, in a
  `rounded-3xl` dialog.

### Others

Kbd (`appearance` `bordered`/`plain`, `tone` `light`/`dark`: `h-5 px-1 border rounded-md
text-xs`), Avatar (`rounded-full border-2`, sizes 16/20/24/40), Skeleton (`animate-pulse
rounded-md bg-gray-alpha-100`), Progress, Separator (`bg-border`), Spinner, Alert, Card
(prefer Callout and sections).

## App shell (`web/src/features/workspace/`, `components/ui/sidebar.tsx`)

After a panel upgrade an open tab reloads itself on its next page change (`lib/use-fresh-build.ts`).

### Sidebar

- Fixed left column, `bg-gray-50 backdrop-blur-md border-r`, width `--app-sidebar-width`: **256px** open,
  **3.5625rem** collapsed (icon rail). The column carries `aria-expanded` and `group/sidebar`;
  labels and group titles fade (`opacity-0 → group-aria-expanded/sidebar:opacity-100`) and slide
  4px; rows shrink to a 32px icon square because their width is
  `calc(var(--app-sidebar-width) - 1.5625rem)`. Clicking the empty rail expands it
  (`cursor-e-resize`); ⌘B and the header toggle switch it; the state is kept in a cookie.
  The right edge is a drag handle: 208–416px (at most 40% of the window), kept in `localStorage`;
  dragging below 144px collapses to the rail, double-click restores 256px, arrow keys work too.
  Collapsed rows show their label in a tooltip. Below 768px the same content opens in a left
  sheet.
- Top row: header height, `px-3`, the logo mark (`LogoMark`, `components/brand`: a ruler whose notches
  leave an M; `public/favicon.svg` is the same shape on a tile) and the "Metrial" wordmark; the mark
  alone on the rail.
- Nav: `ul.stack gap-5 px-3`; group title `h2 text-sm font-medium ml-1.5 mb-1.5 text-secondary`
  (groups don't fold; on the rail the title takes no room); items `stack gap-1`.
- Item: `rounded-[10px] h-8 px-2 gap-2`, icon box `center h-8 min-w-5
  -mx-0.5` with a lucide icon `size={18} strokeWidth={1.5}`, label `text-sm font-medium
  truncate`, as wide as the row allows; inner row and label carry `text-secondary` themselves, so hover only
  tints the background (`bg-gray-alpha-100`); active `bg-gray-alpha-100 text-gray-950`.
- Hover controls (`SidebarHoverControl`, `data-sidebar-hover-control`): a 22px `+` button
  (`size-5.5 rounded-md`, 14px icon at 50% → 70%, hover `bg-gray-alpha-150`) at the item's right
  edge, shown only while its own row is hovered or has keyboard focus (always on touch). On
  Subscriptions, Customers and Plans it opens the page's create peek (`<list>?new=1`).
  `external: true` in `config/navigation.ts` gives an item the passive ↗ arrow instead.
- Bottom (`px-3 pt-1 pb-3`): the account row (initials in the icon box, name as label,
  `aria-haspopup="menu"`); its menu opens upward (theme, language, password, two-factor, sessions,
  sign out).
- Above it, for admins: the **star card** (`star-row.tsx`, `star-constellation.tsx`): Metrial's M as a
  constellation that misses one star. Under the pointer the last line draws itself and the star
  lights up; GitHub's mark sits in the text right before its name; opening GitHub completes it, and back on the tab it says thanks and goes away for good
  (per browser), as it does when closed. A plain star on the rail. The Help menu and Updates keep the
  link. No star count: the panel never contacts GitHub for it.
- No record counts next to items.
- **View switcher** (`view-switcher.tsx`, admins and staff): a two-segment switch with a sliding
  thumb under the logo; upright with icons only on the rail. Two choices never go in a menu. A
  tooltip says what each view shows (not on phones). See Information architecture.
- **Projects** (`project-nav.tsx`, `use-sidebar-projects.ts`): the projects themselves, under a
  group title with a `+`. Each row has a tinted `SiteMark` (so the rail stays readable) and at most
  one state icon: spinner while deploying, `error` for a failed deployment or a critical item,
  `status-warning` for a warning; suspended ones get the dashed mark. Hover swaps the state for a ↗ to
  the site. At most 8 rows, those opened last, always in name order so nothing jumps; "3 more
  projects" leads to the rest. Moving between projects keeps `?tab=`. The list polls every 3 s while something
  deploys, else every minute. Only in *My Projects*, and for customers, whose group is their
  subscriptions; the group title leads to all of them. *Manage* has a Subscriptions entry instead.
- Server settings (staff: logs, activity) sit in the footer above the account row, so the list above
  them can grow.
- Customers get their own short list (Subscriptions, Activity); see Information architecture.

### Header

- Sticky, `h-(--app-header-height)` (50px), `border-b`, inner `grid
  grid-cols-[1fr_minmax(0,auto)_1fr] gap-2 px-2.5 bg-background/90 backdrop-blur-[8px]`.
- Left: sidebar toggle (ghost 32×32 `rounded-[10px] text-secondary hover:text-gray-alpha-950`,
  panel-toggle glyph) and the breadcrumb: nav item (`text-sm font-medium text-secondary`, links
  to its page) › page title (`text-foreground`) with a 20px `text-subtle` chevron. `Page` sets
  the second crumb from its `title` (or `crumb`); `usePageCrumb()` from `@/lib/page-crumb` for
  pages without `Page`.
- Right: outline header buttons (`h-8 px-2.5 text-xm rounded-[0.6rem]`): for admins and staff
  the **status pill** first, then "Search ⌘K", "Help"; for admins a 32px outline bell with an 8px
  `#007AFF` unread dot.
- **Update button** (`workspace/components/update-button.tsx`): admins only, only while a newer
  version exists, left of the status pill and the same size: `CircleArrowUp` in the text colour +
  "Update 0.2.0", the icon alone below 1024px. Links to Tools & Settings › Updates.
- **Status pill** (`workspace/components/status-pill.tsx`): same height as Search/Help. A
  `CircleCheck` in `text-status-good` + "All good", or a `CircleAlert` in `text-status-warning`
  + "N issues" (warnings only), `text-error` when any item is critical: the icon carries the
  state, never a dot. Click opens a solid `bg-popover` popover (`w-96`, no blur) listing up to 8
  items (severity icon, kind text, muted domain; two-line rule) that link to
  the record's page with `?tab=<tab>`, "N more" and a footer link "Open Overview". Polled every 60 s
  (`useAttention`).

### Keyboard shortcuts

- Single-key shortcuts use `usePlainHotkey` (`web/src/hooks/use-plain-hotkey.ts`): it ignores
  the key while focus is in an input, textarea, select or contenteditable, with Ctrl/Meta/Alt
  held, and while a dialog, sheet or menu is open. Never bind a bare key any other way.
- `/` focuses the list search: the DataView search input carries `data-hotkey-search`; a page
  with its own search field adds the same attribute. `?` opens the shortcuts dialog (also in
  Help → Keyboard shortcuts), mounted once in the app shell. `1`–`9` switch the n-th visible
  project tab. `⌘K` and `⌘B` stay with the shell.
- A new shortcut is listed in `ShortcutsDialog` (en + tr in the workspace `messages.ts`); key
  caps use the shared `Shortcut` (`components/shared/shortcut.tsx`).

## Page patterns (`web/src/components/shared/`)

### Page (`page.tsx`)

The page frame:

- Shell gives 20px side padding (`px-5`) and the header offset.
- A top gap that grows with the viewport: 20px, up to 88px on wide screens.
- Header (`max-w-6xl mx-auto border-b mb-4`, `pb-4` above the border): title
  `text-2xl font-normal`, optional `badges` next to it, `description` (`text-sm text-secondary
  mt-1`, at most two lines), `actions` on the right, optional `tabs` row (page tabs sit on the
  header's bottom border).
- Content: `main max-w-6xl mx-auto pb-8` (`width="narrow"`: 720px for settings forms); children
  are stacked 32px apart.

```tsx
<Page
  title="API tokens"
  description="Tokens let an agent (MCP) or the remote CLI use the panel."
  actions={<>
    <Button variant="outline">Documentation</Button>
    <Button><PlusIcon />Create token</Button>
  </>}
  tabs={<Tabs value={tab}><TabsList variant="underlined">…</TabsList></Tabs>}
>
  <Callout … />
  <Table>…</Table>
  <PageFootnote>…</PageFootnote>
</Page>
```

- Header actions are default-size (`md`) buttons: outline for secondary actions, one primary
  with a leading `+` for create. Overflow in a `…`
  menu (`ghost`, `icon-sm`).
- No back links on new pages: the header breadcrumb (shell) links to the parent. `back` still
  renders above the title when needed.
- `PageFootnote` (`text-sm text-secondary`, `mt-5` after a table) and `inlineLinkClass` for links
  inside muted text (foreground, `underline decoration-gray-400 underline-offset-2`).

### Settings rows (`settings-rows.tsx`)

`SettingsRows` (rows divided by `divide-gray-100`, no outer
border) of `SettingsRow` (`py-4`, title `text-md font-medium`, current value or one-line
description `text-[13px] leading-[18px] text-secondary`, action on the right: one outline button at default size,
a `Switch`, or a few buttons). Use it for every "label + current value + change" screen
(Tools & Settings › General, Security, Mail server overview…). Editing opens a dialog
(`FormDialog`) or a side peek; the row shows the saved value.

### Link rows (`link-row.tsx`)

`LinkRow`: a row that opens another page (Tools & Settings hub): 36px bordered icon tile,
title `text-sm font-medium` over one muted line, chevron at the end; `h-16 rounded-xl` hover
surface `gray-alpha-50` that bleeds 8px past the content edge. Groups: a `text-sm font-medium
text-secondary` heading over a one- or two-column list.

### DataView (`data-view/`) — every list

**Rule: every list in the app renders through `DataView`.** No per-page tables. It is
A CSS-grid "grid table":

- **Sticky toolbar** (`sticky top-(--header-height) bg-background`): search box `h-10
  rounded-xl border`, hover `border-gray-alpha-400`, focus `border-foreground` + 0.5px ring, 20px
  `text-subtle` icon at `left-2.5`, input `pl-9 pr-10 text-sm font-medium`, full width. Under it
  (`my-2 flex gap-1`): filter chips on the left (`h-6 rounded-lg border px-[3px] text-xs
  font-medium`; a 16px circle with a 14px "+" that rotates into "×" when set; the label, then
  the chosen values; popover with checkbox options, or presets + from/to for dates), a
  "Filters" button (`h-6 px-1.5 rounded-lg border-gray-alpha-200`, 14px icon) that adds more
  chips, and on the right "Customize table" (show/hide and reorder columns, saved per view in
  localStorage).
- **Grid**: `grid gap-x-8` with `grid-template-columns` from the column defs; header row
  `h-9 px-2.5 py-2 border-b`, header cells `text-sm font-medium text-secondary` (right-aligned
  numbers use `flex-row-reverse`), click to sort (arrow shows on hover / when active).
  Body `gap-y-2 py-3`; rows `group/row rounded-lg px-2.5 py-1.5 min-h-12` with **no borders**;
  the whole row is a link/button (an absolute overlay `group-hover/row:bg-gray-alpha-50
  active:bg-gray-alpha-100`).
- **Cells**: `PrimaryCell` first (18px `text-secondary` icon + title `text-sm font-medium` over a
  `text-[13px] text-secondary` line, both `line-clamp-1`, 18px line height → 48px rows). **Two-line
  rule**: anywhere a row has a muted second line (cells, link rows, notification items), that
  line is one step smaller than the title (`text-[13px] leading-[18px]`); use `PrimaryCell` /
  `LinkRow` instead of copying the markup, other cells `text-sm
  text-foreground whitespace-nowrap`; `MutedCell` for secondary values ("—", keys with `mono`),
  `DateCell` (short date, full date+time in a tooltip), `Badge size="sm"` for states.
- **Row actions**: right-aligned `h-9 w-9 rounded-[10px]` ghost icon buttons; `RowQuickAction`s
  only show on row hover on ≥1024px, the `…` `RowActionsMenu` is always visible.
- **Selection** (only when a view has `bulkActions`): `h-5 w-5 rounded-md` checkboxes in a left
  gutter, shown on row hover on wide screens; the chips row turns into "N selected" + actions.
- **States**: skeleton rows while loading, `QueryError` on failure, `EmptyState` with a create
  action when there is nothing yet, `EmptyState` "No results" + "Clear filters" when search or
  filters hide everything; "Load more" after `pageSize` rows (default 50).

Columns: `{ id, header, cell, width (grid track; primary `minmax(12rem,2fr)`, badges/dates
`max-content`), align, hideBelow (sm/md/lg/xl of the list's own width), sortValue, hideable,
defaultHidden }`. Filters: `{ id, label, pinned, options | (rows) => options, value(row),
single }` or `{ kind: "date", value(row) }`. Search, sort and filters live in the URL (`q`,
`sort=-created`, `<filter>=a,b`; `urlPrefix` when a page has two lists). Big lists use server
mode: the page reads `useDataViewState()` to build its request and passes `server={{ total,
hasMore, onLoadMore }}`. Short lists embedded in a section use `toolbar={false}`.

Grouping (optional): `groupings: [{ id, label, values(row) => string[], ... }]` plus
`defaultGrouping`; a "Group by" menu sits next to "Customize table" and the choice lives in the
URL (`group=<id>`). Groups render as a small header row (label + count) above their rows; a row
with several values appears in each group, rows without one in a trailing "none" group (the
projects list groups by tag).

**Small lists**: filtering three rows is pointless, so while a view has at most
`smallListThreshold` rows (default **3**; counted before search/filters, `server.total` in server
mode) the search box, filter chips, "Filters" and "Customize table" stay hidden. They come back as
soon as there are more rows, and always show while a search or filter is active (e.g. opened from a
URL with `?status=…`) so the user can clear it. The selection bar still shows when rows are
selected. Pass `smallListThreshold={0}` to always show the toolbar.

### Sections (`section-card.tsx`)

`SectionCard` = `SectionHeader` (title `text-md font-medium`, description `text-[13px]
leading-[18px] text-secondary` via `SectionDescription`, actions default `md` size) 12px above its rows. `variant`: `bordered` (default; one
`rounded-xl border border-gray-alpha-150` container of divided rows, for `InfoRow`
label/value rows), `flat` (divided rows on the page, for `SettingsRow`), `bare` (tables).
At most three sections per page; sections are 32px apart. `FormSection` is the bordered form
variant; `InfoSection`/`InfoRow` the read-only one (label `text-secondary` 160px, value
foreground).

**Section type scale** (every tab gets it through the shared components): title 16px, helper
line 13px/18px `text-secondary`. Always use `SectionHeader` (or `SectionCard` / `FormSection` /
`InfoSection`, which wrap it) and `SectionDescription` for a standalone helper line; never
hand-roll an h2/h3 + `text-sm` paragraph.

### Scale and site mark (`tick-scale.tsx`, `site-mark.tsx`)

`TickScale`: a ratio as ruler ticks (the logo's motif), for load, memory and disk on the Overview;
the caller carries `role="meter"` and the value text. `SiteMark`: a site's initial on a small tile
before its domain in lists, dashed when the site is not being served.

### Callout (`callout.tsx`)

`flex flex-wrap items-center rounded-xl p-4 gap-1.5 text-sm font-medium`,
`variant` `info` (`bg-gray-75`), `caution` (amber-100/900), `warning` (red-100/700); `size`
`sm` (default) or `xs` (`p-2 text-xs`). 20px icon; `lead` in semibold followed by muted text;
one optional outline `sm` button on the right, on its own line where the text would get narrower than
16rem beside it (phones). Use it for setup hints and "not configured
yet" notices.

### List page

A list page is `Page` (title, description, create action) + the feature's `DataView` with its
query. Nothing else: the DataView brings the toolbar, loading, error and empty states.

### Side peek and dialogs

- Top-level creates (project, subscription, customer, plan) open the right **side peek**
  (`CreateSidePeek`, `?new=1`), edits `EditSidePeek`, read-only details `DetailPeek`; all on
  `SidePeek` (Sheet). The sidebar `+` on Projects/Subscriptions/Customers/Plans opens the same peek.
- Small creates and edits: `FormDialog` (Dialog: `rounded-3xl p-5 gap-5`, title `text-lg
  font-semibold`, footer buttons right-aligned, Cancel outline + primary).
- Confirmations: `ConfirmDialog`; deleting: `ConfirmDeleteDialog` (destructive button).

### Summary strip (`summary-strip.tsx`)

Key facts at the top of a detail page: one `rounded-xl` bordered container, cells side by side
with dividers, label `text-xs text-secondary`, value `text-sm`.

**Health strip** (project Overview, under `TermNotice`): Status, Certificate, Last backup,
Uptime, Disk, PHP. A value that is not fine shows an icon next to its tone (`text-status-warning`
for "Expires in 9 days", "Never", "Self-signed", disk from 90%; `text-error` for "Failed",
"Expired", site down, disk full), muted for "None" and "Not monitored". Directly under it, only
when non-empty, the shared "Needs attention" list (`AttentionList` from `features/attention`,
`scoped`), each row opening its tab of this project. The dashboard uses the same component.

### Metadata grid (`metadata-grid.tsx`)

Read-only overview of a record (project Overview, customer details): `MetadataSection` with
an optional group title, **one** action for the whole group (an outline "Edit" that opens the edit
peek; no per-row "Change" buttons), and a grid of label (`text-[13px] text-secondary`) over value
(`text-sm text-foreground`), 1/2/3 columns (`sm`/`lg`). Links (customer, plan, email) use
`inlineLinkClass`; `wide` items (notes) span the row.

### Dashboard tiles (`dashboard-tile.tsx`), get started (`get-started.tsx`)

Used by Overview:

- `DashboardBackdrop` (`bg-gray-alpha-50 rounded-3xl p-2`, tiles 8px apart) holding
  `DashboardTile`s (`bg-background rounded-2xl p-5`, hairline shadow, border in dark; optional
  13px `text-subtle` title and `text-lg` value). `DashboardStatRow` + `DashboardStat` = the stat
  row (divided cells, label/value/hint, optional `xs` badge, link). `DashboardTileFooter` = the
  collapsible footer row (32px icon tile, semibold title, `CountChip`, Show/Hide chevron).
- `GetStarted` (a whole page: big light title, `text-md` lead, outline action), `Steps`/`Step`
  (24px round markers, check when done) and `StatusBar` (pinging dot, 13px muted text, link).
  Overview shows it while there are no projects ("Skip to dashboard" is remembered).
  "Finish setting up" (admin only) is a `DashboardTile` after the key figures: progress text in
  the head, a ghost `xs` "Hide" (stored per user and set of undone steps), a thin progress bar,
  then one row per step (`flex items-center gap-3`, 8px apart): 24px marker (check when done,
  muted `CircleHelp` when unknown), title and a one-line muted hint, and an outline `sm` button
  on the right of an undone step; a done step is a single struck-through line. `DashboardTile` also takes `label`/`hint`; `TileToggle` is the "Linear | Log"
  switch. Pass a grid as `DashboardBackdrop` `className` to lay tiles out (project Monitoring).

### Empty state (`empty-state.tsx`)

`rounded-xl border bg-gray-alpha-50 flex flex-col items-center p-5 md:p-6 my-2`;
a 48px `rounded-xl border bg-background` icon tile with a 20px icon (`mt-2 mb-3`); title
`text-md font-semibold` ("No results", "No customers yet"); one `text-sm text-secondary
max-w-md` line; optional actions `mt-4 mb-2 flex gap-2`. DataView shows it for "nothing yet"
(with the create action) and "no results" (with "Clear filters"); use it directly for any other
empty panel. Texts live in the feature's `messages.ts` (en + tr).

### Tool panes (`tool-panes.tsx`)

`ToolPanes` is one `rounded-xl border` frame with a left input pane
(`minmax(320px, min(38%, 480px))`) and the result pane, or a list pane with a `right` result
pane (file manager + editor). Inside: `PaneBar` (`min-h-11 px-3 border-b`), `PaneBody`
(scrolls), `PaneRow` (label left, value right, `min-h-7`), `PaneGroup` (`text-xm
text-subtle` header with a hairline), `PaneFooter` (`px-3 py-2 border-t`, primary `sm` on the
right), `PaneEmpty` (muted centred line), `CommandChip` (read-only mono command + 20px copy).
Hairlines are `border-gray-alpha-100`. Used by Terminal, Monitoring › Logs, File manager, editor and Tools & Settings › Logs (list left, detail right).

### Flow map (`flow-map/`)

`FlowMap` draws a read-only wiring diagram (React Flow, `@xyflow/react`): entry points on the top
row (`rank: "top"`), data on the bottom row (`rank: "bottom"`), everything else layered by the
longest path between them; unconnected cards stand in a column on the right. The layout is
computed (`layoutFlow`), never dragged or saved, so a map always opens tidy. Cards are 224px:
a 32px tile with a `TechLogo` (Devicon colour logos, `assets/logos`) or an 18px lucide icon,
title `text-sm font-medium`, one muted subtitle line, a status line (tone colour + icon, never a
dot; meta such as memory on the right in `text-secondary`) and optional strip rows under the card
(volumes, aliases). Lines are orthogonal, 1.25px gray-alpha, solid for routes, dashed for
"uses", dotted for "depends"/"belongs to"; long lines run through free channels and separate
lanes, never behind a card. Hovering a card highlights its lines and dims the rest; clicking a
card selects it (`selectedId`: foreground border and ring, its lines stay lit, it is panned into
view) and details open inside the view, never by navigating away; clicking the empty canvas
clears it (`onPaneClick`). Full screen covers the whole window (no margins, no zoom animation):
a `h-14` top bar with the icon tile, title, muted subtitle and a close button, then the canvas and,
when `fullscreenAside` is set, a docked 400px panel on the right. The viewport fits the graph once
and when its bounds change, keeps zoom and centre when the pane resizes, and survives data
refreshes. Nothing else animates. Wheel scrolling scrolls the page (pinch zooms); zoom, fit and full screen sit in one
control cluster bottom-left. No library attribution or links on the canvas
(`proOptions.hideAttribution`). Used by the project Overview (Project Map) and the stack peek.

### Checkbox option (`checkbox-option.tsx`)

The whole row (checkbox, title, muted description) is
one clickable `rounded-[10px] p-1 -m-1` target with `hover:bg-gray-alpha-100`; stack with
`gap-4`.

### Option cards (`option-cards.tsx`)

Pick one of 2–4 options that each need a line of explanation: bordered cards (icon, title, muted
description, radio at the end), the whole card clickable, the chosen one `border-foreground`.

### Forms

- Fields stack label (`text-sm font-medium`), control, one-line hint (`text-sm
  text-secondary`), error (`text-sm text-error`).
- Inputs and select triggers are `md` (36px) in forms and dialogs, `sm` (32px) in toolbars and
  table filters.
- Checkbox for options in a form, Switch for settings that apply at once, SegmentedControl for
  2–5 short exclusive choices, Select for longer fixed lists, Combobox for lists of records.
- Settings pages: a single form in a narrow column (`Page width="narrow"`, `SettingsForm`):
  fields, then Reset (outline) and Save (primary).

## Page pattern index

| Pattern | Shows | Used by |
|---|---|---|
| List page | Page header, underlined tabs, info Callout, DataView with Switch + `…` menu, footnote | API tokens; every list page (Subscriptions, Customers, Plans, Firewall rules, Active bans, Backup destinations, DNS providers, Notification channels, Services) |
| Settings rows | `SettingsRows`: title + value + one action per row; destructive row at the end | Tools & Settings › General, Outgoing email, Mail server, Security check; customer and project Overview facts |
| Tabbed detail page | Page with underlined tabs, each tab its own route | Project detail, Customer detail |
| Dashboard tiles | KPI tiles + charts | Overview, project Monitoring |
| Health strip + attention list | Summary strip of status, certificate, backup, uptime, disk, PHP; "Needs attention" rows | Project Overview; the list also on the dashboard |
| Filterable log | DataView with filters | Action log, customer Activity |
| Channel list | List of targets with a create dialog | Notification channels, Git deploy webhooks |
| Key/value table | Table with reveal/copy and a create dialog | PHP settings (ini overrides), Cron jobs |
| Tool panes | Two-pane tool with a result pane | Terminal, File manager, Logs (result list left, selected line right) |
| Flow map | Read-only wiring diagram of cards and lines | Project Overview › Project Map, stack peek |
| Get started | Greeting + cards of next steps | Overview on a fresh server |

Rules for pages:

- Use only `components/ui` and `components/shared`. If a pattern is missing, add it to
  `components/shared` (and the gallery), not to the feature.
- Page header buttons default size, row buttons in settings rows default size, list row actions
  `ghost icon` (36px) through DataView.
- Text colour: `text-foreground` for values, `text-secondary` for muted, `text-subtle` for
  placeholders and disabled; never raw palette colours except the hue pairs in badges/callouts.
- Check every page in both themes at 1440px.

## Structure and i18n

- Feature-based layout: `web/src/features/<feature>/{api.ts,types.ts,messages.ts,hooks/,
  components/,pages/,index.ts}`. Features import each other only through `index.ts`. Shared
  building blocks live in `web/src/components/shared/`.
- Use theme tokens only: no hard-coded colours, radius from the scale above.
- All UI text lives in the feature's `messages.ts` with English and Turkish; Turkish routes are
  under `/tr`. Search ignores case and accents.
- Customers never see environment variable names, file paths or shell commands.
- `npm run build` and `npm run lint` must pass; check pages in both themes and watch the browser
  console for errors.

### Wording

- **Title Case for names, in both languages:** pages, sections, tabs, menu items, buttons, column
  heads, field labels, filters and short states ("Tools & Settings", "Son Yedek"). Small words stay
  lower: a, an, the, and, or, of, to, in, on, for, by, with, from, at, as; in Turkish ve, ile, ya da,
  veya, de/da, ki, mi. Turkish casing (i → İ).
- **Sentences stay sentences:** descriptions, hints, placeholders, empty states, toasts, errors, and
  questions ("Delete example.com?"). Never use CSS `capitalize`: it changes domain names.
- **Plain words:** a label says what the thing is. No metaphors and no themed names.

## Information architecture

Everything about one site lives on its project or subscription; server-wide things live
in Tools & Settings; the sidebar holds only the few places an admin goes every day.

- **Two concepts, one engine.** A record without a customer is a **project** (Turkish "proje"): your
  own, no plan or term needed. A record with a customer is that customer's **subscription**
  ("abonelik"): on a plan, with a term. Everything they can do (domains, deployments, databases,
  backups, mail, limits) is the same code on the same record, so giving a project to a customer is
  a change of owner, not a migration. The two never share a list, a label or an address.
- **Two views** (`features/panel-view`), switched like a workspace at the top left. *My Projects*:
  the projects. *Manage*: customers, their subscriptions and the plans. Switching goes to the
  view's home (the project summary, the server's Overview), except on a settings page, which belongs
  to both. A view only decides what is shown: it is kept per user in the browser, never sent to the
  server, and both are always reachable. Whatever a list leaves out is named with a way to it ("Your
  customers have 2 subscriptions", "You also have 4 projects of your own"), so nothing looks lost.
  Without a choice the panel opens in Manage when there are customers, else in My Projects.
- **The address decides the view.** `/projects` is My Projects; `/subscriptions`, `/customers` and
  `/plans` are Manage; opening one moves the panel there. The pages of a record are the same under
  both (`recordRoutes` in `app/router.tsx`); at the wrong one (an old bookmark, a project just
  given away) `RecordRoute` moves to the right one. Link to a record with `useRecordPath()`, to the
  list of the open view with `useRecordListPath()`, never with a written-out `/projects/…`.
- **Wording.** Texts about one record are written once with `defineRecordMessages((w) => …)` and
  `w.project`, `w.projeyi`…; `useMessages` gives them in the open view's term. Pages that hold both
  (backup plans, activity, database servers, the Overview's totals) say "site". Texts about
  customers and plans say "subscription" outright, texts of My Projects "project".
- **Sidebar (admin):** My Projects: Project Summary · Overview · the projects, listed. Manage: Overview ·
  Subscriptions · Customers · Plans. At the bottom of both: Tools & Settings.
- **Project Summary** (`project-summary-page.tsx`, `/projects` in My Projects): four figures (Live,
  Deploying, Needs Attention, Suspended), each project in exactly one; a figure filters the list
  (`?only=`). Then the projects and the latest deployments across them. The server's Overview is a page of its own, the same in both views.
  Customers keep their own short sidebar (their subscriptions).
- **Subscription page** (the Plesk "Websites & Domains" of one site): tabs Overview, Domains (each
  domain's SSL is issued, renewed and uploaded here), PHP, Databases, Backups, Mail, Cron, Terminal,
  Monitoring. Files open the file manager page.
- **Project page**: Overview, Deployments, Services (what each site runs, and the stacks), Environment
  Variables, Domains and Monitoring, then the project's features (PHP, Databases, Mail, Cron, Terminal,
  Backups) as they are added with **Add Feature** at the end of the row. A feature in use can't be hidden,
  and a link to a hidden one (`?tab=backups`) shows its tab while it is open. Both rows come from
  `lib/record-tabs.ts`.
- **New project** asks for a name and what it publishes (container app, Node.js app or
  static site, PHP site); domain and repository are optional. It opens at the next step for it. No list
  of features to accept or refuse.
- **A project without a domain** shows "Add Domain" where "Visit Site" is, and "No Domain Yet" in its
  Domains tab. The private name is never shown: `projectName()` and `siteName()` in
  `lib/project-name.ts`.
- **No global duplicates of per-site tools:** there is no top-level SSL certificates, Backups,
  Databases or Mail page. What an admin needs across all sites (certificates expiring or failing to
  renew, failed backups, suspended projects) shows up in Overview → Needs attention.
- **Tools & Settings** (`/settings`): one hub page of grouped links (icon, title, one-line
  description), no forms on the hub. Each link opens one focused page:

| Group | Page | Route |
|---|---|---|
| Panel | General (public URL, Let's Encrypt contact) | `/settings/general` |
| Panel | Outgoing email (SMTP, test email) | `/settings/email` |
| Panel | Notifications (channels) | `/settings/notifications` |
| Panel | API tokens | `/settings/tokens` |
| Sites and mail | Database servers (MariaDB, PostgreSQL) | `/settings/database-servers` |
| Sites and mail | Mail server | `/settings/mail` |
| Sites and mail | DNS providers (wildcard certificates) | `/settings/dns-providers` |
| Sites and mail | Backups (destinations, plans) | `/settings/backups` |
| Security | Security check (score, fixes, two-factor) | `/settings/security` |
| Security | Firewall | `/settings/firewall` |
| Security | Brute-force protection (settings, active bans) | `/settings/ip-bans` |
| System | Services | `/settings/services` |
| System | Updates (version, what's new, daily check) | `/settings/updates` |
| System | Diagnostics | `/settings/diagnostics` |
| System | Logs (search the web server logs of every site) | `/settings/logs` |
| System | Action log | `/settings/activity` |

Staff have no Tools & Settings: like the action log, **Logs** is an entry of their own sidebar (same
route, `/settings/logs`). The page is a toolbar (search with token suggestions, range segmented
control, Live switch, Export), a stacked histogram (status classes in the chart/status hues, a
bar narrows the window) and Tool panes; status is always a badge with an icon.

### Page rules

- One job per page. A page has at most three sections; more means it should be split.
- Settings pages use `SettingsRows`, one row per setting or small group (title, the saved value
  in muted text, one "Change" button opening a `FormDialog`; a Switch for on/off that saves at
  once). In the dialog a value that comes from the server's environment shows as the field's
  placeholder with the hint "From the server environment" and can be overridden; the row shows
  it as "<value> · from the server environment". Secrets show as set/not set with a "Change"
  action that reveals an empty password field. No "Not set" badges: plain muted text.
- Explanations are one line. Longer help goes behind a link or tooltip, never as paragraphs.
- Never show customers environment variable names, file paths or shell commands. When something
  is not set up, admins get a Callout with a button to the page that fixes it; customers get a
  plain sentence ("Databases are not available on this server yet.").
