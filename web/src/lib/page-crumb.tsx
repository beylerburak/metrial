import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useState,
  type Dispatch,
  type ReactNode,
  type SetStateAction,
} from "react"

const PageCrumbContext = createContext<{
  crumb: string | undefined
  setCrumb: Dispatch<SetStateAction<string | undefined>>
  titleVisible: boolean
  setTitleVisible: Dispatch<SetStateAction<boolean>>
} | null>(null)

/** Holds the current page's own title for the header breadcrumb. */
export function PageCrumbProvider({ children }: { children: ReactNode }) {
  const [crumb, setCrumb] = useState<string>()
  const [titleVisible, setTitleVisible] = useState(false)
  return (
    <PageCrumbContext.Provider
      value={{ crumb, setCrumb, titleVisible, setTitleVisible }}
    >
      {children}
    </PageCrumbContext.Provider>
  )
}

/** The page title set with usePageCrumb, if any. */
export function useCurrentPageCrumb(): string | undefined {
  return useContext(PageCrumbContext)?.crumb
}

/** Whether the page's own title is on screen (false on pages without the Page frame). */
export function usePageTitleVisible(): boolean {
  return useContext(PageCrumbContext)?.titleVisible ?? false
}

/** Ref for the page's title element; tells the header when it scrolls under it. */
export function usePageTitleRef() {
  const setTitleVisible = useContext(PageCrumbContext)?.setTitleVisible
  return useCallback(
    (element: HTMLElement | null) => {
      if (!element || !setTitleVisible) return
      const observer = new IntersectionObserver(
        ([entry]) => setTitleVisible(entry.isIntersecting),
        // The app header covers the top 50px.
        { rootMargin: "-50px 0px 0px 0px" }
      )
      observer.observe(element)
      return () => {
        observer.disconnect()
        setTitleVisible(false)
      }
    },
    [setTitleVisible]
  )
}

/**
 * Puts the page's own title in the header breadcrumb after its nav item
 * ("Tools & Settings › API tokens"). Pages (or the shared Page frame) call
 * it with their title; the crumb is cleared on unmount. No-op outside the workspace layout.
 */
export function usePageCrumb(title: string | undefined) {
  const setCrumb = useContext(PageCrumbContext)?.setCrumb
  useEffect(() => {
    if (!setCrumb) return
    setCrumb(title)
    return () => setCrumb(undefined)
  }, [setCrumb, title])
}
