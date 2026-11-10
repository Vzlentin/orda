# Orda

Orda (`@vzlentin/orda`) is the project app of the harness stack: one queue of tasks, parleys and runs across projects, in a web page that composes `@vzlentin/harness/inspect`, `@vzlentin/workflows/runs` and `parley`.

## Install

```sh
npm install -g @vzlentin/orda
```

## Usage

```sh
orda serve [--port <n>] [--host <ip> | --tailscale]
orda task list [--project <p> | --all] [--stage <s>] [--json]
orda task add <title> [--project <p>] [--body <text>]
orda task move <id> <stage> [--project <p>]
orda queue run [--project <p> | --all]
```

`orda serve` prints the URL of the server on each address, `http://127.0.0.1:7502/` by default.

## Development

```sh
npm run check
```

On each push and pull request, CI runs `npm ci`, then `npm run check`.

To work on the page, run the server and the Vite dev server. The dev server proxies `/api` and `/assets/inspect.*` to port 7502.

```sh
node src/cli.ts serve
npx vp dev
```
