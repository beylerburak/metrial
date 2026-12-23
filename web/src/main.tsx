import { StrictMode, Suspense, lazy } from "react"
import { createRoot } from "react-dom/client"

import "./index.css"
import { App } from "@/app/app"
import { trackInputModality } from "@/lib/input-modality"

trackInputModality()

const DesignPreview = import.meta.env.DEV
  ? lazy(() =>
      import("@/dev/design-preview").then((m) => ({ default: m.DesignPreview }))
    )
  : null

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
    {DesignPreview ? (
      <Suspense>
        <DesignPreview />
      </Suspense>
    ) : null}
  </StrictMode>
)
