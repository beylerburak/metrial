import { BoxIcon, CircleAlertIcon } from "lucide-react"
import { useState } from "react"

import { FormSection } from "@/components/shared/form-section"
import { InfoRow, InfoSection } from "@/components/shared/info-section"
import { SidePeekForm } from "@/components/shared/side-peek"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { SegmentedControl } from "@/components/shared/segmented-control"
import {
  Field,
  FieldDescription,
  FieldLabel,
  FieldTitle,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { commonMessages, useMessages } from "@/i18n"
import { readString } from "@/lib/form-data"
import { useErrorMessage } from "@/lib/use-error-message"
import { siteName } from "@/lib/project-name"

import { useAppMutations } from "../hooks/use-apps"
import { formatMemory, formatUptime } from "../lib/format"
import { appsMessages } from "../messages"
import {
  isApp,
  type App,
  type Runtime,
  type RuntimeChange,
  type UrlMode,
} from "../types"
import { AppStateBadge } from "./badges"
import {
  ContainerFields,
  ErrorLog,
  toContainerChange,
  toContainerForm,
  type ContainerForm,
} from "./container-fields"
import { EnvEditor, toEnv, toRows, type EnvRow } from "./env-editor"
import {
  HeaderEditor,
  toHeaderRows,
  toHeaders,
  type HeaderRow,
} from "./header-editor"
import {
  ProcessesSection,
  ProcessPanels,
  type ProcessPanel,
} from "./processes-section"
import { Toggle } from "./toggle"

const RUNTIMES: Runtime[] = ["static", "php", "node", "container"]
const URL_MODES: UrlMode[] = ["files", "clean_urls", "spa"]

type AppPeekProps = {
  app: App
  /** Subscription home, shown in the working directory hint. */
  home: string
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** Runtime of one domain: static / PHP / Node.js / container, app settings and serving options. */
export function AppPeek({ app, home, open, onOpenChange }: AppPeekProps) {
  const t = useMessages(appsMessages)
  const common = useMessages(commonMessages)
  const p = t.peek
  const { set } = useAppMutations(app.subscription_id)
  const errorMessage = useErrorMessage()
  const [runtime, setRuntime] = useState<Runtime>(app.runtime)
  const [env, setEnv] = useState<EnvRow[]>(() => toRows(app.env))
  const [container, setContainer] = useState<ContainerForm>(() =>
    toContainerForm(app.container)
  )
  const [staticFallback, setStaticFallback] = useState(app.static_fallback)
  const [urlMode, setUrlMode] = useState<UrlMode>(app.url_mode)
  const [headers, setHeaders] = useState<HeaderRow[]>(() =>
    toHeaderRows(app.headers)
  )
  const [processPanel, setProcessPanel] = useState<ProcessPanel | null>(null)
  const [processGeneration, setProcessGeneration] = useState(0)
  const node = runtime === "node"
  const isContainer = runtime === "container"
  const hasApp = node || isContainer
  const savedApp = isApp(app.runtime)
  // Apps without the static fallback serve no files: URL mode and cache do not apply.
  const servesFiles = !hasApp || staticFallback

  const error = set.isError ? errorMessage(set.error) : null

  function changeRuntime(next: Runtime) {
    setRuntime(next)
    // SPA is static-only; switching away keeps the form saveable.
    if (next !== "static" && urlMode === "spa") setUrlMode("files")
  }

  function toChange(form: FormData): RuntimeChange {
    const serving: RuntimeChange = {
      headers: toHeaders(headers),
      ...(servesFiles
        ? {
            url_mode: urlMode,
            asset_cache: form.has("asset_cache") ? "sensible" : "off",
          }
        : {}),
    }
    if (!hasApp) return { runtime, ...serving }
    const appFields: RuntimeChange = {
      env: toEnv(env),
      static_fallback: staticFallback,
      restart_on_deploy: form.has("restart_on_deploy"),
      ...serving,
    }
    if (isContainer)
      return {
        runtime,
        container: toContainerChange(container),
        ...appFields,
      }
    return {
      runtime,
      command: readString(form, "command"),
      workdir: readString(form, "workdir"),
      // Empty clears the limit.
      memory_mb: readString(form, "memory_mb")
        ? Number(readString(form, "memory_mb"))
        : null,
      ...appFields,
    }
  }

  function openProcess(panel: ProcessPanel) {
    setProcessGeneration((g) => g + 1)
    setProcessPanel(panel)
  }

  return (
    <>
      <SidePeekForm
        open={open}
        onOpenChange={onOpenChange}
        icon={BoxIcon}
        title={p.title(siteName(app.domain))}
        submitLabel={common.save}
        isPending={set.isPending}
        error={null}
        onSubmit={(form) =>
          set.mutateAsync({ domainId: app.domain_id, change: toChange(form) })
        }
        onClose={set.reset}
      >
        {error ? <ErrorLog message={error} /> : null}
        <FormSection
          title={p.runtimeSection.title}
          description={p.runtimeSection.description}
        >
          <Field>
            <FieldTitle id="app-runtime-label">{p.runtime}</FieldTitle>
            <SegmentedControl
              id="app-runtime"
              aria-labelledby="app-runtime-label"
              fullWidth
              value={runtime}
              onValueChange={changeRuntime}
              options={RUNTIMES.map((r) => ({
                value: r,
                label: t.runtimes[r],
                disabled:
                  r === "container" &&
                  !app.containers_available &&
                  app.runtime !== "container",
              }))}
            />
            <FieldDescription>{t.runtimeHints[runtime]}</FieldDescription>
          </Field>
          {!app.containers_available && app.runtime !== "container" ? (
            <FieldDescription>{t.containersOff}</FieldDescription>
          ) : null}
          {runtime === "php" && !app.php_available ? (
            <Alert>
              <CircleAlertIcon />
              <AlertDescription>{t.phpOff}</AlertDescription>
            </Alert>
          ) : null}
        </FormSection>

        {hasApp && savedApp && app.status ? (
          <InfoSection title={p.statusSection}>
            <InfoRow label={p.state}>
              <AppStateBadge status={app.status} />
            </InfoRow>
            {app.status.live ? (
              <>
                <InfoRow label={p.pid}>{app.status.pid ?? "–"}</InfoRow>
                <InfoRow label={p.memory}>
                  {app.status.memory_bytes !== null
                    ? formatMemory(app.status.memory_bytes)
                    : "–"}
                </InfoRow>
                <InfoRow label={p.uptime}>
                  {app.status.uptime_secs !== null &&
                  app.status.state === "active"
                    ? formatUptime(app.status.uptime_secs)
                    : "–"}
                </InfoRow>
                <InfoRow label={p.restartsLabel}>{app.status.restarts}</InfoRow>
              </>
            ) : (
              <div className="px-4 py-3 text-sm text-secondary">
                {t.devHint}
              </div>
            )}
            {app.runtime === "container" && app.container ? (
              <InfoRow label={p.source}>
                <span className="break-all">
                  {app.container.source === "image"
                    ? app.container.image
                    : p.sourceSummaryBuild(
                        app.container.context || app.docroot,
                        app.container.dockerfile
                      )}
                </span>
              </InfoRow>
            ) : null}
            {app.port !== null ? (
              <InfoRow label={p.port}>
                <span className="tabular-nums">{app.port}</span>
              </InfoRow>
            ) : null}
            <InfoRow label={p.upstream}>
              <span className="tabular-nums">{app.upstream ?? "–"}</span>
            </InfoRow>
          </InfoSection>
        ) : null}

        {isContainer ? (
          <ContainerFields
            app={app}
            home={home}
            value={container}
            onChange={setContainer}
            staticFallback={staticFallback}
            onStaticFallbackChange={setStaticFallback}
          />
        ) : null}

        {node ? (
          <FormSection
            title={p.appSection.title}
            description={p.appSection.description}
          >
            <Field>
              <FieldLabel htmlFor="app-command">{p.command}</FieldLabel>
              <Input
                id="app-command"
                name="command"
                defaultValue={app.command}
                className="font-mono"
                autoComplete="off"
                spellCheck={false}
                required
              />
              <FieldDescription>{p.commandHint}</FieldDescription>
            </Field>
            <Field>
              <FieldLabel htmlFor="app-workdir">{p.workdir}</FieldLabel>
              <Input
                id="app-workdir"
                name="workdir"
                defaultValue={app.workdir}
                className="font-mono"
                autoComplete="off"
                spellCheck={false}
              />
              <FieldDescription>{p.workdirHint(home)}</FieldDescription>
            </Field>
            <Field>
              <FieldLabel htmlFor="app-node-memory">
                {p.nodeMemoryLimit}
              </FieldLabel>
              <Input
                id="app-node-memory"
                name="memory_mb"
                type="number"
                min={16}
                max={1048576}
                defaultValue={app.memory_mb ?? ""}
                placeholder={p.nodeMemoryPlaceholder}
                className="tabular-nums"
              />
              <FieldDescription>{p.nodeMemoryLimitHint}</FieldDescription>
            </Field>
            <Field>
              <FieldLabel>{p.port}</FieldLabel>
              <p className="text-sm tabular-nums">
                {app.runtime === "node" && app.port !== null
                  ? app.port
                  : p.portAssigned}
              </p>
            </Field>
            <Toggle
              id="app-static-fallback"
              label={p.staticFallback}
              hint={p.staticFallbackHint}
              checked={staticFallback}
              onCheckedChange={setStaticFallback}
            />
            <Toggle
              id="app-restart-on-deploy"
              name="restart_on_deploy"
              label={p.restartOnDeploy}
              hint={p.restartOnDeployHint}
              defaultChecked={app.restart_on_deploy}
            />
          </FormSection>
        ) : null}

        {hasApp ? (
          <FormSection
            title={p.envSection.title}
            description={p.envSection.description}
          >
            <EnvEditor rows={env} onChange={setEnv} />
          </FormSection>
        ) : null}

        {node && app.runtime === "node" ? (
          <ProcessesSection app={app} onOpen={openProcess} />
        ) : null}

        {servesFiles ? (
          <FormSection
            title={p.servingSection.title}
            description={p.servingSection.description}
          >
            <Field>
              <FieldTitle id="app-url-mode-label">{p.urlMode}</FieldTitle>
              <SegmentedControl
                id="app-url-mode"
                aria-labelledby="app-url-mode-label"
                fullWidth
                value={urlMode}
                onValueChange={setUrlMode}
                options={URL_MODES.map((m) => ({
                  value: m,
                  label: p.urlModes[m],
                  disabled: m === "spa" && runtime !== "static",
                }))}
              />
              <FieldDescription>
                {runtime !== "static" && urlMode === "files"
                  ? `${p.urlModeHints.files} ${p.spaStaticOnly}`
                  : p.urlModeHints[urlMode]}
              </FieldDescription>
            </Field>
            <Toggle
              id="app-asset-cache"
              name="asset_cache"
              label={p.assetCache}
              hint={p.assetCacheHint}
              defaultChecked={app.asset_cache === "sensible"}
            />
          </FormSection>
        ) : null}

        <FormSection
          title={p.headersSection.title}
          description={p.headersSection.description}
        >
          <HeaderEditor
            rows={headers}
            onChange={setHeaders}
            names={app.header_names}
          />
        </FormSection>
      </SidePeekForm>
      {/* Outside the runtime form: the process dialogs submit their own forms. */}
      {app.runtime === "node" ? (
        <ProcessPanels
          app={app}
          panel={processPanel}
          generation={processGeneration}
          onClose={() => setProcessPanel(null)}
        />
      ) : null}
    </>
  )
}
