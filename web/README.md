# anten4 web

The browser client of anten4: a SvelteKit single-page app (Svelte 5, Bits UI, plain CSS).
`npm run build` writes static files to `build/`, which the anten4 server serves on the same
origin as `/api`, falling back to `build/index.html` for client-side routes.

Node.js comes from mise (`../mise.toml`), so run npm through it, e.g. `mise exec -- npm install`.

| Command | What it does |
|---|---|
| `npm run dev` | Dev server; proxies `/api` to `$ANTEN4_API` (default `http://127.0.0.1:8080`) |
| `npm run build` | Static build into `build/` |
| `npm run check` | Type and Svelte checks |
| `npm test` | Unit tests (Vitest) |
