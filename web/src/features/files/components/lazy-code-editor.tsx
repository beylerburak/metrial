import { lazy, Suspense, type ComponentProps } from "react"

import { Spinner } from "@/components/ui/spinner"

const CodeEditor = lazy(() => import("./code-editor"))

/** The editor chunk loads on first open; a spinner shows meanwhile. */
export function LazyCodeEditor(props: ComponentProps<typeof CodeEditor>) {
  return (
    <Suspense
      fallback={
        <div className="flex h-full items-center justify-center">
          <Spinner className="size-5 text-muted-foreground" />
        </div>
      }
    >
      <CodeEditor {...props} />
    </Suspense>
  )
}
