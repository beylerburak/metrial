/**
 * The Google Picker, loaded on demand to choose a Drive folder for a destination. Only folders
 * picked here are visible to the app (scope drive.file). Reads `window.gapi`/`window.google`, so
 * tests can stub both; when they already exist the script is not loaded.
 */

type PickerDoc = { id: string; name?: string }
type PickerResponse = { action: string; docs?: PickerDoc[] }

type DocsView = {
  setSelectFolderEnabled: (enabled: boolean) => DocsView
  setIncludeFolders: (include: boolean) => DocsView
  setMimeTypes: (types: string) => DocsView
}
type Picker = { setVisible: (visible: boolean) => void }
type PickerBuilder = {
  addView: (view: DocsView) => PickerBuilder
  setOAuthToken: (token: string) => PickerBuilder
  setDeveloperKey: (key: string) => PickerBuilder
  setAppId: (id: string) => PickerBuilder
  setCallback: (cb: (data: PickerResponse) => void) => PickerBuilder
  build: () => Picker
}
type PickerApi = {
  DocsView: new (viewId: string) => DocsView
  PickerBuilder: new () => PickerBuilder
  ViewId: { FOLDERS: string }
  Action: { PICKED: string; CANCEL: string }
}
type Gapi = {
  load: (
    name: string,
    options: { callback: () => void; onerror: () => void }
  ) => void
}

declare global {
  interface Window {
    gapi?: Gapi
    google?: { picker?: PickerApi }
  }
}

const SCRIPT = "https://apis.google.com/js/api.js"
const FOLDER_MIME = "application/vnd.google-apps.folder"

let loading: Promise<PickerApi> | null = null

function loadScript(): Promise<void> {
  if (window.gapi) return Promise.resolve()
  return new Promise((resolve, reject) => {
    const script = document.createElement("script")
    script.src = SCRIPT
    script.async = true
    script.onload = () => resolve()
    script.onerror = () => {
      script.remove()
      reject(new Error("the Google API script did not load"))
    }
    document.head.appendChild(script)
  })
}

/** The Picker API, loading `api.js` and the `picker` module once. */
export function loadPicker(): Promise<PickerApi> {
  const ready = window.google?.picker
  if (ready && window.gapi) return Promise.resolve(ready)
  loading ??= loadScript()
    .then(
      () =>
        new Promise<PickerApi>((resolve, reject) => {
          const gapi = window.gapi
          if (!gapi) return reject(new Error("gapi is missing"))
          gapi.load("picker", {
            callback: () => {
              const api = window.google?.picker
              if (api) resolve(api)
              else reject(new Error("the Google Picker did not load"))
            },
            onerror: () => reject(new Error("the Google Picker did not load")),
          })
        })
    )
    .catch((error: unknown) => {
      // Allow a retry after a network error.
      loading = null
      throw error
    })
  return loading
}

export type PickerSession = {
  access_token: string
  api_key: string
  app_id: string
}

/** Opens the folder picker; resolves with the chosen folder, or null when cancelled. */
export async function pickDriveFolder(
  session: PickerSession
): Promise<PickerDoc | null> {
  const picker = await loadPicker()
  return new Promise((resolve) => {
    const view = new picker.DocsView(picker.ViewId.FOLDERS)
      .setSelectFolderEnabled(true)
      .setIncludeFolders(true)
      .setMimeTypes(FOLDER_MIME)
    new picker.PickerBuilder()
      .addView(view)
      .setOAuthToken(session.access_token)
      .setDeveloperKey(session.api_key)
      .setAppId(session.app_id)
      .setCallback((data) => {
        if (data.action === picker.Action.PICKED) {
          const doc = data.docs?.[0]
          resolve(doc ? { id: doc.id, name: doc.name } : null)
        } else if (data.action === picker.Action.CANCEL) {
          resolve(null)
        }
      })
      .build()
      .setVisible(true)
  })
}
