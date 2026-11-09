import {
  createContext,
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
} | null>(null)

/** Holds the current page's own title for the header breadcrumb. */
export function PageCrumbProvider({ children }: { children: ReactNode }) {
  const [crumb, setCrumb] = useState<string>()
  return (
    <PageCrumbContext.Provider value={{ crumb, setCrumb }}>
      {children}
    </PageCrumbContext.Provider>
  )
}

/** The page title set with usePageCrumb, if any. */
export function useCurrentPageCrumb(): string | undefined {
  return useContext(PageCrumbContext)?.crumb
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
