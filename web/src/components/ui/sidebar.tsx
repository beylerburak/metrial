import * as React from "react"
import { Slot } from "radix-ui"

import { useIsMobile } from "@/hooks/use-mobile"
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet"
import { cn } from "@/lib/utils"

/*
 * App sidebar (docs/ui.md, "App shell").
 *
 * - Desktop: fixed column `var(--app-sidebar-width)` wide, 16rem expanded and 3.5625rem
 *   collapsed. The width variable is set on the wrapper, so nav rows (`w-[calc(var(--app-
 *   sidebar-width)-1.5625rem)]`) shrink to a 32px icon square on the rail by themselves.
 * - The column carries `aria-expanded` and `group/sidebar`: labels and group titles fade with
 *   `group-aria-expanded/sidebar:opacity-100 opacity-0`, hover controls (`data-sidebar-hover-
 *   control`) only show while the expanded sidebar is hovered.
 * - Clicking the collapsed rail's background expands it (cursor-e-resize).
 * - Mobile: the same content in a left sheet, always expanded.
 */

const SIDEBAR_COOKIE_NAME = "sidebar_state"
const SIDEBAR_COOKIE_MAX_AGE = 60 * 60 * 24 * 365
const SIDEBAR_WIDTH = "16rem"
const SIDEBAR_WIDTH_COLLAPSED = "3.5625rem"
const SIDEBAR_KEYBOARD_SHORTCUT = "b"

type SidebarContextProps = {
  state: "expanded" | "collapsed"
  open: boolean
  setOpen: (open: boolean) => void
  openMobile: boolean
  setOpenMobile: (open: boolean) => void
  isMobile: boolean
  toggleSidebar: () => void
}

const SidebarContext = React.createContext<SidebarContextProps | null>(null)

function useSidebar() {
  const context = React.useContext(SidebarContext)
  if (!context) {
    throw new Error("useSidebar must be used within a SidebarProvider.")
  }
  return context
}

function readCookie(): boolean | undefined {
  const match = document.cookie.match(
    new RegExp(`(?:^|; )${SIDEBAR_COOKIE_NAME}=(true|false)`)
  )
  return match ? match[1] === "true" : undefined
}

function SidebarProvider({
  defaultOpen = true,
  className,
  style,
  children,
  ...props
}: React.ComponentProps<"div"> & { defaultOpen?: boolean }) {
  const isMobile = useIsMobile()
  const [openMobile, setOpenMobile] = React.useState(false)
  const [open, _setOpen] = React.useState(() => readCookie() ?? defaultOpen)

  const setOpen = React.useCallback(
    (value: boolean | ((value: boolean) => boolean)) => {
      _setOpen((current) => {
        const next = typeof value === "function" ? value(current) : value
        document.cookie = `${SIDEBAR_COOKIE_NAME}=${next}; path=/; max-age=${SIDEBAR_COOKIE_MAX_AGE}`
        return next
      })
    },
    []
  )

  const toggleSidebar = React.useCallback(() => {
    if (isMobile) setOpenMobile((value) => !value)
    else setOpen((value) => !value)
  }, [isMobile, setOpen])

  React.useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (
        event.key === SIDEBAR_KEYBOARD_SHORTCUT &&
        (event.metaKey || event.ctrlKey)
      ) {
        event.preventDefault()
        toggleSidebar()
      }
    }
    window.addEventListener("keydown", handleKeyDown)
    return () => window.removeEventListener("keydown", handleKeyDown)
  }, [toggleSidebar])

  const expanded = isMobile || open
  const contextValue = React.useMemo<SidebarContextProps>(
    () => ({
      state: open ? "expanded" : "collapsed",
      open,
      setOpen,
      isMobile,
      openMobile,
      setOpenMobile,
      toggleSidebar,
    }),
    [open, setOpen, isMobile, openMobile, toggleSidebar]
  )

  return (
    <SidebarContext.Provider value={contextValue}>
      <div
        data-slot="sidebar-wrapper"
        style={
          {
            "--app-sidebar-width": expanded
              ? SIDEBAR_WIDTH
              : SIDEBAR_WIDTH_COLLAPSED,
            ...style,
          } as React.CSSProperties
        }
        className={cn("flex min-h-svh w-full", className)}
        {...props}
      >
        {children}
      </div>
    </SidebarContext.Provider>
  )
}

/** Root rules for the hover controls of nav rows (not themed). */
const hoverControlRules =
  "**:data-sidebar-hover-control:invisible aria-expanded:hover:**:data-sidebar-hover-control:visible! aria-expanded:has-aria-expanded:**:data-sidebar-hover-control:visible! **:data-[sidebar-hover-control=passive]:pointer-events-none! aria-expanded:**:data-[sidebar-hover-control=focusable]:visible! **:data-[sidebar-hover-control=focusable]:opacity-0 aria-expanded:hover:**:data-[sidebar-hover-control=focusable]:opacity-100! aria-expanded:has-aria-expanded:**:data-[sidebar-hover-control=focusable]:opacity-100! aria-expanded:[&_[data-sidebar-hover-control=focusable]:focus-within]:opacity-100!"

function Sidebar({
  className,
  children,
  mobileTitle = "Sidebar",
  mobileDescription = "Navigation",
  ...props
}: React.ComponentProps<"div"> & {
  /** Accessible name of the mobile sheet (localized by the app). */
  mobileTitle?: string
  mobileDescription?: string
}) {
  const { isMobile, open, setOpen, openMobile, setOpenMobile } = useSidebar()

  if (isMobile) {
    return (
      <Sheet open={openMobile} onOpenChange={setOpenMobile}>
        <SheetContent
          data-slot="sidebar"
          data-mobile="true"
          side="left"
          className="w-[18rem]! max-w-[85vw]! gap-0 border-r bg-gray-50 p-0 [&>button]:hidden"
          style={{ "--app-sidebar-width": "18rem" } as React.CSSProperties}
        >
          <SheetHeader className="sr-only">
            <SheetTitle>{mobileTitle}</SheetTitle>
            <SheetDescription>{mobileDescription}</SheetDescription>
          </SheetHeader>
          <div
            aria-expanded
            className={cn(
              "group/sidebar stack h-full w-full overflow-hidden",
              hoverControlRules
            )}
          >
            {children}
          </div>
        </SheetContent>
      </Sheet>
    )
  }

  return (
    <>
      {/* Keeps the page clear of the fixed column. */}
      <div
        aria-hidden
        data-slot="sidebar-gap"
        className="w-(--app-sidebar-width) shrink-0 transition-[width] duration-150"
      />
      <div
        data-slot="sidebar"
        aria-expanded={open}
        onClick={(event) => {
          // The collapsed rail expands on a click that does not hit a control.
          if (
            !open &&
            !(event.target as HTMLElement).closest("a, button, [role=menu]")
          ) {
            setOpen(true)
          }
        }}
        className={cn(
          "group/sidebar fixed top-0 left-0 z-41 h-full w-(--app-sidebar-width) cursor-e-resize border-r bg-gray-50 backdrop-blur-md transition-[width] duration-150 aria-expanded:cursor-default",
          hoverControlRules,
          className
        )}
        {...props}
      >
        <div className="relative stack h-full max-h-screen w-full overflow-hidden scroll-smooth pb-0">
          {children}
        </div>
      </div>
    </>
  )
}

/** Top row: logo, as tall as the app header. */
function SidebarHeader({
  className,
  children,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="sidebar-header"
      className={cn(
        "relative z-20 -mb-1.5 hstack w-full items-center justify-between px-3",
        className
      )}
      {...props}
    >
      <div
        className="group/header-logo relative flex w-full items-center justify-between"
        style={{ height: "var(--app-header-height)" }}
      >
        {children}
      </div>
    </div>
  )
}

/** Scrolling nav area (top and bottom edges fade). */
function SidebarContent({
  className,
  children,
  ...props
}: React.ComponentProps<"nav">) {
  return (
    <nav
      data-slot="sidebar-content"
      className={cn(
        "relative flex h-full min-h-0 flex-1 grow flex-col",
        className
      )}
      {...props}
    >
      <div className="no-scrollbar scroll-fade-y flex min-h-0 flex-1 flex-col overflow-x-hidden overflow-y-auto pt-1.5">
        {children}
      </div>
    </nav>
  )
}

/** List of nav groups (20px apart). */
function SidebarNav({ className, ...props }: React.ComponentProps<"ul">) {
  return (
    <ul
      data-slot="sidebar-nav"
      className={cn("stack w-fit shrink-0 grow gap-4 px-3 lg:gap-5", className)}
      {...props}
    />
  )
}

/** One group: optional small title, then its rows (4px apart). */
function SidebarNavGroup({
  title,
  className,
  children,
  ...props
}: React.ComponentProps<"li"> & { title?: React.ReactNode }) {
  return (
    <li
      data-slot="sidebar-nav-group"
      aria-label={typeof title === "string" ? title : undefined}
      className={className}
      {...props}
    >
      {title ? (
        <div className="mb-1.5 hstack items-center justify-between">
          <h2 className="ml-1.5 text-sm font-medium whitespace-nowrap text-secondary opacity-0 transition-opacity duration-150 group-aria-expanded/sidebar:opacity-100">
            {title}
          </h2>
        </div>
      ) : null}
      <ul className="stack cursor-default gap-1">{children}</ul>
    </li>
  )
}

/**
 * The 32px row of a nav item (markup): icon box + label. Rendered inside a link or a
 * menu trigger (`asChild` on SidebarNavItem).
 */
function SidebarNavRow({
  icon,
  label,
  active = false,
}: {
  icon: React.ReactNode
  label: React.ReactNode
  active?: boolean
}) {
  return (
    <div
      className={cn(
        "group relative w-[calc(var(--app-sidebar-width)-1.5625rem)] overflow-hidden rounded-[10px] bg-transparent transition-all duration-0 hover:text-gray-950",
        active ? "bg-gray-alpha-100! text-gray-950" : "text-secondary"
      )}
    >
      {/* The inner row and the label are coloured here and the label themselves (secondary, or gray-950 when
          active), so hovering a row only tints its background. */}
      <div
        className={cn(
          "flex items-center gap-2 px-2",
          active ? "text-gray-950" : "text-secondary"
        )}
      >
        <div className="-mx-0.5 center h-8 min-w-5">{icon}</div>
        <div className="flex h-8 flex-1 translate-x-1 items-center justify-between opacity-0 transition-all duration-150 group-aria-expanded/sidebar:translate-x-0 group-aria-expanded/sidebar:opacity-100">
          <p
            className={cn(
              "max-w-[168px] truncate text-sm font-medium whitespace-nowrap",
              active ? "text-gray-950" : "text-secondary"
            )}
          >
            {label}
          </p>
        </div>
      </div>
    </div>
  )
}

/**
 * A nav item: `children` is the link (or button) wrapping a SidebarNavRow; `control` an optional
 * SidebarHoverControl shown on the row's right while the sidebar is hovered.
 */
function SidebarNavItem({
  children,
  control,
  className,
  ...props
}: React.ComponentProps<"li"> & { control?: React.ReactNode }) {
  return (
    <li className={cn("group/item w-full", className)} {...props}>
      <div className="group/navitem relative w-fit rounded-[10px] hover:bg-gray-alpha-100">
        {children}
        {control}
      </div>
    </li>
  )
}

/** Classes of the element that wraps a SidebarNavRow (link or menu trigger). */
const sidebarNavLinkClass =
  "relative block w-fit rounded-lg outline-foreground focus-ring"

/**
 * Small control on a nav row's right edge. `focusable`: a 22px button (e.g. a `+` that creates
 * a record), shown while the sidebar is hovered. `passive`: a decoration (external-link arrow).
 */
function SidebarHoverControl({
  kind = "focusable",
  asChild = false,
  className,
  children,
  ...props
}: React.ComponentProps<"button"> & {
  kind?: "focusable" | "passive"
  asChild?: boolean
}) {
  if (kind === "passive") {
    return (
      <div
        data-sidebar-hover-control="passive"
        className="absolute top-[5px] right-px z-1 flex items-center justify-center"
      >
        <div className="relative right-1 center size-5.5 rounded-md text-foreground opacity-50 [&_svg]:size-3.5">
          {children}
        </div>
      </div>
    )
  }
  const Comp = asChild ? Slot.Root : "button"
  return (
    <div
      data-sidebar-hover-control="focusable"
      className="absolute top-[5px] right-px z-10 flex items-center justify-center transition-none"
    >
      <Comp
        className={cn(
          "group/trigger relative right-1 inline-flex size-5.5 min-w-0 items-center justify-center rounded-md border-none bg-transparent px-0 text-xs font-medium whitespace-nowrap text-foreground focus-ring transition-colors duration-75 hover:bg-gray-alpha-150 active:bg-gray-alpha-150 data-[state=open]:bg-gray-alpha-200 [&_svg]:size-3.5 [&_svg]:shrink-0 [&_svg]:opacity-50 group-hover/trigger:[&_svg]:opacity-70",
          className
        )}
        {...props}
      >
        {children}
      </Comp>
    </div>
  )
}

/** Bottom block (account row): platform-switcher slot, `px-3 pt-1 pb-3`. */
function SidebarFooter({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="sidebar-footer"
      className={cn("shrink-0 px-3 pt-1 pb-3", className)}
      {...props}
    />
  )
}

/** Sidebar-toggle glyph: a rounded panel with a bar on its left. */
function SidebarToggleIcon({ className }: { className?: string }) {
  return (
    <svg
      width="20"
      height="20"
      viewBox="0 0 20 20"
      fill="none"
      aria-hidden
      className={cn("size-5", className)}
    >
      <rect
        x="7"
        y="6.5"
        width="7"
        height="1.5"
        rx="0.75"
        transform="rotate(90 7 6.5)"
        fill="currentColor"
      />
      <rect
        x="3"
        y="4"
        width="14"
        height="12"
        rx="2.8"
        stroke="currentColor"
        strokeWidth="1.5"
      />
    </svg>
  )
}

/** Header button that opens and closes the sidebar (ghost, 32px). */
function SidebarTrigger({
  className,
  onClick,
  label = "Toggle sidebar",
  ...props
}: React.ComponentProps<"button"> & { label?: string }) {
  const { toggleSidebar } = useSidebar()

  return (
    <button
      type="button"
      data-slot="sidebar-trigger"
      aria-label={label}
      className={cn(
        "pointer-events-auto relative inline-flex h-8 w-8 shrink-0 cursor-w-resize items-center justify-center rounded-[10px] bg-transparent p-0 text-sm font-medium whitespace-nowrap text-secondary focus-ring transition-colors duration-100 hover:bg-gray-alpha-100 hover:text-gray-alpha-950 active:bg-gray-alpha-200",
        className
      )}
      onClick={(event) => {
        onClick?.(event)
        toggleSidebar()
      }}
      {...props}
    >
      <SidebarToggleIcon />
    </button>
  )
}

/** The page column next to the sidebar. */
function SidebarInset({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="sidebar-inset"
      className={cn(
        "relative flex min-w-0 flex-1 flex-col bg-background",
        className
      )}
      {...props}
    />
  )
}

export {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarHeader,
  SidebarHoverControl,
  SidebarInset,
  SidebarNav,
  SidebarNavGroup,
  SidebarNavItem,
  SidebarNavRow,
  SidebarProvider,
  SidebarToggleIcon,
  SidebarTrigger,
  sidebarNavLinkClass,
  useSidebar,
}
