import { CircleAlertIcon, PlusIcon, Trash2Icon } from "lucide-react"

import { FormSection } from "@/components/shared/form-section"
import { SegmentedControl } from "@/components/shared/segmented-control"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
  Field,
  FieldDescription,
  FieldLabel,
  FieldTitle,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { useMessages } from "@/i18n"
import { cn } from "@/lib/utils"

import { formCapAdd, formDevices } from "../lib/container-security"
import { appsMessages } from "../messages"
import type {
  App,
  ContainerChange,
  ContainerSettings,
  ContainerSource,
} from "../types"
import { SecurityFields } from "./security-fields"
import { Toggle } from "./toggle"

type VolumeRow = { id: number; name: string; path: string; target: string }

/** Editable form state of the container settings (strings for inputs). */
export type ContainerForm = {
  source: ContainerSource
  image: string
  context: string
  dockerfile: string
  containerPort: string
  memoryMb: string
  volumes: VolumeRow[]
  /** Comma-separated, as typed. */
  capAdd: string
  devices: string
  unmask: boolean
}

let nextId = 1

export function toContainerForm(
  settings: ContainerSettings | null
): ContainerForm {
  return {
    source: settings?.source ?? "build",
    image: settings?.image ?? "",
    context: settings?.context ?? "",
    dockerfile: settings?.dockerfile ?? "Dockerfile",
    containerPort: String(settings?.container_port ?? 3000),
    memoryMb: settings?.memory_mb != null ? String(settings.memory_mb) : "",
    volumes: (settings?.volumes ?? []).map((v) => ({ ...v, id: nextId++ })),
    capAdd: (settings?.cap_add ?? []).join(", "),
    devices: (settings?.devices ?? []).join(", "),
    unmask: settings?.unmask ?? false,
  }
}

/** The API payload for the container settings. */
export function toContainerChange(form: ContainerForm): ContainerChange {
  const memory = form.memoryMb.trim()
  return {
    source: form.source,
    ...(form.source === "image"
      ? { image: form.image.trim() }
      : {
          context: form.context.trim(),
          dockerfile: form.dockerfile.trim(),
        }),
    container_port: Number(form.containerPort),
    volumes: form.volumes
      .filter((v) => v.name.trim() !== "")
      .map((v) => ({
        name: v.name.trim(),
        ...(v.path.trim() ? { path: v.path.trim() } : {}),
        target: v.target.trim(),
      })),
    memory_mb: memory === "" ? null : Number(memory),
    cap_add: formCapAdd(form),
    devices: formDevices(form),
    unmask: form.unmask,
  }
}

/** Long multi-line errors (build log tails): readable, scrolls when long. */
export function ErrorLog({ message }: { message: string }) {
  return (
    <Alert variant="destructive">
      <CircleAlertIcon />
      <AlertDescription>
        <div className="max-h-64 overflow-auto font-mono text-xs whitespace-pre-wrap">
          {message}
        </div>
      </AlertDescription>
    </Alert>
  )
}

/** Label + hint + switch row shared by the app runtimes. */
const VOLUME_GRID =
  "grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)_minmax(0,3fr)_auto] items-center gap-2"

type ContainerFieldsProps = {
  app: App
  home: string
  value: ContainerForm
  onChange: (value: ContainerForm) => void
  staticFallback: boolean
  onStaticFallbackChange: (checked: boolean) => void
}

/** Container settings sections: source, port/memory, toggles and persistent folders. */
export function ContainerFields({
  app,
  home,
  value,
  onChange,
  staticFallback,
  onStaticFallbackChange,
}: ContainerFieldsProps) {
  const t = useMessages(appsMessages)
  const p = t.peek
  const set = (patch: Partial<ContainerForm>) =>
    onChange({ ...value, ...patch })
  const setVolume = (id: number, patch: Partial<VolumeRow>) =>
    set({
      volumes: value.volumes.map((v) => (v.id === id ? { ...v, ...patch } : v)),
    })

  return (
    <>
      <FormSection
        title={p.containerSection.title}
        description={p.containerSection.description}
      >
        <Field>
          <FieldTitle id="app-container-source-label">
            {p.sourceLabel}
          </FieldTitle>
          <SegmentedControl
            id="app-container-source"
            aria-labelledby="app-container-source-label"
            fullWidth
            value={value.source}
            onValueChange={(source) => set({ source })}
            options={[
              { value: "build", label: p.sourceBuild },
              { value: "image", label: p.sourceImage },
            ]}
          />
        </Field>
        {value.source === "build" ? (
          <>
            <Field>
              <FieldLabel htmlFor="app-container-context">
                {p.context}
              </FieldLabel>
              <Input
                id="app-container-context"
                value={value.context}
                onChange={(e) => set({ context: e.target.value })}
                className="font-mono"
                placeholder={app.docroot}
                autoComplete="off"
                spellCheck={false}
              />
              <FieldDescription>{p.contextHint(home)}</FieldDescription>
            </Field>
            <Field>
              <FieldLabel htmlFor="app-container-dockerfile">
                {p.dockerfile}
              </FieldLabel>
              <Input
                id="app-container-dockerfile"
                value={value.dockerfile}
                onChange={(e) => set({ dockerfile: e.target.value })}
                className="font-mono"
                autoComplete="off"
                spellCheck={false}
                required
              />
              <FieldDescription>{p.dockerfileHint}</FieldDescription>
            </Field>
          </>
        ) : (
          <Field>
            <FieldLabel htmlFor="app-container-image">{p.image}</FieldLabel>
            <Input
              id="app-container-image"
              value={value.image}
              onChange={(e) => set({ image: e.target.value })}
              className="font-mono"
              placeholder="nginx:alpine"
              autoComplete="off"
              spellCheck={false}
              required
            />
            <FieldDescription>
              {p.imageHint} ghcr.io/owner/app:1.0
            </FieldDescription>
          </Field>
        )}
        <Field>
          <FieldLabel htmlFor="app-container-port">
            {p.containerPort}
          </FieldLabel>
          <Input
            id="app-container-port"
            type="number"
            min={1}
            max={65535}
            value={value.containerPort}
            onChange={(e) => set({ containerPort: e.target.value })}
            className="tabular-nums"
            required
          />
          <FieldDescription>{p.containerPortHint}</FieldDescription>
        </Field>
        <Field>
          <FieldLabel htmlFor="app-container-memory">
            {p.memoryLimit}
          </FieldLabel>
          <Input
            id="app-container-memory"
            type="number"
            min={16}
            max={1048576}
            value={value.memoryMb}
            onChange={(e) => set({ memoryMb: e.target.value })}
            placeholder={p.memoryPlaceholder}
            className="tabular-nums"
          />
          <FieldDescription>{p.memoryLimitHint}</FieldDescription>
        </Field>
        <Toggle
          id="app-static-fallback"
          label={p.staticFallback}
          hint={p.staticFallbackHint}
          checked={staticFallback}
          onCheckedChange={onStaticFallbackChange}
        />
        <Toggle
          id="app-restart-on-deploy"
          name="restart_on_deploy"
          label={p.restartOnDeploy}
          hint={p.restartOnDeployContainerHint}
          defaultChecked={app.restart_on_deploy}
        />
      </FormSection>
      <SecurityFields app={app} value={value} onChange={onChange} />
      <FormSection
        title={p.volumesSection.title}
        description={p.volumesSection.description}
      >
        <div className="flex flex-col gap-2">
          {value.volumes.length > 0 ? (
            <div
              className={cn(VOLUME_GRID, "text-xs text-secondary uppercase")}
            >
              <span>{p.volumeName}</span>
              <span>{p.volumePath}</span>
              <span>{p.volumeTarget}</span>
              <span className="sr-only">{t.columns.actions}</span>
            </div>
          ) : (
            <p className="text-sm text-secondary">{p.noVolumes}</p>
          )}
          {value.volumes.map((v, i) => (
            <div key={v.id} className={VOLUME_GRID}>
              <Input
                aria-label={`${p.volumeName} ${i + 1}`}
                value={v.name}
                onChange={(e) =>
                  setVolume(v.id, {
                    name: e.target.value
                      .toLowerCase()
                      .replace(/[^a-z0-9_-]/g, "-")
                      .slice(0, 32),
                  })
                }
                className="font-mono"
                placeholder="data"
                autoComplete="off"
                spellCheck={false}
              />
              <Input
                aria-label={`${p.volumePath} ${v.name || i + 1}`}
                value={v.path}
                onChange={(e) => setVolume(v.id, { path: e.target.value })}
                className="font-mono"
                placeholder={`volumes/${v.name || "data"}`}
                autoComplete="off"
                spellCheck={false}
              />
              <Input
                aria-label={`${p.volumeTarget} ${v.name || i + 1}`}
                value={v.target}
                onChange={(e) => setVolume(v.id, { target: e.target.value })}
                className="font-mono"
                placeholder="/var/lib/data"
                autoComplete="off"
                spellCheck={false}
              />
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                aria-label={p.removeVolume(v.name)}
                onClick={() =>
                  set({ volumes: value.volumes.filter((x) => x.id !== v.id) })
                }
              >
                <Trash2Icon />
              </Button>
            </div>
          ))}
          <div>
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() =>
                set({
                  volumes: [
                    ...value.volumes,
                    { id: nextId++, name: "", path: "", target: "" },
                  ],
                })
              }
            >
              <PlusIcon />
              {p.addVolume}
            </Button>
          </div>
        </div>
      </FormSection>
    </>
  )
}
