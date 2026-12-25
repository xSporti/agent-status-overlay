# agent-status

Overlay for Windows: shows the status of all Claude Code sessions (VS Code, CLI, Desktop) and answers permission
requests, questions and plans with a click. The user interface is available in English
and German.

UI style guide: [STYLE.md](STYLE.md).

## Requirements

- Windows 10 or 11
- [Claude Code](https://claude.com/claude-code), signed in (VS Code extension, CLI or Desktop)
- [Git](https://git-scm.com/download/win)
- [Rust](https://rustup.rs) (current stable version, MSVC toolchain). If the Visual Studio Build Tools with
  `Desktop development with C++` are missing, `rustup-init` offers to install them.

Git and Rust are only needed if you build it yourself.

## Download

1. Download `agent-status.exe` from [Releases](https://github.com/xSporti/agent-status-overlay/releases/latest).
2. Put it where it should stay, for example `%LOCALAPPDATA%\Programs\agent-status`.
3. Start it.

On every start it points the hook for permission requests in `~/.claude/settings.json` (a changed file is backed up
first) and the Start menu entry `agent-status` at itself. New Claude Code sessions then show up in the overlay.

The exe is not signed, so Windows SmartScreen may warn on first start.

To start it at sign-in, see [Autostart](#autostart).

## Build from source

Run all commands in PowerShell.

```powershell
git clone https://github.com/xSporti/agent-status-overlay.git
cd agent-status-overlay
cargo build --release
$target = "$env:LOCALAPPDATA\Programs\agent-status"
New-Item -ItemType Directory -Force $target | Out-Null
Copy-Item target\release\agent-status.exe $target
& "$target\agent-status.exe"
```

To publish an exe, build it with `scripts\release.ps1`. It keeps your local paths and user name out of the file.

## Autostart

```powershell
$target = "$env:LOCALAPPDATA\Programs\agent-status"
Set-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name agent-status -Value "`"$target\agent-status.exe`""
```

To turn it off again:

```powershell
Remove-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name agent-status
```

## First start

The overlay stays hidden while no session is running. The tray icon (possibly behind the `^` arrow) shows it anyway.

By default it sits on `\\.\DISPLAY2`, without that one on another secondary monitor, otherwise on the only monitor.
Move it with the `‹` and `›` arrows or by dragging.

## Update

Quit the overlay through the tray icon (right click, `Quit`), replace `agent-status.exe` and start it again.

Coming from 1.0.0: delete `agent-status-overlay.exe` and, if you enabled autostart, run the [Autostart](#autostart)
command again.

## Uninstall

Quit the overlay through the tray icon, then:

```powershell
$target = "$env:LOCALAPPDATA\Programs\agent-status"
& "$target\agent-status.exe" uninstall | Out-Host   # hook and Start menu entry
Remove-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name agent-status
Remove-Item -Recurse $target
Remove-Item -Recurse "$env:APPDATA\agent-status"   # settings and history
```

Commands such as `status` or `uninstall` need `| Out-Host` so that PowerShell waits for their output.

## Behavior

- A left click on the tray icon shows or hides the overlay, even when no session is running.
  Right click: `Show`/`Hide`, `Sprache / Language` and `Quit`. Windows puts new icons behind the `^` arrow at first.
- The language is German if Windows is shown in German, otherwise English. `Sprache / Language` in the tray menu switches
  it at once and remembers the choice. The description of the Start menu entry follows on the next start.
- A hidden overlay stays hidden until you show it again. Sounds still play.
- Otherwise it is visible while a session is working, waiting or has finished within the last 24 hours.
- Each session shows title, age and one line: the current step or the result.
  A click expands the latest steps, your task, project and context size.
- If the answer ends with a question, the session shows as `question` in orange.
- The rings at the top show the 5-hour limit on the left and the weekly limit on the right, in percent. Hovering shows
  the name and the time until reset. They turn orange from 75 % and red from 90 %. Next to them: how many sessions are
  waiting, working and finished.
- If a session needs input, the whole card is orange. Follow-up questions and finished sessions turn gray after
  30 minutes and no longer count as waiting. Open permission requests stay orange.
- Two quiet tones mean a session needs input, a single tone means it is finished.
  The speaker button turns them off and on.
- `Done` lists finished sessions, including closed ones. `Clear` tidies up.
  If only done sessions are left, the overlay collapses to a bar.
- Without a running overlay, Claude asks in VS Code as usual.
- VS Code and the overlay show the same request. The first answer wins.
- Dragging the bar moves the window, the `‹` and `›` arrows move it to the monitor on the left or right. Both are saved.

Settings: `%APPDATA%\agent-status\config.json`

| Field | Meaning | Default |
|---|---|---|
| `display` | Number from `\\.\DISPLAY<n>` | 2 |
| `right`, `top` | Distance from the right and top edge in pixels | 16 |
| `finished_minutes` | How long finished sessions keep a full card | 10 |
| `done_hours` | How long they are listed under `Done`, counted from the end | 24 |
| `highlight_minutes` | How long follow-up questions and results stay colored | 30 |
| `usage_minutes` | Interval for fetching the limits while something is running (otherwise six times as long). `0` turns it off | 5 |
| `sound` | Sounds on or off | `true` |
| `language` | `"de"` or `"en"`. `null` follows Windows | `null` |

Claude Code fetches the limits itself: the overlay calls `claude -p /usage` (costs no tokens) and then reads the cache
in `~/.claude.json`. It does not touch your login credentials. Should the call ever trigger a model request, the overlay
stops making it until restarted.

Finished sessions are stored next to the settings in `history.json`, with the task, the beginning of the last answer and
the latest steps (descriptions, otherwise also commands).

## Tests

```powershell
cargo test             # logic, pipe and UI without a window
python tests/e2e.py    # against real Claude Code, uses a few Haiku tokens
```

## License

[MIT](LICENSE)
