# metrial web UI

React + TypeScript + Vite + shadcn/ui. The production build (`npm run build`, output in `dist/`)
is embedded into the metrial binary at compile time.

```sh
npm ci
npm run dev       # http://localhost:5173, proxies /api to http://127.0.0.1:8080
npm run build
npm run lint
```

Set `METRIAL_BACKEND` to proxy to another API address. Conventions (feature folders, theme tokens,
i18n in `messages.ts`) are described in [../docs/ui.md](../docs/ui.md) and
[../docs/development.md](../docs/development.md).
