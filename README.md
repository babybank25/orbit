# Orbit

English | [ไทย](docs/README.th.md) | [简体中文](docs/README.zh-CN.md) | [日本語](docs/README.ja.md)

Orbit is a radial menu for Windows. Press a mouse or keyboard trigger anywhere,
move towards one of eight directions, and Orbit runs what you put there.

<img src="docs/images/demo.gif" alt="Holding the trigger opens the wheel, resting on a group opens its own wheel, and releasing on Terminal starts it" width="640">

## What it does

- Each direction opens a website, an app or a folder, presses a hotkey, or pastes text.
  It can also change the volume, control media, take a screenshot or lock the PC.
- A group opens a second wheel: rest on it in Hold mode, click it in Toggle mode. The centre of its wheel leads back.
- Volume and track slots keep a Toggle wheel open, so you can press them again. Hold the button or scroll over a volume slot to keep adjusting.
- One direction can run up to ten steps in order, such as opening everything for a project.
- Pasted text can contain `{date}`, `{time}` and `{clipboard}`.
- The trigger can be left + right click, a double right click, the middle or side
  buttons, Ctrl, Alt or Shift with a mouse button, or a keyboard shortcut.
  With a modifier and a mouse button, either one can go first.
- Hold mode runs the action when you release. Toggle mode keeps the wheel open
  until you click. Esc closes it in both, and in Toggle mode a tap on Alt does too.
- A profile replaces the actions while a given app is in front, and Orbit can stay
  off completely in the apps you list, such as games.

<img src="docs/images/actions.png" alt="Actions page: a three by three grid with one action per direction" width="720">

<img src="docs/images/settings.png" alt="Settings page: trigger, number of directions, radius and animation speed" width="720">

The recording and the screenshots use a sample configuration.

## Install

Download the zip from the [latest release](https://github.com/babybank25/orbit/releases/latest), extract it
and run `Orbit.exe`. It needs 64-bit Windows 10 or 11 with the
[WebView2 runtime](https://developer.microsoft.com/microsoft-edge/webview2/), and no installer.
The exe is not code-signed, so Windows SmartScreen may warn you the first time.

### Build from source

You also need:

- [Node.js](https://nodejs.org/) 20 or later
- Stable [Rust](https://rustup.rs/) with the MSVC toolchain
- Visual Studio 2022 or its Build Tools, with "Desktop development with C++"

```powershell
npm ci
npm run build:release
```

This writes `src-tauri\target\release\Orbit.exe`, a single file that needs no
installer. If linking fails in Git Bash, use "Developer PowerShell for VS 2022":
Git Bash has its own `link` command that hides the MSVC linker.

If you share a build, make it with `build:release`. It removes your local paths,
and with them your Windows user name, from the exe.

## Configuration

Settings are in `%APPDATA%\Orbit\config.json`. You can export and import them from
the Actions page. App and folder paths accept environment variables such as
`%USERPROFILE%\Downloads`, so one config works on several machines.

Orbit 0.1.1 and older cannot read a config that uses groups, steps or system commands:
they replace it with the defaults and keep a copy in `config.corrupt.json`.

An exported config contains everything you typed, including text snippets. Read it
before you share it.

## Privacy

Orbit has no account and no telemetry. You should still know that:

- It installs global mouse and keyboard hooks to notice the trigger. Keystrokes are not logged.
- For each website you add, it downloads the page, its icon and its preview image,
  and caches them in `%APPDATA%\Orbit\previews`, along with the icons of your apps.
- Styles and fonts are bundled, so the interface works offline.
- Logs in `%APPDATA%\Orbit\logs` can contain action labels, website addresses, app
  names and local paths. Check them before you attach them to an issue.

## Development

```powershell
npm run tauri dev
npm test
cargo test --manifest-path src-tauri/Cargo.toml
```

| Path | Contents |
| --- | --- |
| `index.html`, `src/main.ts` | The wheel |
| `settings.html`, `src/settings.ts` | The settings window |
| `src-tauri/src/hook.rs` | Global mouse and keyboard hooks |
| `src-tauri/src/input/`, `trigger_loop.rs` | Trigger state machine and its loop |
| `src-tauri/src/runner.rs` | Runs the selected action |
| `src-tauri/src/overlay_memory.rs`, `settings_window.rs` | Suspend the hidden wheel, create settings on demand |
| `src-tauri/src/config/` | Config model, defaults, validation and loading |
| `tests/` | Frontend tests |

Orbit is built with [Tauri 2](https://tauri.app/), Rust and TypeScript. Don't use
`cargo build --release` on its own: that exe expects the development server.

## License

Copyright 2026 Anukul Kankarn. Licensed under the [Apache License 2.0](LICENSE).

You may use, change and redistribute Orbit, including commercially. If you
redistribute it, include the license, keep the copyright notices and the credit in
[NOTICE](NOTICE), and mark the files you changed.
