# Orda

Orda (`@vzlentin/orda`) is the project web app for the harness stack. It places XDG parley state and project tasks (`inbox`, `backlog`, `ready`, `running`, `done`) into the harness durable host store (`store.db`), registers the `orda.state` catch-up hook, and composes `@vzlentin/harness/inspect`, `@vzlentin/workflows/runs`, and `parley` into a three-pane interface.

## Usage

```sh
orda [--port <n>] [--host <ip> | --tailscale]
```

## Development

```sh
npm run check
```
