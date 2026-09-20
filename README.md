# Tauri + React + Typescript

This template should help get you started developing with Tauri, React and Typescript in Vite.

## Recommended IDE Setup

- [VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)

## Before shipping (not just `dev`)

- **CSP**: `src-tauri/tauri.conf.json`'s `app.security.csp` ships as `null` (disabled) for dev convenience. Set an explicit policy before release — `tauri.conf.json` is strict JSON, so this can't be left as an inline comment.
- **Rename**: use `npm run chprname -- <new-name>` (wraps `chnm.js`) rather than hand-editing `package.json`/`Cargo.toml`/`tauri.conf.json` — it keeps the Rust `[lib]` crate name, `main.rs`'s entry-point call, the logger's target filter, and the app bundle `identifier` all in sync in one pass.
