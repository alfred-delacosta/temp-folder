# Grand plan: Temp Folder Manager

Self-hosted web app for managing a temp folder. Native Rust server, Web Awesome UI, no Docker, no Node runtime, no Tailwind.

## Goals

- Add files through the web app or by copying them into the managed folder. The app detects both.
- Give every file a countdown based on when it entered the folder.
- Delete expired files to the system trash or permanently, based on Settings.
- Explorer actions on each file: Delete, Open, Open in folder, and Download.
- Configure host and port with `.env` or `settings.config`.
- Optional password: if one is set, require it; if not, leave the app open.
- Run on Windows first, with Linux support. Mobile-friendly UI.
- Use the paper-shredder logo as the app icon everywhere, including favicon, header, sign-in, Android PWA, and iOS home screen.

## Stack

- Native Rust, not WebAssembly. Folder watching, trash, and OS open actions need host APIs.
- Axum and Tokio for HTTP.
- `notify` plus a startup scan and periodic rescan for folder detection.
- Platform trash and open helpers behind traits so program logic can be unit tested.
- Static HTML, CSS, and vanilla JavaScript with vendored Web Awesome Core.
- Unit tests cover program logic only. They do not cover built-in libraries or HTTP traffic.

## Configuration

Read from `.env` or `settings.config`. If both set the same key, `.env` wins.

- `HOST`
- `PORT`
- `TEMP_DIR`
- `DATA_DIR`
- `PASSWORD` (optional)
- `MCP_ENABLED`, `MCP_HOST`, `MCP_PORT`, `MCP_AUTH`, `MCP_TOKEN` for the built-in MCP Streamable HTTP listener on `/mcp`

Timer length, deletion mode, and the managed folder are changed in Settings and saved under `DATA_DIR`. A password saved in Settings overrides the config file until it is cleared. The folder is chosen with Browse rather than typed.

## Timer and deletion

- Entered-at is stored by the app the first time a file is seen.
- Rewriting a file keeps the original entered-at.
- Deleting and adding the file again starts a new timer.
- Changing the timer recalculates every file from its original entered-at.
- Nested files are included and shown with a path relative to the temp folder.
- First-run default: timer on, 24 hours. The timer can be turned off.

## Screens

1. Upload: custom dropzone and file picker.
2. Explorer: live file list, countdown, Delete, Open, Open in folder, Download.
3. Settings: timer, trash versus permanent delete, optional password, host, port, and a Browse control for the temp folder.

Open and Open in folder run on the host computer. Download works from a phone or tablet.

## MCP

Built-in Streamable HTTP MCP server (`rmcp`) on a separate listener. Tools reuse the same path-safe list/upload/download/delete/open/reveal logic as the web UI and publish the same live file events. See the README MCP section and `docs/hermes-mcp.md`.

## Unit tests

`cargo test` covers config, settings, auth decisions, path rules, the entered-at index, timer math, sweeper selection, upload naming, file-action path mapping, MCP auth helpers, and temp-folder tool operations with mocked open/reveal. Axum routes, SSE, `notify`, Web Awesome, and real OS trash or open calls are out of unit-test scope.

## Status

Implemented on the dated feature branch. Windows flows were exercised locally: folder detection, upload, countdown listing, settings, optional password, delete, open, open in folder, and download. Unit tests cover program logic with `cargo test`.

The approved cutter logo, light gray background, black shredder, is the icon for the tab, header, sign-in screen, and installable PWA on Android and iOS. Icon files are in `web/` and `web/icons/`.
