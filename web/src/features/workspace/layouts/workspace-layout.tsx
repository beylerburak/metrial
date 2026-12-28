import type { CSSProperties } from "react"
import { Outlet } from "react-router"

import { SidebarInset, SidebarProvider } from "@/components/ui/sidebar"
import { ImpersonationBanner } from "@/features/auth"
import { termOfView, useFollowPath, usePanelView } from "@/features/panel-view"
import { SetupGate } from "@/features/setup"

import { AppSidebar } from "../components/app-sidebar"
import { SiteHeader } from "../components/site-header"
import { CommandMenuProvider } from "../context/command-menu-context"
import { PageCrumbProvider } from "@/lib/page-crumb"
import { useFreshBuild } from "@/lib/use-fresh-build"
import { ShortcutsProvider } from "../context/shortcuts-context"
import { RecordTermProvider } from "@/i18n"
import { useDocumentTitle } from "../hooks/use-document-title"

/** Older name of the header height, still used by full-height pages (file manager, editor). */
const layoutVars = {
  "--header-height": "var(--app-header-height)",
} as CSSProperties

/**
 * App shell: fixed sidebar on the left, a 50px frosted header that stays on top
 * while the page scrolls, the page below it. Pages own their padding and width (shared Page).
 * The open view decides what the records are called in everything below.
 */
export function WorkspaceLayout() {
  useFreshBuild()
  useFollowPath()
  const { view } = usePanelView()

  return (
    <RecordTermProvider value={termOfView(view)}>
      <Shell />
    </RecordTermProvider>
  )
}

function Shell() {
  useDocumentTitle()

  return (
    <SidebarProvider style={layoutVars}>
      <CommandMenuProvider>
        <ShortcutsProvider>
          <PageCrumbProvider>
            <SetupGate />
            <AppSidebar />
            <SidebarInset>
              <div className="sticky top-0 z-30">
                <ImpersonationBanner />
                <SiteHeader />
              </div>
              <div className="@container/main flex flex-1 flex-col">
                <Outlet />
              </div>
            </SidebarInset>
          </PageCrumbProvider>
        </ShortcutsProvider>
      </CommandMenuProvider>
    </SidebarProvider>
  )
}
