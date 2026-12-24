# Orbit

Orbit is a radial command wheel for Windows. Hold a mouse combo or a shortcut
anywhere, move towards a direction, release, and Orbit runs the action you put
there.

Built with [Tauri 2](https://tauri.app/), Rust and TypeScript.

## Features

- 4 or 8 directions, each running one action: open a URL, open an app, open a
  folder, press a hotkey, or paste text
- Activation by mouse combo, keyboard shortcut, or modifier + mouse button
- Hold mode (release to run) or toggle mode (click to run)
- Per-app profiles that replace the default actions, and a list of apps where
  Orbit stays off
- Tray icon, start with Windows, config import and export

## Requirements

- Windows 10 or 11 with the
  [WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/)
- To build: [Node.js](https://nodejs.org/) 20+, stable [Rust](https://rustup.rs/)
  (MSVC toolchain) and Visual Studio 2022 or its Build Tools with the
  "Desktop development with C++" workload
- An internet connection for the interface, see [Privacy](#privacy)

## Build

Run from the repository root:

```powershell
npm ci
npm run build:release
```

The result is `src-tauri\target\release\Orbit.exe`. If linking fails,
run it from "Developer PowerShell for VS 2022" rather than Git Bash, whose own `link`
command hides the MSVC linker.

Release builds are plain executables; installers are turned off
(`bundle.active` in `src-tauri/tauri.conf.json`). Use `build:release` for any exe
you share: it strips your local paths, and with them your Windows user name, from
the binary. Do not use `cargo build --release` on its own, because that exe
expects the dev server.

## Develop

```powershell
npm run tauri dev
npm test
cargo test --manifest-path src-tauri/Cargo.toml
```

| Path | Contents |
| --- | --- |
| `index.html`, `src/main.ts` | Overlay wheel |
| `settings.html`, `src/settings.ts` | Settings window |
| `src-tauri/src/hook.rs` | Global mouse and keyboard hooks |
| `src-tauri/src/input/`, `trigger_loop.rs` | Trigger state machine and its loop |
| `src-tauri/src/runner.rs` | Runs the selected action |
| `src-tauri/src/config/` | Config model, defaults, validation, loading |
| `tests/` | Frontend tests |

## Configuration

Settings are stored in `%APPDATA%\Orbit\config.json`, created with defaults on
first start. App and folder actions accept environment variables, for example
`%USERPROFILE%\Downloads`, so a config can be shared between machines.

An exported config contains everything you typed, including paste-text snippets.
Check it before sharing.

## Privacy

Orbit has no telemetry and no account. What it does on your machine and network:

- It installs global mouse and keyboard hooks to detect the activation trigger.
  Keystrokes are not logged.
- It fetches the page, icon and preview image of each website you add as an
  action, and caches them in `%APPDATA%\Orbit\previews`.
- Its windows load Tailwind CSS from `cdn.tailwindcss.com` and fonts from Google
  Fonts, so those services see a request when Orbit starts.
- Logs stay in `%APPDATA%\Orbit\logs`. They can contain action labels, website
  addresses, app names and local paths, so check them before attaching them to an
  issue.

## License

Copyright 2026 Anukul Kankarn. Licensed under the [Apache License 2.0](LICENSE).

You may use, modify and redistribute Orbit, including commercially. If you
redistribute it or a modified version, include the license, keep the copyright
notices and the credit in [NOTICE](NOTICE), and mark the files you changed.
