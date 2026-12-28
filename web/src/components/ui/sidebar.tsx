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
 * - Desktop: fixed column `var(--app-sidebar-width)` wide, 256px expanded (drag its right edge
 *   to resize, 208–416px, remembered per browser) and 3.5625rem collapsed. The width variable is set on the wrapper, so nav rows (`w-[calc(var(--app-
 *   sidebar-width)-1.5625rem)]`) shrink to a 32px icon square on the rail by themselves.
 * - The column carries `aria-expanded` and `group/sidebar`: labels and group titles fade with
 *   `group-aria-expanded/sidebar:opacity-100 opacity-0`. A row's hover control shows only while
 *   that row is hovered or focused; always on touch screens, which cannot hover.
 * - Clicking the collapsed rail's background expands it (cursor-e-resize).
 * - Mobile: the same content in a left sheet, always expanded.
 */

const SIDEBAR_COOKIE_NAME = "sidebar_state"
const SIDEBAR_COOKIE_MAX_AGE = 60 * 60 * 24 * 365
const SIDEBAR_WIDTH_STORAGE = "sidebar_width"
const SIDEBAR_WIDTH = 256
const SIDEBAR_WIDTH_MIN = 208
const SIDEBAR_WIDTH_MAX = 416
/** Dragged narrower than this, the sidebar collapses to the rail. */
const SIDEBAR_COLLAPSE_BELOW = 144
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

function clampWidth(width: number) {
  return Math.round(
    Math.min(Math.max(width, SIDEBAR_WIDTH_MIN), SIDEBAR_WIDTH_MAX)
  )
}

function readWidth(): number {
  const stored = Number(localStorage.getItem(SIDEBAR_WIDTH_STORAGE))
  return stored ? clampWidth(stored) : SIDEBAR_WIDTH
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

  const [width, setWidth] = React.useState(readWidth)
  const [resizing, setResizing] = React.useState(false)
  const resize = React.useCallback(
    (next: number) => {
      const collapse = next < SIDEBAR_COLLAPSE_BELOW
      setOpen(!collapse)
      // Collapsing keeps the last width for when it opens again.
      if (!collapse) setWidth(clampWidth(next))
    },
    [setOpen]
  )
  React.useEffect(() => {
    if (!resizing) localStorage.setItem(SIDEBAR_WIDTH_STORAGE, String(width))
  }, [resizing, width])
  const resizeValue = React.useMemo(
    () => ({ width, resize, setResizing }),
    [width, resize]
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
      <SidebarResizeContext.Provider value={resizeValue}>
        <div
          data-slot="sidebar-wrapper"
          data-resizing={resizing || undefined}
          style={
            {
              "--app-sidebar-width": expanded
                ? `min(${width}px, 40vw)`
                : SIDEBAR_WIDTH_COLLAPSED,
              ...style,
            } as React.CSSProperties
          }
          className={cn("flex min-h-svh w-full", className)}
          {...props}
        >
          {children}
        </div>
      </SidebarResizeContext.Provider>
    </SidebarContext.Provider>
  )
}

type SidebarResizeContextProps = {
  width: number
  /** Width under the pointer; far enough left collapses to the rail. */
  resize: (width: number) => void
  setResizing: (resizing: boolean) => void
}

/** Apart from SidebarContext, so a drag re-renders only the handle. */
const SidebarResizeContext =
  React.createContext<SidebarResizeContextProps | null>(null)

/**
 * The column's right edge: drag to resize, drag far left to collapse to the rail, double-click for
 * the default width. Arrow keys do the same from the keyboard.
 */
function SidebarResizeHandle({ label }: { label: string }) {
  const { open, setOpen } = useSidebar()
  const { width, resize, setResizing } = React.useContext(SidebarResizeContext)!
  const drag = React.useRef<{ grab: number; x: number; moved: boolean } | null>(
    null
  )

  const end = () => {
    drag.current = null
    setResizing(false)
  }

  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuemin={SIDEBAR_WIDTH_MIN}
      aria-valuemax={SIDEBAR_WIDTH_MAX}
      aria-valuenow={width}
      tabIndex={0}
      data-slot="sidebar-resize-handle"
      className="absolute inset-y-0 -right-1.5 z-50 w-3 cursor-col-resize touch-none outline-none select-none after:absolute after:inset-y-0 after:left-1/2 after:w-0.5 after:-translate-x-1/2 after:bg-transparent after:transition-colors after:duration-150 hover:after:bg-gray-alpha-300 focus-visible:after:bg-foreground"
      onPointerDown={(event) => {
        if (event.button !== 0) return
        event.preventDefault()
        event.currentTarget.setPointerCapture(event.pointerId)
        const edge = event.currentTarget.parentElement!.getBoundingClientRect()
        drag.current = {
          grab: event.clientX - edge.right,
          x: event.clientX,
          moved: false,
        }
      }}
      onPointerMove={(event) => {
        const current = drag.current
        if (!current) return
        if (!current.moved) {
          if (Math.abs(event.clientX - current.x) < 3) return
          current.moved = true
          setResizing(true)
        }
        resize(event.clientX - current.grab)
      }}
      onPointerUp={end}
      onPointerCancel={end}
      onDoubleClick={() => resize(SIDEBAR_WIDTH)}
      onKeyDown={(event) => {
        if (event.key === "ArrowRight") {
          if (open) resize(Math.min(width + 16, SIDEBAR_WIDTH_MAX))
          else setOpen(true)
        } else if (event.key === "ArrowLeft") {
          if (width > SIDEBAR_WIDTH_MIN) resize(width - 16)
          else setOpen(false)
        } else if (event.key === "Enter") {
          resize(SIDEBAR_WIDTH)
        } else return
        event.preventDefault()
      }}
    />
  )
}

function Sidebar({
  className,
  children,
  mobileTitle = "Sidebar",
  mobileDescription = "Navigation",
  resizeLabel = "Resize sidebar",
  ...props
}: React.ComponentProps<"div"> & {
  /** Accessible name of the mobile sheet (localized by the app). */
  mobileTitle?: string
  mobileDescription?: string
  /** Accessible name of the resize handle (localized by the app). */
  resizeLabel?: string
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
            className="group/sidebar stack h-full w-full overflow-hidden"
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
        className="w-(--app-sidebar-width) shrink-0 transition-[width] duration-150 in-data-resizing:transition-none"
      />
      <div
        data-slot="sidebar"
        aria-expanded={open}
        onClick={(event) => {
          // The collapsed rail expands on a click that does not hit a control.
          if (
            !open &&
            !(event.target as HTMLElement).closest(
              "a, button, [role=menu], [role=separator]"
            )
          ) {
            setOpen(true)
          }
        }}
        className={cn(
          "group/sidebar fixed top-0 left-0 z-41 h-full w-(--app-sidebar-width) cursor-e-resize border-r bg-gray-50 backdrop-blur-md transition-[width] duration-150 in-data-resizing:transition-none aria-expanded:cursor-default",
          className
        )}
        {...props}
      >
        <div className="relative stack h-full max-h-screen w-full overflow-hidden scroll-smooth pb-0">
          {children}
        </div>
        <SidebarResizeHandle label={resizeLabel} />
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
      <div className="no-scrollbar flex min-h-0 flex-1 scroll-fade-y flex-col overflow-x-hidden overflow-y-auto pt-1.5">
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

/** One group: optional small title (takes no room on the rail), then its rows (4px apart). */
function SidebarNavGroup({
  title,
  action,
  className,
  children,
  ...props
}: Omit<React.ComponentProps<"li">, "title"> & {
  title?: React.ReactNode
  /** Small control at the title's right end; gone on the rail with the title. */
  action?: React.ReactNode
}) {
  return (
    <li
      data-slot="sidebar-nav-group"
      aria-label={typeof title === "string" ? title : undefined}
      className={className}
      {...props}
    >
      {title ? (
        <div className="hstack h-0 w-[calc(var(--app-sidebar-width)-1.5625rem)] items-center justify-between overflow-hidden transition-[height,margin] duration-150 group-aria-expanded/sidebar:mb-1.5 group-aria-expanded/sidebar:h-5.5">
          <h2 className="ml-1.5 text-sm font-medium whitespace-nowrap text-secondary opacity-0 transition-opacity duration-150 group-aria-expanded/sidebar:opacity-100">
            {title}
          </h2>
          {action ? (
            <div className="invisible mr-1 opacity-0 transition-opacity duration-150 group-aria-expanded/sidebar:visible group-aria-expanded/sidebar:opacity-100">
              {action}
            </div>
          ) : null}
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
              "max-w-[calc(var(--app-sidebar-width)-5.5rem)] truncate text-sm font-medium whitespace-nowrap",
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
 * SidebarHoverControl shown on the row's right while the row is hovered.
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
 * a record). `passive`: a decoration (external-link arrow). Both show with their own row only.
 */
const hoverControlClass =
  "invisible absolute top-[5px] right-px flex items-center justify-center opacity-0 group-aria-expanded/sidebar:visible group-hover/navitem:opacity-100 group-has-focus-visible/navitem:opacity-100 [@media(hover:none)]:opacity-100"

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
        className={cn(hoverControlClass, "pointer-events-none z-1")}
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
      className={cn(hoverControlClass, "z-10")}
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
