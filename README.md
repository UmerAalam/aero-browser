# Aero Browser

Monorepo managed with [Turborepo](https://turborepo.dev) and [pnpm](https://pnpm.io).

## What's inside

### Apps

- `apps/web`: [TanStack Start](https://tanstack.com/start) web app (React 19, Vite, Tailwind CSS v4)
- `apps/desktop`: [Tauri 2](https://tauri.app) desktop app (React + TypeScript + Vite)

### Packages

- `@repo/ui`: shared React component library
- `@repo/eslint-config`: shared ESLint configurations
- `@repo/typescript-config`: shared `tsconfig.json` presets

## Getting started

```sh
pnpm install
```

### Develop

```sh
pnpm dev                       # all apps via Turborepo
pnpm dev --filter=@repo/web    # web app only (http://localhost:3000)

cd apps/desktop && pnpm tauri dev   # Tauri desktop shell
```

### Build

```sh
pnpm build                     # build all apps/packages
```

### Lint

```sh
pnpm lint
```

## Notes

- Building the Tauri desktop app for production requires the [Rust toolchain](https://rustup.rs) (`cargo`).
- `pnpm dev` in `apps/desktop` runs the frontend only (Vite on port 1420); use `pnpm tauri dev` to launch the native window.
